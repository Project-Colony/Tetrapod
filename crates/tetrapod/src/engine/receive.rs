//! Receiving: whether a request is asked, accepted or refused, and one file on
//! its way to the disk.

use super::failure::Failure;
use super::known::Accept;
use super::landing::{self, Landing};
use super::names;
use super::progress::Progress;
use super::settings::Door;
use super::state::{OfferedFile, Standing};
use super::stop::Stop;
use bytes::Bytes;
use localsend::crypto::hash;
use localsend::http::server::common::save::FileUploadTarget;
use localsend::model::transfer::{FileContent, FileDto};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;
use tokio::fs::File;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::sync::{mpsc, oneshot};

/// The most files one request can have.
pub const MOST_FILES: usize = 10_000;

/// How many bytes are written between two looks at the room on the disk, which
/// something else can fill meanwhile.
const LOOK: u64 = 64_000_000;

/// The longest text taken as a message, as LocalSend does. A longer one is a
/// file.
const LONGEST_MESSAGE: usize = 16 * 1024;

/// A file that was announced.
#[derive(Debug, Clone)]
pub struct Expected {
    /// The clean path.
    pub parts: Vec<String>,
    pub bytes: u64,
    modified: Option<SystemTime>,
    sha256: Option<String>,
}

impl Expected {
    pub fn new(file: &FileDto) -> Self {
        Self {
            parts: names::parts(&file.file_name),
            bytes: file.size,
            modified: file
                .metadata
                .as_ref()
                .and_then(|dates| dates.modified_time()),
            sha256: file.sha256.clone(),
        }
    }

    pub fn name(&self) -> String {
        self.parts.join("/")
    }
}

/// The text of a request that is only a message.
pub fn message(files: &HashMap<String, FileDto>) -> Option<&str> {
    let mut all = files.values();
    let (file, None) = (all.next()?, all.next()) else {
        return None;
    };
    let text = file.preview.as_deref()?;
    // The size shows that the preview is the whole of it.
    let whole = text.len() as u64 == file.size && text.len() <= LONGEST_MESSAGE;
    let is_text = file.file_type == "text" || file.file_type.starts_with("text/");
    (whole && is_text).then_some(text)
}

/// The list shown to the user, in the order of a file manager.
pub fn offered(files: &HashMap<String, Expected>) -> Vec<OfferedFile> {
    let mut sorted: Vec<&Expected> = files.values().collect();
    sorted.sort_by(|a, b| a.parts.cmp(&b.parts));
    sorted
        .into_iter()
        .map(|file| OfferedFile {
            name: file.name(),
            bytes: file.bytes,
        })
        .collect()
}

/// The sum of the announced sizes. `None` when it does not fit in a number.
pub fn total(files: &HashMap<String, FileDto>) -> Option<u64> {
    files
        .values()
        .try_fold(0_u64, |total, file| total.checked_add(file.size))
}

#[derive(Debug, PartialEq, Eq)]
pub enum Admission {
    Ask,
    Accept,
    /// With a reason when the user should hear about it. Someone who may not
    /// knock makes no noise.
    Refuse(Option<Failure>),
}

/// What a request asks for.
pub enum Asked {
    Message,
    Files {
        count: usize,
        bytes: Option<u64>,
        free: Option<u64>,
    },
}

/// Decides what happens to a request before anyone sees it.
pub fn admit(door: Door, limit: u64, standing: &Standing, asked: &Asked) -> Admission {
    let known = matches!(standing, Standing::Known(_));
    if door == Door::Nobody || (door == Door::Known && !known) {
        return Admission::Refuse(None);
    }
    let fits = match asked {
        Asked::Message => true,
        Asked::Files { count, .. } if *count > MOST_FILES => {
            return Admission::Refuse(Some(Failure::TooManyFiles));
        }
        Asked::Files { bytes: None, .. } => {
            return Admission::Refuse(Some(Failure::ImpossibleSize));
        }
        Asked::Files {
            bytes: Some(bytes),
            free,
            ..
        } => *bytes <= limit && landing::has_room(*bytes, *free),
    };
    if fits && *standing == Standing::Known(Accept::Always) {
        Admission::Accept
    } else {
        Admission::Ask
    }
}

