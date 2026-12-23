//! What was received from each device, to know a file that is offered again. One
//! file for each device, a line of JSON for each file that arrived.

use super::files::{any_date, any_path};
use super::fingerprint::Fingerprint;
use super::{files, offer::Expected};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// The files kept for one device, the last ones.
const MOST: usize = 100_000;

/// The length at which a list is made shorter. Reading it takes time, so not
/// much more than the line above, and writing it again too, so not the same.
const LONGEST: usize = 110_000;

/// The dates that some disks keep are rounded to two seconds.
const ROUNDED: Duration = Duration::from_secs(2);

/// A file that arrived.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// The clean path, as it was sent.
    pub sent: String,
    pub bytes: u64,
    /// The date that the sender gave.
    #[serde(with = "any_date")]
    pub dated: Option<SystemTime>,
    pub sha256: String,
    /// Where it is, and the date it had there.
    #[serde(with = "any_path")]
    pub at: PathBuf,
    #[serde(with = "any_date")]
    pub written: Option<SystemTime>,
}

impl Entry {
    /// The file is where it was put, and nobody has written to it.
    fn is_there(&self) -> bool {
        let Ok(details) = fs::symlink_metadata(&self.at) else {
            return false;
        };
        let same_date = match (self.written, details.modified().ok()) {
            (Some(before), Some(now)) => {
                let apart = now.duration_since(before);
                apart.unwrap_or_else(|error| error.duration()) <= ROUNDED
            }
            _ => false,
        };
        details.is_file() && details.len() == self.bytes && same_date
    }
}

pub fn path(folder: &Path, device: &Fingerprint) -> PathBuf {
    folder.join(format!("{}.jsonl", device.as_str()))
}

/// What a device has sent until now.
#[derive(Default)]
pub struct Ledger {
    /// By the path that was sent and the size.
    named: HashMap<(String, u64), Vec<Entry>>,
}

impl Ledger {
    /// Reads a list. One that cannot be read only makes files look new.
    pub fn read(path: &Path) -> Self {
        let entries = match read(path) {
            Ok(entries) => entries,
            Err(error) => {
                tracing::warn!("cannot read what was received before: {error}");
                Vec::new()
            }
        };
        let mut ledger = Self::default();
        for entry in entries {
            let name = (entry.sent.clone(), entry.bytes);
            ledger.named.entry(name).or_default().push(entry);
        }
        ledger
    }

    /// Whether this file was received from the device and is still here as it
    /// came. Its name and its size are not enough: without a date and without a
    /// checksum, it is a new one. Nor is its content: the same licence belongs in
    /// each folder that has it.
    pub fn has(&self, file: &Expected) -> bool {
        self.any(file, |entry| match &file.sha256 {
            // Of two proofs that disagree, the stronger one counts.
            Some(sum) => entry.sha256.eq_ignore_ascii_case(sum),
            None => file.modified.is_some() && entry.dated == file.modified,
        })
    }

    /// Whether something that says the same of itself is here. No proof that it
    /// is the same file, but enough for a doubt.
    pub fn may_have(&self, file: &Expected) -> bool {
        self.any(file, |entry| entry.dated == file.modified)
    }

    fn any(&self, file: &Expected, is_it: impl Fn(&Entry) -> bool) -> bool {
        let same = self.named.get(&(file.name(), file.bytes));
        let mut same = same.into_iter().flatten().rev();
        same.any(|entry| is_it(entry) && entry.is_there())
    }
}

fn read(path: &Path) -> io::Result<Vec<Entry>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut entries = Vec::new();
    for line in BufReader::new(file).split(b'\n') {
        // The last line can have been cut by a crash.
        if let Ok(entry) = serde_json::from_slice(&line?) {
            entries.push(entry);
        }
    }
    Ok(entries)
}

/// The list of one device, open for a transfer. Written at once, so that a crash
/// forgets nothing that arrived.
pub struct Pen(Mutex<File>);

impl Pen {
    pub fn open(path: &Path) -> io::Result<Self> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        shorten(path, MOST, LONGEST)?;
        let mut file = files::open_private(File::options().create(true).append(true), path)?;
        // After a line that was cut.
        file.write_all(b"\n")?;
        Ok(Self(Mutex::new(file)))
    }

    pub fn note(&self, entry: &Entry) {
        let written = serde_json::to_vec(entry)
            .map_err(io::Error::from)
            .and_then(|mut line| {
                line.push(b'\n');
                let mut file = self.0.lock().expect("no panic while it is held");
                file.write_all(&line)
            });
        // The file itself has arrived. It is offered again the next time.
        if let Err(error) = written {
            tracing::warn!("cannot note a file that arrived: {error}");
        }
    }
}

