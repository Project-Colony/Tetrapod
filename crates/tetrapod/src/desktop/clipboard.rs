//! What was copied in another program. iced reads text only, and a file manager
//! copies files.

use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Copied {
    Files(Vec<PathBuf>),
    Text(String),
    Nothing,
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

pub async fn read() -> Copied {
    // The program that made the copy gives it, and may be slow.
    let reading = tokio::task::spawn_blocking(|| {
        let mut clipboard = arboard::Clipboard::new()?;
        match clipboard.get().file_list() {
            Ok(files) if !files.is_empty() => return Ok(Copied::Files(files)),
            Ok(_) | Err(arboard::Error::ContentNotAvailable) => {}
            Err(error) => tracing::info!("no files in the clipboard: {error}"),
        }
        match clipboard.get_text() {
            Ok(text) if !text.trim().is_empty() => Ok(Copied::Text(text)),
            Ok(_) | Err(arboard::Error::ContentNotAvailable) => Ok(Copied::Nothing),
            Err(error) => Err(error),
        }
    });
    match reading.await {
        Ok(Ok(copied)) => copied,
        Ok(Err(error)) => {
            tracing::warn!("cannot read the clipboard: {error}");
            Copied::Nothing
        }
        Err(_) => Copied::Nothing,
    }
}
