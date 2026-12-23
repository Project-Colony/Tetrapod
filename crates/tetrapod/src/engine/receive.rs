//! One file on its way from the network to the disk.

use super::computer::Computer;
use super::diary::Diary;
use super::failure::Failure;
use super::folder::SYNCS_AT_ONCE;
use super::landing::{self, Landing};
use super::ledger::Entry;
use super::offer::Expected;
use super::progress::Progress;
use super::stop::Stop;
use bytes::Bytes;
use localsend::http::server::common::save::FileUploadTarget;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::{fs, io};
use tokio::fs::File;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::sync::{mpsc, oneshot};

/// How many bytes are written between two looks at the room on the disk, which
/// something else can fill meanwhile.
const LOOK: u64 = 64_000_000;

/// Where a file goes, and who hears about it on the way.
pub struct Way {
    pub landing: Arc<Landing>,
    /// `None` for a device of which nothing is kept.
    pub diary: Option<Arc<Diary>>,
    pub computer: Arc<dyn Computer>,
    pub progress: Arc<Progress>,
    pub stop: Stop,
}

/// Why a file does not get its name.
enum Wrong {
    /// All of it came, and it is not what was announced.
    Checksum,
    Failed(Failure),
}

impl From<Failure> for Wrong {
    fn from(why: Failure) -> Self {
        Self::Failed(why)
    }
}

/// Takes one file from the network to its place, and answers the sender.
///
/// `done` hears about it before the sender does: the transfer can only be over
/// after its last file was counted.
pub async fn take(
    expected: Expected,
    way: Way,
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

    let mut written = 0;
    let result = receive(expected, &way, &mut chunks, &mut written).await;
    // To a sender that announced a checksum, a file that does not match is
    // refused by the core, with the status that lets it try again, but only
    // after hearing that this side did its part.
    let said = match &result {
        Ok(_) | Err(Wrong::Checksum) => Ok(()),
        Err(Wrong::Failed(why)) => Err(format!("{why:?}")),
    };
    if result.is_err() {
        way.progress.take_back(written);
    }
    way.progress.touch();
    done(result.map_err(|wrong| match wrong {
        Wrong::Checksum => Failure::Damaged,
        Wrong::Failed(why) => why,
    }));
    let _ = answer.send(said);
}

async fn receive(
    expected: Expected,
    way: &Way,
    chunks: &mut mpsc::Receiver<Bytes>,
    written: &mut u64,
) -> Result<PathBuf, Wrong> {
    let (staged, file) = way.landing.stage()?;
    let content = tokio::select! {
        biased;
        why = way.stop.stopped() => Err(why),
        content = write(&expected, way, file, chunks, written) => content,
    };
    let result = match content {
        Ok(sum)
            if expected
                .sha256
                .as_ref()
                .is_some_and(|wanted| !wanted.eq_ignore_ascii_case(&sum)) =>
        {
            Err(Wrong::Checksum)
        }
        Ok(sum) => place(expected, way, staged.clone(), sum).await,
        Err(why) => Err(why.into()),
    };
    if result.is_err() {
        way.landing.discard(&staged);
    }
    result
}

/// Writes a file to the end, and gives its checksum.
async fn write(
    expected: &Expected,
    way: &Way,
    file: fs::File,
    chunks: &mut mpsc::Receiver<Bytes>,
    written: &mut u64,
) -> Result<String, Failure> {
    let folder = way.landing.folder();
    let failed = |error: io::Error| landing::cannot_write(folder, &error);
    let mut file = BufWriter::with_capacity(512 * 1024, File::from_std(file));
    let mut sum = Sha256::new();
    let mut next_look = 0;
    while let Some(chunk) = chunks.recv().await {
        if *written >= next_look {
            next_look = *written + LOOK;
            let needed = expected.bytes.saturating_sub(*written);
            let free = way.computer.room(folder);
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
        sum.update(&chunk);
        file.write_all(&chunk).await.map_err(failed)?;
        *written += bytes;
        way.progress.add(bytes);
    }
    file.flush().await.map_err(failed)?;
    if *written < expected.bytes {
        return Err(Failure::Cut);
    }
    // Its name must not be on the disk before what it holds: the sender would
    // not send it again after a power cut.
    if !SYNCS_AT_ONCE {
        file.get_ref().sync_all().await.map_err(failed)?;
    }
    if let Some(modified) = expected.modified {
        let file = file.into_inner().into_std().await;
        // A disk that keeps no date does not lose the file.
        if let Err(error) = file.set_modified(modified) {
            tracing::info!("cannot set the date of a received file: {error}");
        }
    }
    let mut text = String::with_capacity(64);
    for byte in sum.finalize() {
        let _ = write!(text, "{byte:02x}");
    }
    Ok(text)
}

/// Gives a whole file its name, and notes that it came.
async fn place(
    expected: Expected,
    way: &Way,
    staged: String,
    sha256: String,
) -> Result<PathBuf, Wrong> {
    let (landing, diary) = (way.landing.clone(), way.diary.clone());
    let placed = tokio::task::spawn_blocking(move || {
        let at = landing.place(&staged, &expected.parts)?;
        if let Some(diary) = diary {
            diary.arrived(&Entry {
                sent: expected.name(),
                bytes: expected.bytes,
                dated: expected.modified,
                sha256,
                written: fs::symlink_metadata(&at)
                    .and_then(|details| details.modified())
                    .ok(),
                at: at.clone(),
            });
        }
        Ok(at)
    });
    placed
        .await
        .expect("placing a file does not panic")
        .map_err(Wrong::Failed)
}
