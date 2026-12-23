//! The JSON files Tetrapod keeps for itself. They say who the user exchanges
//! with, so other users of the computer cannot read them.

use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

/// Reads the file at `path`, `None` when there is none.
pub fn load<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    match fs::read(path) {
        Ok(json) => Ok(Some(serde_json::from_slice(&json)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Writes `value` to `path` without ever leaving a truncated file: the JSON
/// goes to a temporary file in the same folder, reaches the disk, then replaces
/// the old file in one rename.
pub fn save<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let json = serde_json::to_vec_pretty(value)?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("tmp");
    let written = (|| {
        let mut file = open_private(
            fs::File::options().write(true).create(true).truncate(true),
            &temporary,
        )?;
        file.write_all(&json)?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

/// Opens a file that other users cannot read, if this creates it.
pub fn open_private(options: &mut fs::OpenOptions, path: &Path) -> io::Result<fs::File> {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600);
    options.open(path)
}

/// Renames the file at `path` to a free name that ends in `mark`, and says
/// which: it stays there for the user, out of the way of a new one.
pub fn set_aside(path: &Path, mark: &str) -> io::Result<std::path::PathBuf> {
    let aside = (0..)
        .map(|number| match number {
            0 => path.with_extension(mark),
            number => path.with_extension(format!("{number}.{mark}")),
        })
        .find(|candidate| !candidate.exists())
        .expect("the numbers do not run out");
    fs::rename(path, &aside)?;
    Ok(aside)
}
