//! What was copied in another program. iced reads text only, and a file manager
//! copies files.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Copied {
    Files(Vec<PathBuf>),
    Text(String),
    Nothing,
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
