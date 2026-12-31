//! The parcels that are not over, on the disk, so that they survive the end of
//! the program. Paths only: the files are read when they leave. A text is never
//! written, since people send passwords.
//!
//! Each parcel has two files. The first one says what it is and is written a few
//! times. The second one has a line for each file that is settled, added at once
//! and never written again: a parcel can hold ten thousand of them.
//!
//! The number of a parcel is never given to another one while a file has it:
//! what is left of the first would be read as marks of the second.

use super::address::Address;
use super::failure::Failure;
use super::files;
use super::fingerprint::Fingerprint;
use super::parcel::{Chosen, Listed};
use super::state::{Count, Peer};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The transfer that a device made for a parcel, which it can still wait for
/// after a cut.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    pub address: Address,
    pub session: String,
    /// The addresses of this computer at that time. The device closes it for the
    /// one that began it, and says yes to the others without doing anything.
    #[serde(default)]
    pub from: Vec<Ipv4Addr>,
}

/// What is known of a parcel on its way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Waybill {
    pub to: Peer,
    pub since: SystemTime,
    pub chosen: Vec<Chosen>,
    /// Every file, once they were listed. Only ever added to: the marks are
    /// places in this list.
    #[serde(default)]
    pub files: Vec<Listed>,
    #[serde(default)]
    pub open: Option<Open>,
    /// The names of those that changed after they were chosen, for the result.
    #[serde(default)]
    pub renewed: Vec<String>,
    /// The keys and passwords that may leave.
    #[serde(default)]
    pub leave: Leave,
}

/// What the user said about the keys and passwords of a parcel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Leave {
    /// These ones may go, by the names they are sent under.
    Named(BTreeSet<String>),
    /// All of them, and those that are not there yet.
    All,
}

impl Default for Leave {
    fn default() -> Self {
        Self::Named(BTreeSet::new())
    }
}

impl Leave {
    /// Those that the user has to be asked about.
    pub fn missing(&self, secrets: Vec<String>) -> Vec<String> {
        match self {
            Self::All => Vec::new(),
            Self::Named(names) => {
                let asked = secrets.into_iter().filter(|name| !names.contains(name));
                asked.collect()
            }
        }
    }

    pub fn give(&mut self, secrets: Vec<String>) {
        if let Self::Named(names) = self {
            names.extend(secrets);
        }
    }
}

/// A transfer that is over here, and that its device may still wait for: it
/// takes nothing else meanwhile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unclosed {
    pub to: Fingerprint,
    pub open: Open,
}

/// The parcels of the last run that this one takes up. The others stay as they
/// are, for the program that will show them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TakeUp {
    All,
    Only(Vec<u64>),
}

impl TakeUp {
    fn takes(&self, id: u64) -> bool {
        match self {
            Self::All => true,
            Self::Only(ids) => ids.contains(&id),
        }
    }
}

/// The files that do not have to leave again, by their place in the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settled {
    /// The device has them: it said so for each.
    pub done: BTreeSet<usize>,
    /// The device did not want them.
    pub declined: BTreeSet<usize>,
    /// All of it left, and the answer was lost in a cut. They leave again. When
    /// the device then does not want one, it has it.
    pub unsure: BTreeSet<usize>,
}

impl Settled {
    pub fn has(&self, place: usize) -> bool {
        self.done.contains(&place) || self.declined.contains(&place)
    }

    /// The bytes that arrived, and those of all the files that the device takes.
    pub fn weigh(&self, files: &[Listed]) -> Count {
        let mut weight = Count::default();
        for (place, file) in files.iter().enumerate() {
            if self.done.contains(&place) {
                weight.done += file.bytes;
            }
            if !self.declined.contains(&place) {
                weight.total += file.bytes;
            }
        }
        weight
    }
}

pub struct Shelf {
    folder: PathBuf,
}

/// A parcel that was found at the start.
#[derive(Debug, PartialEq)]
pub struct Found {
    pub id: u64,
    pub waybill: Waybill,
    pub settled: Settled,
}

/// What the last run left.
#[derive(Debug, Default, PartialEq)]
pub struct Left {
    /// The oldest first.
    pub found: Vec<Found>,
    pub failures: Vec<Failure>,
    /// The highest number that a file has.
    pub last_id: u64,
}

