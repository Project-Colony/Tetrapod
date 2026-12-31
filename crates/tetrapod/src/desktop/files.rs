//! The windows of the system that pick files and folders, and the one that
//! shows a folder.

use crate::engine::weblink::WebLink;
use std::ffi::OsStr;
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
    launch(folder.as_os_str())
}

/// Opens a link in the browser. Only a [`WebLink`]: any other address could
/// start any program.
pub fn open(link: &WebLink) -> io::Result<()> {
    launch(link.address.as_ref())
}

fn launch(what: &OsStr) -> io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = Command::new(program)
        .arg(what)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// The files selected at once. More would only be a long message.
#[cfg(target_os = "linux")]
const MOST_SELECTED: usize = 50;

/// Shows files in the file manager, selected in their folder. Says whether one
/// did. The addresses go over D-Bus, and never to a shell.
#[cfg(target_os = "linux")]
pub async fn show_items(paths: Vec<PathBuf>) -> bool {
    let shown = async {
        let bus = zbus::Connection::session().await?;
        select(&bus, &paths).await
    };
    match tokio::time::timeout(std::time::Duration::from_secs(5), shown).await {
        Ok(Ok(())) => true,
        Ok(Err(error)) => {
            tracing::info!("no file manager shows files: {error}");
            false
        }
        Err(_) => false,
    }
}

#[cfg(not(target_os = "linux"))]
pub async fn show_items(_paths: Vec<PathBuf>) -> bool {
    false
}

#[cfg(target_os = "linux")]
async fn select(bus: &zbus::Connection, paths: &[PathBuf]) -> zbus::Result<()> {
    let there = paths.iter().filter(|path| path.exists());
    let addresses = there.filter_map(|path| localsend::reqwest::Url::from_file_path(path).ok());
    let addresses: Vec<String> = addresses.take(MOST_SELECTED).map(String::from).collect();
    if addresses.is_empty() {
        return Err(zbus::Error::Failure("the files are gone".into()));
    }
    let manager = zbus::Proxy::new(
        bus,
        "org.freedesktop.FileManager1",
        "/org/freedesktop/FileManager1",
        "org.freedesktop.FileManager1",
    )
    .await?;
    manager.call("ShowItems", &(addresses, "")).await
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};

    /// A file manager that writes down what it is asked to show.
    #[derive(Clone, Default)]
    struct Manager(Arc<Mutex<Vec<String>>>);

    #[zbus::interface(name = "org.freedesktop.FileManager1")]
    impl Manager {
        fn show_items(&self, addresses: Vec<String>, _startup_id: String) {
            *self.0.lock().unwrap() = addresses;
        }
    }

    #[tokio::test]
    async fn a_name_is_only_an_address_for_the_file_manager() {
        let manager = Manager::default();
        let (ours, theirs) = UnixStream::pair().unwrap();
        let server = zbus::connection::Builder::unix_stream(theirs)
            .server(zbus::Guid::generate())
            .p2p()
            .serve_at("/org/freedesktop/FileManager1", manager.clone())
            .build();
        let client = zbus::connection::Builder::unix_stream(ours).p2p().build();
        let (_server, client) = tokio::try_join!(server, client).unwrap();

        let folder = tempfile::tempdir().unwrap();
        let names = ["$(touch x) é.png", "a#b?c%41.txt", "gone.txt"];
        let paths = names.map(|name| folder.path().join(name));
        for path in &paths[..2] {
            std::fs::write(path, "x").unwrap();
        }
        select(&client, &paths).await.unwrap();
        let asked = manager.0.lock().unwrap().clone();
        let start = format!("file://{}/", folder.path().display());
        let ends = ["$(touch%20x)%20%C3%A9.png", "a%23b%3Fc%2541.txt"];
        assert_eq!(asked, ends.map(|end| format!("{start}{end}")));

        assert!(select(&client, &paths[2..]).await.is_err());
    }
}
