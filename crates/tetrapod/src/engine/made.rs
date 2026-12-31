//! The folders that were made for what a device sent, which it may complete if
//! the user wants it.

use super::files;
use super::fingerprint::Fingerprint;
use super::landing::Old;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

/// The folders kept, for all the devices.
const MOST: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Made {
    device: Fingerprint,
    #[serde(flatten)]
    old: Old,
}

/// The list, and the file that holds it.
pub struct Folders {
    path: PathBuf,
    made: Vec<Made>,
}

impl Folders {
    /// Without the list, a folder is a new one again: nothing to tell the user.
    pub fn open(path: PathBuf) -> Self {
        let made = files::load(&path).unwrap_or_else(|error| {
            tracing::warn!("cannot read the list of received folders: {error}");
            None
        });
        Self {
            path,
            made: made.unwrap_or_default(),
        }
    }

    /// The folders that came from `device`, the last ones first.
    pub fn of(&self, device: &Fingerprint) -> Vec<Old> {
        let made = self.made.iter().rev().filter(|made| made.device == *device);
        made.map(|made| made.old.clone()).collect()
    }

    /// Notes folders that a transfer made or completed.
    pub fn note(&mut self, device: &Fingerprint, folders: &[Old]) -> io::Result<()> {
        if folders.is_empty() {
            return Ok(());
        }
        for old in folders {
            self.made
                .retain(|made| made.device != *device || made.old.at != old.at);
            self.made.push(Made {
                device: device.clone(),
                old: old.clone(),
            });
        }
        let extra = self.made.len().saturating_sub(MOST);
        self.made.drain(..extra);
        files::save(&self.path, &self.made)
    }

    pub fn forget(&mut self, device: &Fingerprint) -> io::Result<()> {
        let before = self.made.len();
        self.made.retain(|made| made.device != *device);
        if self.made.len() == before {
            return Ok(());
        }
        files::save(&self.path, &self.made)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::folder::Mark;
    use std::fs;
    use std::path::Path;

    fn device(digit: char) -> Fingerprint {
        Fingerprint::parse(&digit.to_string().repeat(64)).unwrap()
    }

    fn old(root: &Path, name: &str) -> Old {
        let at = root.join(name);
        fs::create_dir_all(&at).unwrap();
        Old {
            sent: "Camera".to_string(),
            mark: Mark::at(&at).unwrap(),
            at,
        }
    }

    #[test]
    fn a_folder_belongs_to_the_device_that_sent_it() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("folders.json");
        let mut folders = Folders::open(path.clone());
        let (first, second) = (old(root.path(), "Camera"), old(root.path(), "Camera (1)"));
        for one in [&first, &second, &first] {
            let one = std::slice::from_ref(one);
            folders.note(&device('A'), one).unwrap();
        }

        let mut folders = Folders::open(path.clone());
        assert_eq!(folders.of(&device('B')), []);
        assert_eq!(folders.of(&device('A')), [first, second], "the last first");
        folders.forget(&device('A')).unwrap();
        assert_eq!(Folders::open(path).of(&device('A')), []);
    }
}
