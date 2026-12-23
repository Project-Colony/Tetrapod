//! What was copied in another program. iced reads text only, and a file manager
//! copies files.

use super::given::{self, Given, Why};
use jiff::ZonedDateTime;
use std::borrow::Cow;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Copied {
    Given(Given),
    /// A picture, which is a file from now on.
    Picture(PathBuf),
}

/// Holds what was copied here: under X11, it is gone with the program that has
/// it.
static HELD: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

/// Gives what was copied to the desktop, where one keeps it. To call before the
/// end of the program.
pub fn let_go() {
    drop(HELD.lock().ok().and_then(|mut held| held.take()));
}

/// Puts files in the clipboard, as a file manager does. Says whether it worked.
pub async fn put_files(paths: Vec<PathBuf>) -> bool {
    let put = tokio::task::spawn_blocking(move || {
        let mut clipboard = arboard::Clipboard::new()?;
        clipboard.set().file_list(&paths)?;
        if let Ok(mut held) = HELD.lock() {
            *held = Some(clipboard);
        }
        Ok::<_, arboard::Error>(())
    });
    match put.await {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            tracing::warn!("cannot copy files: {error}");
            false
        }
        Err(_) => false,
    }
}

/// Files, else a text, else a picture. The picture is written in `folder`, under
/// a name that starts with `word`.
pub async fn read(folder: io::Result<PathBuf>, word: String) -> Copied {
    // The program that made the copy gives it, and may be slow.
    let reading = tokio::task::spawn_blocking(move || {
        let mut clipboard = arboard::Clipboard::new().map_err(io::Error::other)?;
        match clipboard.get().file_list() {
            Ok(paths) if !paths.is_empty() => {
                return Ok(Copied::Given(Given::Files { paths, left: 0 }));
            }
            Ok(_) | Err(arboard::Error::ContentNotAvailable) => {}
            Err(error) => tracing::info!("no files in the clipboard: {error}"),
        }
        // A spreadsheet copies its cells as a picture too.
        if has_plain_text()
            && let Some(text) = asked(clipboard.get_text())?
            && !text.trim().is_empty()
        {
            return Ok(Copied::Given(given::text(text)));
        }
        if let Some(picture) = asked(clipboard.get_image())? {
            return save(&folder?, &word, &picture, &ZonedDateTime::now()).map(Copied::Picture);
        }
        Ok(Copied::Given(Given::Nothing(Why::Empty)))
    });
    match reading.await {
        Ok(Ok(copied)) => copied,
        Ok(Err(error)) => {
            tracing::warn!("cannot read the clipboard: {error}");
            Copied::Given(Given::Nothing(Why::Unreadable))
        }
        Err(_) => Copied::Given(Given::Nothing(Why::Unreadable)),
    }
}

/// `None` when there is nothing of this kind.
fn asked<T>(content: Result<T, arboard::Error>) -> io::Result<Option<T>> {
    match content {
        Ok(content) => Ok(Some(content)),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(error) => Err(io::Error::other(error)),
    }
}

/// Whether a text in the clipboard is one. A browser that copies a picture adds
/// the page around it, which arboard takes for a text under Wayland.
#[cfg(target_os = "linux")]
fn has_plain_text() -> bool {
    use wl_clipboard_rs::paste::{ClipboardType, Seat, get_mime_types};
    match get_mime_types(ClipboardType::Regular, Seat::Unspecified) {
        Ok(types) => types.iter().any(|one| is_plain(one)),
        // X11, or nothing copied.
        Err(_) => true,
    }
}

#[cfg(target_os = "linux")]
fn is_plain(mime: &str) -> bool {
    mime.starts_with("text/plain") || matches!(mime, "UTF8_STRING" | "STRING" | "TEXT")
}

#[cfg(not(target_os = "linux"))]
fn has_plain_text() -> bool {
    true
}

/// Writes a picture as a PNG that has the date and the time in its name.
fn save(
    folder: &Path,
    word: &str,
    picture: &arboard::ImageData<'_>,
    now: &ZonedDateTime,
) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    // No colon: Windows and USB sticks refuse it.
    let name = format!("{word} {}", now.strftime("%Y-%m-%d %H.%M"));
    let (path, file) = (0..)
        .map(|number| {
            let end: Cow<str> = match number {
                0 => "".into(),
                number => format!(" ({number})").into(),
            };
            let path = folder.join(format!("{name}{end}.png"));
            (path.clone(), create(&path))
        })
        .find(|(_, file)| {
            let is_taken = |error: &io::Error| error.kind() == io::ErrorKind::AlreadyExists;
            !file.as_ref().is_err_and(is_taken)
        })
        .expect("the numbers do not run out");
    let written = file.and_then(|file| encode(file, picture));
    if let Err(error) = written {
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

/// A new file that other users cannot read: a picture can show anything.
fn create(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

fn encode(file: File, picture: &arboard::ImageData<'_>) -> io::Result<()> {
    let side = |length: usize| u32::try_from(length).map_err(io::Error::other);
    let (width, height) = (side(picture.width)?, side(picture.height)?);
    let mut encoder = png::Encoder::new(io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&picture.bytes)?;
    Ok(writer.finish()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_becomes_a_dated_file_and_replaces_none() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("pasted");
        let bytes: Vec<u8> = (0..3 * 2 * 4).collect();
        let picture = arboard::ImageData {
            width: 3,
            height: 2,
            bytes: bytes.clone().into(),
        };
        let now: ZonedDateTime = "2026-12-22T18:42:07+01:00[Europe/Brussels]"
            .parse()
            .unwrap();
        let first = save(&folder, "Image", &picture, &now).unwrap();
        let second = save(&folder, "Image", &picture, &now).unwrap();
        assert_eq!(first, folder.join("Image 2026-12-22 18.42.png"));
        assert_eq!(second, folder.join("Image 2026-12-22 18.42 (1).png"));

        let file = io::BufReader::new(File::open(&second).unwrap());
        let mut reader = png::Decoder::new(file).read_info().unwrap();
        let mut read = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut read).unwrap();
        assert_eq!((info.width, info.height), (3, 2));
        assert_eq!(read, bytes);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&first).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        // Fewer signs than a picture of this size has: no file is left.
        let broken = arboard::ImageData {
            bytes: vec![0; 5].into(),
            ..picture
        };
        assert!(save(&folder, "Broken", &broken, &now).is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_page_around_a_picture_is_no_text() {
        assert!(is_plain("text/plain;charset=utf-8") && is_plain("UTF8_STRING"));
        assert!(!is_plain("text/html") && !is_plain("image/png"));
    }
}
