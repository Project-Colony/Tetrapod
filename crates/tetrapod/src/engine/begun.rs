//! The transfers that a device has begun, written down when the user accepts
//! them. What has not arrived of one that was cut, on either side, goes on where
//! it was, without another question.

use super::files::{self, any_date, any_path};
use super::fingerprint::Fingerprint;
use super::landing::Old;
use super::offer::Expected;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How long the rest of a transfer can come without a question: as long as
/// another Tetrapod keeps it.
const GOES_ON: Duration = Duration::from_secs(7 * 24 * 3600);

/// The transfers kept for one device, the last ones.
const MOST: usize = 10;

/// A file that the user has accepted and that has not arrived.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rest {
    sent: String,
    bytes: u64,
    #[serde(with = "any_date")]
    dated: Option<SystemTime>,
}

impl Rest {
    pub fn of(file: &Expected) -> Self {
        Self {
            sent: file.name(),
            bytes: file.bytes,
            dated: file.modified,
        }
    }
}

/// A transfer of which something is missing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Begun {
    /// The name of the transfer for the core.
    pub session: String,
    pub when: SystemTime,
    /// Where the user wanted it.
    #[serde(with = "any_path")]
    pub folder: PathBuf,
    /// Those that were made for it, or that it completes.
    pub folders: Vec<Old>,
    /// It was accepted without a question: so is its rest, and it counts in the
    /// limits.
    pub alone: bool,
    pub rest: Vec<Rest>,
}

impl Begun {
    /// Whether these files, and there are some, are all among what the user has
    /// accepted.
    pub fn covers<'a>(
        &self,
        files: impl IntoIterator<Item = &'a Expected>,
        now: SystemTime,
    ) -> bool {
        if !self.is_open(now) {
            return false;
        }
        let rest: HashSet<&Rest> = self.rest.iter().collect();
        let mut files = files.into_iter().map(Rest::of).peekable();
        files.peek().is_some() && files.all(|file| rest.contains(&file))
    }

    fn is_open(&self, now: SystemTime) -> bool {
        // A clock that was set back keeps nothing open.
        now.duration_since(self.when).is_ok_and(|age| age < GOES_ON)
    }
}

pub fn path(lists: &Path, device: &Fingerprint) -> PathBuf {
    lists.join(format!("{}.begun.json", device.as_str()))
}

/// The transfers of a device, the first ones first. A list that cannot be read
/// costs a question.
pub fn read(lists: &Path, device: &Fingerprint) -> Vec<Begun> {
    let begun = files::load(&path(lists, device)).unwrap_or_else(|error| {
        tracing::warn!("cannot read what is left of the transfers: {error}");
        None
    });
    begun.unwrap_or_default()
}

fn write(lists: &Path, device: &Fingerprint, begun: &[Begun]) -> io::Result<()> {
    let path = path(lists, device);
    if begun.is_empty() {
        files::remove(&path)
    } else {
        files::save(&path, &begun)
    }
}

/// Notes a transfer that begins. It takes the place of the one it goes `on`
/// with, whose other files are still wanted.
pub fn begin(
    lists: &Path,
    device: &Fingerprint,
    mut new: Begun,
    on: Option<&str>,
) -> io::Result<()> {
    let mut all = read(lists, device);
    all.retain(|one| one.is_open(new.when));
    let before = all.iter().position(|one| Some(one.session.as_str()) == on);
    if let Some(before) = before.map(|at| all.remove(at)) {
        let known: HashSet<Rest> = new.rest.iter().cloned().collect();
        let others = before.rest.into_iter().filter(|one| !known.contains(one));
        new.rest.extend(others);
    }
    all.push(new);
    let extra = all.len().saturating_sub(MOST);
    all.drain(..extra);
    write(lists, device, &all)
}

/// Notes a folder that was made for a transfer.
pub fn made(lists: &Path, device: &Fingerprint, session: &str, folder: &Old) -> io::Result<()> {
    let mut all = read(lists, device);
    let Some(one) = all.iter_mut().find(|one| one.session == session) else {
        return Ok(());
    };
    one.folders.push(folder.clone());
    write(lists, device, &all)
}