const DONE: char = '+';
const DECLINED: char = '-';
const UNSURE: char = '?';

impl Shelf {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    fn waybill(&self, id: u64) -> PathBuf {
        self.folder.join(format!("{id}.json"))
    }

    fn marks(&self, id: u64) -> PathBuf {
        self.folder.join(format!("{id}.marks"))
    }

    fn unclosed(&self) -> PathBuf {
        self.folder.join("unclosed.json")
    }

    /// The parcels left by the last run. One that cannot be read is set aside
    /// and told.
    pub fn read(&self, which: &TakeUp) -> Left {
        let mut left = Left::default();
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return left,
            Err(error) => {
                left.failures.push(Failure::storage(&self.folder, &error));
                return left;
            }
        };
        let mut ids = BTreeSet::new();
        let mut marks = Vec::new();
        for path in entries.filter_map(|entry| Some(entry.ok()?.path())) {
            let Some(id) = number(&path) else {
                continue;
            };
            left.last_id = left.last_id.max(id);
            if !which.takes(id) {
                continue;
            }
            match path.extension().and_then(|end| end.to_str()) {
                Some("json") => {
                    ids.insert(id);
                }
                Some("marks") => marks.push(id),
                // A crash in the middle of a write.
                Some("tmp") => remove(&path),
                _ => {}
            }
        }
        // A crash in the middle of `clear`.
        for id in marks.into_iter().filter(|id| !ids.contains(id)) {
            remove(&self.marks(id));
        }
        for id in ids {
            let path = self.waybill(id);
            match files::load::<Waybill>(&path) {
                Ok(Some(waybill)) => {
                    let settled = self.read_marks(id, waybill.files.len());
                    left.found.push(Found {
                        id,
                        waybill,
                        settled,
                    });
                }
                Ok(None) => {}
                Err(error) => left
                    .failures
                    .push(match files::set_aside(&path, "damaged") {
                        Ok(aside) => {
                            // Places in a list that nobody can read.
                            remove(&self.marks(id));
                            Failure::ParcelDamaged { path: aside }
                        }
                        Err(_) => Failure::storage(&path, &error),
                    }),
            }
        }
        left
    }

    /// The parcels that can be read, for somebody who only looks: another
    /// Tetrapod can be at work on them, or the next one will.
    pub fn look(&self) -> Vec<Found> {
        let entries = fs::read_dir(&self.folder).into_iter().flatten();
        let paths = entries.filter_map(|entry| Some(entry.ok()?.path()));
        let waybills = paths.filter(|path| path.extension().is_some_and(|end| end == "json"));
        let mut found: Vec<Found> = waybills
            .filter_map(|path| {
                let id = number(&path)?;
                let waybill = files::load::<Waybill>(&path).ok()??;
                let settled = self.read_marks(id, waybill.files.len());
                Some(Found {
                    id,
                    waybill,
                    settled,
                })
            })
            .collect();
        found.sort_by_key(|one| one.id);
        found
    }

    /// Without the marks, a file leaves twice at worst. The last line can be
    /// cut in the middle.
    fn read_marks(&self, id: u64, count: usize) -> Settled {
        let text = fs::read_to_string(self.marks(id)).unwrap_or_default();
        let mut settled = Settled::default();
        for line in text.split_inclusive('\n') {
            let Some(line) = line.strip_suffix('\n') else {
                continue;
            };
            let mark = line.chars().next();
            let place = line.get(1..).and_then(|place| place.parse::<usize>().ok());
            match (mark, place.filter(|place| *place < count)) {
                (Some(DONE), Some(place)) => settled.done.insert(place),
                (Some(DECLINED), Some(place)) => settled.declined.insert(place),
                (Some(UNSURE), Some(place)) => settled.unsure.insert(place),
                _ => false,
            };
        }
        settled
    }

    pub fn has(&self, id: u64) -> bool {
        self.waybill(id).exists()
    }

    /// Writes a parcel that is new here.
    pub fn begin(&self, id: u64, waybill: &Waybill) -> Result<(), Failure> {
        remove(&self.marks(id));
        self.write(id, waybill)
    }

    /// Writes what is known of a parcel.
    pub fn write(&self, id: u64, waybill: &Waybill) -> Result<(), Failure> {
        let path = self.waybill(id);
        files::save(&path, waybill).map_err(|error| Failure::storage(&path, &error))
    }

    pub fn mark(&self, id: u64, settled: &Settled) -> Result<(), Failure> {
        let lines = |mark: char, places: &BTreeSet<usize>| -> String {
            let lines = places.iter().map(|place| format!("{mark}{place}\n"));
            lines.collect()
        };
        let text = lines(DONE, &settled.done)
            + &lines(DECLINED, &settled.declined)
            + &lines(UNSURE, &settled.unsure);
        if text.is_empty() {
            return Ok(());
        }
        let path = self.marks(id);
        append(&path, &text).map_err(|error| Failure::storage(&path, &error))
    }

    /// The parcel is over. Its marks go last: without them, a crash in between
    /// would send everything again.
    pub fn clear(&self, id: u64) {
        remove(&self.waybill(id));
        remove(&self.marks(id));
    }

    /// The transfers that devices may still wait for.
    pub fn read_unclosed(&self) -> Vec<Unclosed> {
        let read = files::load(&self.unclosed());
        read.unwrap_or_else(|error| {
            tracing::warn!("cannot read what was not closed: {error}");
            None
        })
        .unwrap_or_default()
    }

    pub fn write_unclosed(&self, all: &[Unclosed]) -> Result<(), Failure> {
        let path = self.unclosed();
        if all.is_empty() {
            remove(&path);
            return Ok(());
        }
        files::save(&path, &all).map_err(|error| Failure::storage(&path, &error))
    }
}