/// Takes one file from the network to its place, and answers the sender.
///
/// `done` hears about it before the sender does: the transfer can only be over
/// after its last file was counted.
pub async fn take(
    expected: Expected,
    landing: Arc<Landing>,
    progress: Arc<Progress>,
    stop: Stop,
    target: oneshot::Sender<FileUploadTarget>,
    done: impl FnOnce(Result<PathBuf, Failure>),
) {
    let (binary_tx, mut chunks) = mpsc::channel(16);
    let (answer, result_rx) = oneshot::channel();
    // When the sender is already gone, the chunks end at once.
    let _ = target.send(FileUploadTarget::Stream {
        binary_tx,
        result_rx,
    });

    let staged = landing.staged();
    let mut written = 0;
    let content = tokio::select! {
        biased;
        why = stop.stopped() => Err(why),
        content = write(&staged, &expected, &mut chunks, &progress, &mut written) => content,
    };
    // To a sender that announced a checksum, a file that does not match is
    // refused by the core, with the status that lets it try again, but only
    // after hearing that this side did its part.
    let is_written = content.is_ok();
    let result = match content {
        Ok(Content::Right) => place(&landing, &staged, expected).await,
        Ok(Content::Wrong) => Err(Failure::Damaged),
        Err(why) => Err(why),
    };
    let said = match &result {
        Err(why) if !is_written || *why != Failure::Damaged => Err(format!("{why:?}")),
        _ => Ok(()),
    };
    if result.is_err() {
        let _ = tokio::fs::remove_file(&staged).await;
        progress.take_back(written);
    }
    progress.touch();
    done(result);
    let _ = answer.send(said);
}

/// Whether a whole file is the one that was announced, by its checksum.
enum Content {
    Right,
    Wrong,
}

async fn write(
    staged: &Path,
    expected: &Expected,
    chunks: &mut mpsc::Receiver<Bytes>,
    progress: &Progress,
    written: &mut u64,
) -> Result<Content, Failure> {
    let folder = staged.parent().unwrap_or(staged);
    let failed = |error: io::Error| landing::cannot_write(folder, &error);
    let file = File::options()
        .write(true)
        .create_new(true)
        .open(staged)
        .await
        .map_err(failed)?;
    let mut file = BufWriter::with_capacity(512 * 1024, file);
    let mut next_look = 0;
    while let Some(chunk) = chunks.recv().await {
        if *written >= next_look {
            next_look = *written + LOOK;
            let needed = expected.bytes.saturating_sub(*written);
            let free = landing::free(folder);
            if !landing::has_room(needed, free) {
                let free = free.unwrap_or(0);
                return Err(Failure::NoRoom { needed, free });
            }
        }
        let bytes = chunk.len() as u64;
        // A sender that lies about the size could fill the disk.
        if *written + bytes > expected.bytes {
            return Err(Failure::Damaged);
        }
        file.write_all(&chunk).await.map_err(failed)?;
        *written += bytes;
        progress.add(bytes);
    }
    file.flush().await.map_err(failed)?;
    if *written < expected.bytes {
        return Err(Failure::Cut);
    }

    if let Some(sha256) = &expected.sha256 {
        let content = FileContent::Path(staged.into());
        // Interrupted with the whole of `take`.
        let actual = hash::sha256_file_content(content, &Stop::default().token(), |_| {
            progress.touch();
        })
        .await
        .map_err(|error| failed(io::Error::other(error.to_string())))?;
        if !actual.eq_ignore_ascii_case(sha256) {
            return Ok(Content::Wrong);
        }
    }
    if let Some(modified) = expected.modified {
        let file = file.into_inner().into_std().await;
        // A disk that keeps no date does not lose the file.
        if let Err(error) = file.set_modified(modified) {
            tracing::info!("cannot set the date of a received file: {error}");
        }
    }
    Ok(Content::Right)
}