/// Keeps the last `most` files of a list that has grown to the `longest`, each
/// once.
fn shorten(path: &Path, most: usize, longest: usize) -> io::Result<()> {
    let entries = read(path)?;
    if entries.len() < longest {
        return Ok(());
    }
    let mut seen = HashSet::new();
    let mut kept: Vec<&Entry> = entries.iter().rev().collect();
    kept.retain(|entry| seen.insert(&entry.at));
    kept.truncate(most);
    let temporary = path.with_extension("tmp");
    let mut options = File::options();
    let options = options.write(true).create(true).truncate(true);
    let file = files::open_private(options, &temporary)?;
    let mut file = io::BufWriter::new(file);
    for entry in kept.iter().rev() {
        serde_json::to_writer(&mut file, entry)?;
        file.write_all(b"\n")?;
    }
    file.into_inner()?.sync_all()?;
    fs::rename(temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn date(seconds: u64) -> Option<SystemTime> {
        Some(UNIX_EPOCH + Duration::from_secs(seconds))
    }

    struct Shelf {
        root: tempfile::TempDir,
        list: PathBuf,
    }

    impl Shelf {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let list = root.path().join("received/a.jsonl");
            Self { root, list }
        }

        /// A file that arrived, with the date `seconds`.
        fn receive(&self, sent: &str, content: &str, seconds: Option<u64>) -> PathBuf {
            let at = self.root.path().join(sent.replace('/', "-"));
            fs::write(&at, content).unwrap();
            if let Some(date) = seconds.and_then(date) {
                let file = File::options().write(true).open(&at).unwrap();
                file.set_modified(date).unwrap();
            }
            let entry = Entry {
                sent: sent.to_string(),
                bytes: content.len() as u64,
                dated: seconds.and_then(date),
                sha256: localsend::crypto::hash::sha256_hex(content.as_bytes()),
                written: fs::metadata(&at).unwrap().modified().ok(),
                at: at.clone(),
            };
            Pen::open(&self.list).unwrap().note(&entry);
            at
        }

        fn has(&self, file: &Expected) -> bool {
            Ledger::read(&self.list).has(file)
        }
    }

    fn offered(sent: &str, bytes: u64, seconds: Option<u64>) -> Expected {
        Expected {
            parts: sent.split('/').map(String::from).collect(),
            bytes,
            modified: seconds.and_then(date),
            sha256: None,
            is_renamed: false,
        }
    }

    #[test]
    fn a_file_is_known_by_its_date_or_by_its_checksum() {
        let shelf = Shelf::new();
        shelf.receive("Camera/1.jpg", "one", Some(5_000));
        shelf.receive("Camera/2.jpg", "two", None);

        assert!(shelf.has(&offered("Camera/1.jpg", 3, Some(5_000))));
        for (other, why) in [
            (offered("Camera/1.jpg", 3, Some(5_001)), "another date"),
            (offered("Camera/1.jpg", 4, Some(5_000)), "another size"),
            (offered("Album/1.jpg", 3, Some(5_000)), "another name"),
            (offered("Camera/1.jpg", 3, None), "no date"),
            (offered("Camera/2.jpg", 3, None), "neither had one"),
        ] {
            assert!(!shelf.has(&other), "{why}");
        }

        let sum = |text: &str| Some(localsend::crypto::hash::sha256_hex(text.as_bytes()));
        let again = |name| Expected {
            sha256: sum("two").map(|sum| sum.to_uppercase()),
            ..offered(name, 3, None)
        };
        assert!(shelf.has(&again("Camera/2.jpg")));
        assert!(
            !shelf.has(&again("Album/2.jpg")),
            "that folder needs its own"
        );
        let replaced = Expected {
            sha256: sum("eno"),
            ..offered("Camera/1.jpg", 3, Some(5_000))
        };
        assert!(!shelf.has(&replaced), "the same date, and another content");
    }

    #[test]
    fn a_file_that_was_changed_or_removed_here_is_a_new_one() {
        let shelf = Shelf::new();
        let at = shelf.receive("a.txt", "one", Some(5_000));
        let again = offered("a.txt", 3, Some(5_000));
        assert!(shelf.has(&again));
        fs::write(&at, "two").unwrap();
        assert!(!shelf.has(&again), "written to, with the same size");
        fs::remove_file(&at).unwrap();
        assert!(!shelf.has(&again));

        // Two copies, of which one is left.
        let first = shelf.receive("b.txt", "one", Some(5_000));
        let second = shelf.root.path().join("b (1).txt");
        fs::rename(&first, &second).unwrap();
        let entry = Entry {
            at: second,
            ..read(&shelf.list).unwrap().pop().unwrap()
        };
        Pen::open(&shelf.list).unwrap().note(&entry);
        shelf.receive("b.txt", "one", Some(5_000));
        fs::remove_file(&first).unwrap();
        assert!(shelf.has(&offered("b.txt", 3, Some(5_000))));
    }

    #[test]
    fn a_list_that_a_crash_cut_goes_on() {
        let shelf = Shelf::new();
        shelf.receive("a.txt", "one", Some(5_000));
        let mut file = File::options().append(true).open(&shelf.list).unwrap();
        file.write_all(b"{\"sent\": \"b.t").unwrap();
        shelf.receive("c.txt", "one", Some(5_000));
        assert!(shelf.has(&offered("a.txt", 3, Some(5_000))));
        assert!(shelf.has(&offered("c.txt", 3, Some(5_000))));
    }

    #[test]
    fn the_list_does_not_grow_for_ever() {
        let shelf = Shelf::new();
        for number in 0..12 {
            shelf.receive(&format!("{}.txt", number % 5), "x", Some(number));
        }
        shorten(&shelf.list, 7, 14).unwrap();
        assert_eq!(read(&shelf.list).unwrap().len(), 12, "not long enough yet");
        shorten(&shelf.list, 6, 12).unwrap();
        let kept = read(&shelf.list).unwrap();
        let dates: Vec<_> = kept.iter().map(|entry| entry.dated).collect();
        // The last of each, in their order.
        assert_eq!(dates, [7, 8, 9, 10, 11].map(date));
    }

    #[cfg(unix)]
    #[test]
    fn nobody_else_reads_the_list() {
        use std::os::unix::fs::PermissionsExt;
        let shelf = Shelf::new();
        shelf.receive("a.txt", "one", None);
        let details = fs::metadata(&shelf.list).unwrap();
        assert_eq!(details.permissions().mode() & 0o777, 0o600);
    }
}
