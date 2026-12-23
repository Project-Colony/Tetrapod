//! The folders that were made for what a device sent, which it may complete if
//! the user wants it, and the transfers that ended before all had arrived,
//! which go on where they were.

use super::files::{self, any_date, any_path};
use super::fingerprint::Fingerprint;
use super::landing::Old;
use super::offer::Expected;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The folders kept, for all the devices.
const MOST: usize = 500;

/// How long the rest of a transfer can come without a question: as long as
/// another Tetrapod keeps it.
const GOES_ON: Duration = Duration::from_secs(7 * 24 * 3600);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Made {
    device: Fingerprint,
    #[serde(flatten)]
    old: Old,
    /// The user said once and for all that this device completes it.
    #[serde(default)]
    always: bool,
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

    /// The folders that came from `device`, the last ones first, and whether it
    /// completes each without a question.
    pub fn of(&self, device: &Fingerprint) -> Vec<(Old, bool)> {
        let made = self.made.iter().rev().filter(|made| made.device == *device);
        made.map(|made| (made.old.clone(), made.always)).collect()
    }

    /// Notes folders that a transfer made or completed. `None` leaves what was
    /// allowed as it is.
    pub fn note(
        &mut self,
        device: &Fingerprint,
        folders: &[Old],
        always: Option<bool>,
    ) -> io::Result<()> {
        if folders.is_empty() {
            return Ok(());
        }
        for old in folders {
            let is_it = |made: &Made| made.device == *device && made.old.at == old.at;
            let before = self.made.iter().position(is_it);
            let before = before.map(|at| self.made.remove(at));
            let was = before.is_some_and(|made| made.always && made.old.mark == old.mark);
            self.made.push(Made {
                device: device.clone(),
                old: old.clone(),
                always: always.unwrap_or(was),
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

/// A file that the user has accepted and that has not arrived.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Rest {
    sent: String,
    bytes: u64,
    #[serde(with = "any_date")]
    dated: Option<SystemTime>,
}

/// A transfer that ended too early.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Begun {
    when: SystemTime,
    /// Where the user wanted it.
    #[serde(with = "any_path")]
    pub folder: PathBuf,
    /// Those that were made for it.
    pub folders: Vec<Old>,
    /// It was accepted without a question: so is its rest, and it counts in the
    /// limits.
    pub alone: bool,
    rest: Vec<Rest>,
}

impl Begun {
    pub fn new<'a>(
        now: SystemTime,
        folder: PathBuf,
        folders: Vec<Old>,
        alone: bool,
        rest: impl IntoIterator<Item = &'a Expected>,
    ) -> Self {
        let rest = rest.into_iter().map(|file| Rest {
            sent: file.name(),
            bytes: file.bytes,
            dated: file.modified,
        });
        Self {
            when: now,
            folder,
            folders,
            alone,
            rest: rest.collect(),
        }
    }

    pub fn read(path: &Path) -> Option<Self> {
        files::load(path).unwrap_or_else(|error| {
            tracing::warn!("cannot read what is left of a transfer: {error}");
            None
        })
    }

    /// Whether these files, and there are some, are all among what the user has
    /// accepted.
    pub fn covers<'a>(
        &self,
        files: impl IntoIterator<Item = &'a Expected>,
        now: SystemTime,
    ) -> bool {
        // A clock that was set back keeps nothing open.
        if now.duration_since(self.when).is_ok_and(|age| age < GOES_ON) {
            let key = |rest: &Rest| (rest.sent.clone(), rest.bytes, rest.dated);
            let rest: std::collections::HashSet<_> = self.rest.iter().map(key).collect();
            let mut files = files.into_iter().peekable();
            files.peek().is_some()
                && files.all(|file| rest.contains(&(file.name(), file.bytes, file.modified)))
        } else {
            false
        }
    }
}

pub fn rest_path(folder: &Path, device: &Fingerprint) -> PathBuf {
    folder.join(format!("{}.rest.json", device.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::folder::Mark;
    use std::fs;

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
        folders
            .note(&device('A'), std::slice::from_ref(&first), Some(true))
            .unwrap();
        folders
            .note(&device('A'), std::slice::from_ref(&second), None)
            .unwrap();
        folders
            .note(&device('A'), std::slice::from_ref(&first), None)
            .unwrap();

        let mut folders = Folders::open(path.clone());
        assert_eq!(folders.of(&device('B')), []);
        let kept = [(first.clone(), true), (second, false)];
        assert_eq!(folders.of(&device('A')), kept, "what was allowed stays");

        // Another folder at the same place is not the one that was allowed.
        // Windows gives it the date of the first one, for a while.
        #[cfg(unix)]
        {
            fs::rename(&first.at, root.path().join("moved")).unwrap();
            let another = old(root.path(), "Camera");
            folders
                .note(&device('A'), std::slice::from_ref(&another), None)
                .unwrap();
            assert_eq!(folders.of(&device('A'))[0], (another, false));
        }

        folders.forget(&device('A')).unwrap();
        assert_eq!(Folders::open(path).of(&device('A')), []);
    }

    #[test]
    fn only_the_rest_of_what_was_accepted_goes_on() {
        let file = |name: &str, bytes| Expected {
            parts: vec!["Camera".to_string(), name.to_string()],
            bytes,
            modified: None,
            sha256: None,
            is_renamed: false,
        };
        let all = [file("1.jpg", 1), file("2.jpg", 2)];
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("rest.json");
        let start = SystemTime::now();
        let begun = Begun::new(start, root.path().into(), Vec::new(), false, &all);
        files::save(&path, &begun).unwrap();
        let begun = Begun::read(&path).unwrap();

        let soon = start + Duration::from_secs(60);
        assert!(begun.covers(&all, soon));
        assert!(begun.covers(&all[1..], soon));
        assert!(!begun.covers(&[], soon));
        assert!(!begun.covers(&[file("2.jpg", 3)], soon), "another size");
        assert!(!begun.covers(&[file("1.jpg", 1), file("3.jpg", 1)], soon));
        assert!(!begun.covers(&all, start + GOES_ON));
        assert!(!begun.covers(&all, start - Duration::from_secs(1)));
    }
}