async fn place(
    landing: &Arc<Landing>,
    staged: &Path,
    expected: Expected,
) -> Result<PathBuf, Failure> {
    let (landing, staged) = (landing.clone(), staged.to_path_buf());
    tokio::task::spawn_blocking(move || landing.place(&staged, &expected.parts))
        .await
        .expect("placing a file does not panic")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64, kind: &str, preview: Option<&str>) -> FileDto {
        FileDto {
            id: name.to_string(),
            file_name: name.to_string(),
            size,
            file_type: kind.to_string(),
            sha256: None,
            preview: preview.map(str::to_string),
            metadata: None,
        }
    }

    fn offer(files: &[FileDto]) -> HashMap<String, FileDto> {
        files
            .iter()
            .map(|file| (file.id.clone(), file.clone()))
            .collect()
    }

    #[test]
    fn only_a_whole_text_is_a_message() {
        let text =
            |size, kind, preview| message(&offer(&[file("a", size, kind, preview)])).map(str::len);
        assert_eq!(text(5, "text/plain", Some("hello")), Some(5));
        assert_eq!(text(5, "text", Some("hello")), Some(5));
        assert_eq!(text(6, "text/plain", Some("hello")), None, "a part of it");
        assert_eq!(text(5, "image/png", Some("hello")), None);
        assert_eq!(text(5, "text/plain", None), None);
        let long = "x".repeat(LONGEST_MESSAGE + 1);
        assert_eq!(text(long.len() as u64, "text/plain", Some(&long)), None);
        let two = [
            file("a", 1, "text", Some("a")),
            file("b", 1, "text", Some("b")),
        ];
        assert_eq!(message(&offer(&two)), None);
    }

    #[test]
    fn sizes_that_do_not_add_up_are_caught() {
        let sizes = [file("a", u64::MAX, "", None), file("b", 1, "", None)];
        assert_eq!(total(&offer(&sizes[..1])), Some(u64::MAX));
        assert_eq!(total(&offer(&sizes)), None);
    }

    #[test]
    fn only_a_trusted_device_enters_without_a_question() {
        use Admission::{Accept as Enter, Ask, Refuse};
        use Standing::{Known, Unknown};
        let impostor = Standing::Impostor { known_as: None };
        let trusted = Known(Accept::Always);
        let asking = Known(Accept::Ask);
        let files = |bytes, free| Asked::Files {
            count: 3,
            bytes: Some(bytes),
            free: Some(free),
        };
        let small = files(10, landing::RESERVE * 2);
        let everyone =
            |standing: &Standing, asked: &Asked| admit(Door::Everyone, 100, standing, asked);

        assert_eq!(everyone(&trusted, &small), Enter);
        assert_eq!(everyone(&asking, &small), Ask);
        assert_eq!(everyone(&Unknown, &small), Ask);
        assert_eq!(everyone(&impostor, &small), Ask);
        assert_eq!(everyone(&trusted, &Asked::Message), Enter);
        assert_eq!(everyone(&Unknown, &Asked::Message), Ask);
        assert_eq!(
            everyone(&trusted, &files(101, u64::MAX)),
            Ask,
            "over the limit"
        );
        assert_eq!(everyone(&trusted, &files(10, 10)), Ask, "no room");

        let known = |standing: &Standing| admit(Door::Known, 100, standing, &small);
        assert_eq!(known(&trusted), Enter);
        assert_eq!(known(&asking), Ask);
        assert_eq!(known(&Unknown), Refuse(None));
        assert_eq!(known(&impostor), Refuse(None));
        assert_eq!(admit(Door::Nobody, 100, &trusted, &small), Refuse(None));

        let many = Asked::Files {
            count: MOST_FILES + 1,
            bytes: Some(1),
            free: None,
        };
        assert_eq!(
            everyone(&trusted, &many),
            Refuse(Some(Failure::TooManyFiles))
        );
        let absurd = Asked::Files {
            count: 1,
            bytes: None,
            free: None,
        };
        assert_eq!(
            everyone(&trusted, &absurd),
            Refuse(Some(Failure::ImpossibleSize))
        );
    }
}
