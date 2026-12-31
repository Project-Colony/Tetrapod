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

/// Removes a file, if there is one.
pub fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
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

/// A path as text, or as it is when it is not text: names on Linux can hold any
/// byte.
pub mod any_path {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Written {
        Text(String),
        Raw(OsString),
    }

    pub fn serialize<S: Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
        let written = match path.to_str() {
            Some(text) => Written::Text(text.to_string()),
            None => Written::Raw(path.into()),
        };
        written.serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PathBuf, D::Error> {
        Ok(match Written::deserialize(deserializer)? {
            Written::Text(text) => text.into(),
            Written::Raw(raw) => raw.into(),
        })
    }
}

/// A date in nanoseconds, before 1970 too: some cameras and archives give such
/// a date to their files.
pub mod any_date {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    pub fn serialize<S: Serializer>(
        date: &Option<SystemTime>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let nanoseconds = |time: Duration| i64::try_from(time.as_nanos()).ok();
        let written = date.and_then(|date| match date.duration_since(UNIX_EPOCH) {
            Ok(after) => nanoseconds(after),
            Err(before) => nanoseconds(before.duration()).map(|before| -before),
        });
        written.serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<SystemTime>, D::Error> {
        let written = Option::<i64>::deserialize(deserializer)?;
        Ok(written.and_then(|date| {
            let time = Duration::from_nanos(date.unsigned_abs());
            if date < 0 {
                UNIX_EPOCH.checked_sub(time)
            } else {
                UNIX_EPOCH.checked_add(time)
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    #[derive(Debug, PartialEq, Serialize, serde::Deserialize)]
    struct Kept {
        #[serde(with = "any_path")]
        path: PathBuf,
        #[serde(with = "any_date")]
        date: Option<SystemTime>,
    }

    #[test]
    fn any_file_can_be_written_down() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("kept.json");
        let day = Duration::from_secs(86_400);
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut all = vec![
            ("/home/ada/été.jpg".into(), Some(UNIX_EPOCH + day)),
            // From before 1970, or without a date.
            ("/a \"b\"\n".into(), Some(UNIX_EPOCH - day)),
            ("/c".into(), None),
        ];
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            let raw = std::ffi::OsString::from_vec(vec![b'/', 0xFF, b'x']);
            all.push((raw.into(), None));
        }
        let all: Vec<Kept> = all
            .into_iter()
            .map(|(path, date)| Kept { path, date })
            .collect();
        save(&file, &all).unwrap();
        assert_eq!(load::<Vec<Kept>>(&file).unwrap().unwrap(), all);
        assert!(fs::read_to_string(&file).unwrap().contains("/home/ada/été"));
    }
}
