//! The windows of the system that pick files and folders, and the one that
//! shows a folder.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What came back from the window of the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picked {
    Paths(Vec<PathBuf>),
    /// The user closed it.
    Nothing,
    /// This desktop has no such window.
    NoPicker,
}

pub async fn pick_files(title: String) -> Picked {
    if !has_picker().await {
        return Picked::NoPicker;
    }
    let dialog = rfd::AsyncFileDialog::new().set_title(title);
    picked(dialog.pick_files().await)
}

pub async fn pick_folders(title: String) -> Picked {
    if !has_picker().await {
        return Picked::NoPicker;
    }
    let dialog = rfd::AsyncFileDialog::new().set_title(title);
    picked(dialog.pick_folders().await)
}

pub async fn pick_folder(title: String) -> Picked {
    if !has_picker().await {
        return Picked::NoPicker;
    }
    let dialog = rfd::AsyncFileDialog::new().set_title(title);
    picked(dialog.pick_folder().await.map(|folder| vec![folder]))
}

fn picked(handles: Option<Vec<rfd::FileHandle>>) -> Picked {
    let paths: Vec<PathBuf> = handles
        .unwrap_or_default()
        .iter()
        .map(|handle| handle.path().to_path_buf())
        .collect();
    if paths.is_empty() {
        Picked::Nothing
    } else {
        Picked::Paths(paths)
    }
}

/// rfd asks the desktop portal, then zenity, and says nothing when both are
/// missing, which is common on a compositor without a desktop.
#[cfg(target_os = "linux")]
async fn has_picker() -> bool {
    let portal = async {
        let bus = zbus::Connection::session().await?;
        let portal = zbus::Proxy::new(
            &bus,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.FileChooser",
        )
        .await?;
        portal.get_property::<u32>("version").await
    };
    let answered = tokio::time::timeout(std::time::Duration::from_secs(5), portal).await;
    matches!(answered, Ok(Ok(_)))
        || std::env::var_os("PATH").is_some_and(|folders| {
            std::env::split_paths(&folders).any(|folder| folder.join("zenity").exists())
        })
}

#[cfg(not(target_os = "linux"))]
async fn has_picker() -> bool {
    true
}

/// Opens a folder in the file manager. Never a file: what was received is not
/// opened, and its name is not given to another program.
pub fn show(folder: &Path) -> io::Result<()> {
    if !folder.is_dir() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = Command::new(program)
        .arg(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