/// Notes the end of a transfer: what `arrived` is no longer missing, from it or
/// from another one. `folders` are all of its own. Its rest is forgotten when
/// nobody wants it any more.
pub fn end(
    lists: &Path,
    device: &Fingerprint,
    session: &str,
    folders: Vec<Old>,
    arrived: &HashSet<Rest>,
    is_wanted: bool,
) -> io::Result<()> {
    let mut all = read(lists, device);
    if let Some(one) = all.iter_mut().find(|one| one.session == session) {
        one.folders = folders;
    }
    for one in &mut all {
        one.rest.retain(|file| !arrived.contains(file));
    }
    all.retain(|one| !one.rest.is_empty() && (is_wanted || one.session != session));
    write(lists, device, &all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device() -> Fingerprint {
        Fingerprint::parse(&"A".repeat(64)).unwrap()
    }

    fn file(name: &str, bytes: u64) -> Expected {
        Expected {
            parts: vec!["Camera".to_string(), name.to_string()],
            bytes,
            modified: None,
            sha256: None,
            is_renamed: false,
        }
    }

    fn begun(session: &str, when: SystemTime, files: &[Expected]) -> Begun {
        Begun {
            session: session.to_string(),
            when,
            folder: "/received".into(),
            folders: Vec::new(),
            alone: false,
            rest: files.iter().map(Rest::of).collect(),
        }
    }

    #[test]
    fn only_the_rest_of_what_was_accepted_goes_on() {
        let all = [file("1.jpg", 1), file("2.jpg", 2)];
        let start = SystemTime::now();
        let begun = begun("one", start, &all);
        let soon = start + Duration::from_secs(60);
        assert!(begun.covers(&all, soon));
        assert!(begun.covers(&all[1..], soon));
        assert!(!begun.covers(&[], soon));
        assert!(!begun.covers(&[file("2.jpg", 3)], soon), "another size");
        assert!(!begun.covers(&[file("1.jpg", 1), file("3.jpg", 1)], soon));
        assert!(!begun.covers(&all, start + GOES_ON));
        assert!(!begun.covers(&all, start - Duration::from_secs(1)));
    }

    #[test]
    fn each_transfer_has_its_own_rest() {
        let root = tempfile::tempdir().unwrap();
        let (lists, device) = (root.path(), device());
        let now = SystemTime::now();
        let names: Vec<_> = (0..5).map(|one| file(&one.to_string(), 1)).collect();
        let begin = |session, files, on| {
            begin(lists, &device, begun(session, now, files), on).unwrap();
        };
        let end = |session: &str, files: &[Expected], is_wanted| {
            let arrived = files.iter().map(Rest::of).collect();
            end(lists, &device, session, Vec::new(), &arrived, is_wanted).unwrap();
        };
        let left = || -> Vec<(String, usize)> {
            let all = read(lists, &device).into_iter();
            all.map(|one| (one.session, one.rest.len())).collect()
        };

        begin("camera", &names[..3], None);
        end("camera", &names[..1], true);
        begin("note", &names[3..4], None);
        assert_eq!(left(), [("camera".into(), 2), ("note".into(), 1)]);
        end("note", &names[3..4], true);
        assert_eq!(
            left(),
            [("camera".into(), 2)],
            "another one changes nothing"
        );

        // A part of the rest comes, and is cut too.
        begin("more", &names[1..2], Some("camera"));
        assert_eq!(left(), [("more".into(), 2)]);
        end("more", &names[1..2], true);
        assert_eq!(left(), [("more".into(), 1)]);
        begin("other", &names[4..], None);
        end("other", &[], false);
        assert_eq!(left(), [("more".into(), 1)], "stopped by the user");

        // The last file came in another way.
        begin("again", &names, None);
        end("again", &names, true);
        assert_eq!(left(), []);
        assert!(!path(lists, &device).exists());
    }

    #[test]
    fn the_list_has_an_end() {
        let root = tempfile::tempdir().unwrap();
        let old = SystemTime::now() - GOES_ON;
        begin(
            root.path(),
            &device(),
            begun("old", old, &[file("1", 1)]),
            None,
        )
        .unwrap();
        for number in 0..MOST + 3 {
            let new = begun(&number.to_string(), SystemTime::now(), &[file("1", 1)]);
            begin(root.path(), &device(), new, None).unwrap();
        }
        let all = read(root.path(), &device());
        assert_eq!((all.len(), all[0].session.as_str()), (MOST, "3"));
    }
}