/// The number at the start of a name: "12.json", "12.marks", "12.1.damaged".
fn number(path: &Path) -> Option<u64> {
    let name = path.file_name()?.to_str()?;
    name.split('.').next()?.parse().ok()
}

fn remove(path: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!("cannot remove a file of the outbox: {error}");
    }
}

fn append(path: &Path, text: &str) -> io::Result<()> {
    let mut options = fs::File::options();
    let mut file = files::open_private(options.append(true).create(true), path)?;
    file.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::invented::{PHONE, now, peer};

    fn waybill(files: usize) -> Waybill {
        Waybill {
            to: peer(PHONE),
            since: now(),
            chosen: vec![Chosen {
                item: None,
                path: "/home/ada/Camera".into(),
                without: Vec::new(),
            }],
            files: (0..files)
                .map(|number| Listed {
                    path: format!("/home/ada/Camera/{number}.jpg").into(),
                    sent_as: format!("Camera/{number}.jpg"),
                    bytes: 3,
                    modified: Some(now()),
                })
                .collect(),
            open: Some(Open {
                address: Address {
                    host: "192.168.1.21".to_string(),
                    port: 53317,
                },
                session: "abc".to_string(),
                from: vec![Ipv4Addr::new(192, 168, 1, 12)],
            }),
            renewed: vec!["Camera/0.jpg".to_string()],
            leave: Leave::Named([".env".to_string()].into()),
        }
    }

    fn names(folder: &Path) -> Vec<String> {
        let entries = fs::read_dir(folder).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<String> = names.collect();
        names.sort();
        names
    }

    fn settled(done: &[usize], declined: &[usize]) -> Settled {
        Settled {
            done: done.iter().copied().collect(),
            declined: declined.iter().copied().collect(),
            unsure: BTreeSet::new(),
        }
    }

    #[test]
    fn a_parcel_is_found_again_with_what_was_settled() {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(folder.path().join("outbox"));
        assert_eq!(shelf.read(&TakeUp::All), Left::default(), "a first start");
        shelf.write(12, &waybill(4)).unwrap();
        shelf.write(3, &waybill(0)).unwrap();
        shelf.mark(12, &settled(&[2], &[])).unwrap();
        shelf.mark(12, &settled(&[0], &[3])).unwrap();
        let lost = || Settled {
            unsure: [1].into(),
            ..settled(&[0, 2], &[3])
        };
        shelf.mark(12, &lost()).unwrap();
        #[cfg(unix)]
        for name in ["12.json", "12.marks"] {
            use std::os::unix::fs::PermissionsExt;
            let path = folder.path().join("outbox").join(name);
            let mode = fs::metadata(path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{name}");
        }

        let Left {
            found,
            failures,
            last_id,
        } = shelf.read(&TakeUp::All);
        assert_eq!((failures, last_id), (vec![], 12));
        assert_eq!((found[0].id, found[1].id), (3, 12));
        assert_eq!(found[1].waybill, waybill(4));
        assert_eq!(found[1].settled, lost());

        shelf.clear(12);
        shelf.clear(3);
        assert_eq!(names(&folder.path().join("outbox")), [""; 0]);
    }

    #[test]
    fn a_crash_in_the_middle_of_a_line_marks_nothing_wrong() {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(folder.path().to_path_buf());
        shelf.write(1, &waybill(200)).unwrap();
        // The last line was going to be +123.
        fs::write(folder.path().join("1.marks"), "+7\n?\n+900\n\n+é\n-5\n+12").unwrap();
        assert_eq!(
            shelf.read(&TakeUp::All).found[0].settled,
            settled(&[7], &[5])
        );
    }

    #[test]
    fn a_damaged_parcel_is_set_aside_and_the_others_stay() {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(folder.path().to_path_buf());
        shelf.write(1, &waybill(1)).unwrap();
        fs::write(folder.path().join("2.json"), "{").unwrap();
        fs::write(folder.path().join("2.marks"), "+0\n+1\n").unwrap();
        // What a crash leaves: in `clear`, then in a write.
        fs::write(folder.path().join("7.marks"), "+0\n").unwrap();
        fs::write(folder.path().join("1.tmp"), "{").unwrap();
        fs::write(folder.path().join("notes.txt"), "").unwrap();
        let left = shelf.read(&TakeUp::All);
        assert_eq!(left.found.len(), 1);
        let aside = folder.path().join("2.damaged");
        assert_eq!(left.failures, [Failure::ParcelDamaged { path: aside }]);
        assert_eq!(left.last_id, 7, "no other parcel gets one of these");
        assert_eq!(names(folder.path()), ["1.json", "2.damaged", "notes.txt"]);
        let again = shelf.read(&TakeUp::All);
        assert_eq!((again.failures, again.last_id), (vec![], 2), "told once");
    }

    /// The marks of one parcel would say that the files of another arrived.
    #[test]
    fn a_new_parcel_never_takes_the_marks_of_an_old_one() {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(folder.path().to_path_buf());
        shelf.mark(1, &settled(&[0, 1], &[])).unwrap();
        shelf.begin(1, &waybill(2)).unwrap();
        assert_eq!(shelf.read(&TakeUp::All).found[0].settled, settled(&[], &[]));
    }

    #[test]
    fn the_parcels_of_another_program_are_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(folder.path().to_path_buf());
        shelf.write(3, &waybill(2)).unwrap();
        shelf.write(5, &waybill(1)).unwrap();
        for (name, text) in [("6.json", "{"), ("6.marks", "+0\n"), ("7.tmp", "{")] {
            fs::write(folder.path().join(name), text).unwrap();
        }
        let before = names(folder.path());
        let none = shelf.read(&TakeUp::Only(vec![]));
        assert_eq!((none.found.len(), none.failures.len()), (0, 0));
        assert_eq!(none.last_id, 7);
        let own = shelf.read(&TakeUp::Only(vec![5]));
        assert_eq!(own.found.iter().map(|one| one.id).collect::<Vec<_>>(), [5]);
        let seen: Vec<u64> = shelf.look().iter().map(|one| one.id).collect();
        assert_eq!(seen, [3, 5]);
        assert_eq!(names(folder.path()), before);
    }

    #[test]
    fn what_a_device_still_waits_for_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(folder.path().to_path_buf());
        assert_eq!(shelf.read_unclosed(), []);
        let all = [Unclosed {
            to: peer(PHONE).fingerprint,
            open: waybill(0).open.unwrap(),
        }];
        shelf.write_unclosed(&all).unwrap();
        assert_eq!(shelf.read_unclosed(), all);
        assert_eq!(shelf.read(&TakeUp::All), Left::default(), "not a parcel");
        shelf.write_unclosed(&[]).unwrap();
        assert_eq!(names(folder.path()), [""; 0]);
    }
}
