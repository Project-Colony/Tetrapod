//! The parcels that are not over, on the disk, so that they survive the end of
//! the program. Paths only: the files are read when they leave. A text is never
//! written, since people send passwords.
//!
//! Each parcel has two files. The first one says what it is and is written a few
//! times. The second one has a line for each file that is settled, added at once
//! and never written again: a parcel can hold ten thousand of them.

use super::address::Address;
use super::failure::Failure;
use super::files;
use super::parcel::{Chosen, Listed};
use super::state::Peer;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The transfer that a device made for a parcel, which it can still wait for
/// after a cut.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Open {
    pub address: Address,
    pub session: String,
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
}

/// The files that do not have to leave again, by their place in the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settled {
    /// The device has them: it said so for each.
    pub done: BTreeSet<usize>,
    /// The device did not want them.
    pub declined: BTreeSet<usize>,
}

impl Settled {
    pub fn has(&self, place: usize) -> bool {
        self.done.contains(&place) || self.declined.contains(&place)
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

const DONE: char = '+';
const DECLINED: char = '-';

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

    /// The parcels left by the last run, the oldest first. One that cannot be
    /// read is set aside and told.
    pub fn read(&self) -> (Vec<Found>, Vec<Failure>) {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return (vec![], vec![]),
            Err(error) => return (vec![], vec![Failure::storage(&self.folder, &error)]),
        };
        let mut ids: Vec<u64> = entries
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                // A crash in the middle of a write.
                if path.extension()? == "tmp" {
                    let _ = fs::remove_file(&path);
                }
                let is_waybill = path.extension()? == "json";
                path.file_stem()?
                    .to_str()?
                    .parse()
                    .ok()
                    .filter(|_| is_waybill)
            })
            .collect();
        ids.sort_unstable();
        let mut found = Vec::new();
        let mut failures = Vec::new();
        for id in ids {
            let path = self.waybill(id);
            match files::load::<Waybill>(&path) {
                Ok(Some(waybill)) => {
                    let settled = self.read_marks(id, waybill.files.len());
                    found.push(Found {
                        id,
                        waybill,
                        settled,
                    });
                }
                Ok(None) => {}
                Err(error) => failures.push(match files::set_aside(&path, "damaged") {
                    Ok(aside) => Failure::ParcelDamaged { path: aside },
                    Err(_) => Failure::storage(&path, &error),
                }),
            }
        }
        (found, failures)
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
                _ => false,
            };
        }
        settled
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
        let text = lines(DONE, &settled.done) + &lines(DECLINED, &settled.declined);
        if text.is_empty() {
            return Ok(());
        }
        let path = self.marks(id);
        append(&path, &text).map_err(|error| Failure::storage(&path, &error))
    }

    /// The parcel is over.
    pub fn clear(&self, id: u64) {
        for path in [self.waybill(id), self.marks(id)] {
            if let Err(error) = fs::remove_file(&path)
                && error.kind() != io::ErrorKind::NotFound
            {
                tracing::warn!("cannot remove a parcel that is over: {error}");
            }
        }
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
            }),
        }
    }

    fn settled(done: &[usize], declined: &[usize]) -> Settled {
        Settled {
            done: done.iter().copied().collect(),
            declined: declined.iter().copied().collect(),
        }
    }

    #[test]
    fn a_parcel_is_found_again_with_what_was_settled() {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(folder.path().join("outbox"));
        assert_eq!(shelf.read(), (vec![], vec![]), "a first start");
        shelf.write(12, &waybill(4)).unwrap();
        shelf.write(3, &waybill(0)).unwrap();
        shelf.mark(12, &settled(&[2], &[])).unwrap();
        shelf.mark(12, &settled(&[0], &[3])).unwrap();
        #[cfg(unix)]
        for name in ["12.json", "12.marks"] {
            use std::os::unix::fs::PermissionsExt;
            let path = folder.path().join("outbox").join(name);
            let mode = fs::metadata(path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{name}");
        }

        let (found, failures) = shelf.read();
        assert_eq!(failures, []);
        assert_eq!((found[0].id, found[1].id), (3, 12));
        assert_eq!(found[1].waybill, waybill(4));
        assert_eq!(found[1].settled, settled(&[0, 2], &[3]));

        shelf.clear(12);
        shelf.clear(3);
        assert_eq!(
            fs::read_dir(folder.path().join("outbox")).unwrap().count(),
            0
        );
    }

    #[test]
    fn a_crash_in_the_middle_of_a_line_marks_nothing_wrong() {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(folder.path().to_path_buf());
        shelf.write(1, &waybill(200)).unwrap();
        // The last line was going to be +123.
        fs::write(folder.path().join("1.marks"), "+7\n?\n+900\n\n+é\n-5\n+12").unwrap();
        assert_eq!(shelf.read().0[0].settled, settled(&[7], &[5]));
    }

    #[test]
    fn a_damaged_parcel_is_set_aside_and_the_others_stay() {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::new(folder.path().to_path_buf());
        shelf.write(1, &waybill(1)).unwrap();
        fs::write(folder.path().join("2.json"), "{").unwrap();
        fs::write(folder.path().join("notes.txt"), "").unwrap();
        fs::write(folder.path().join("1.tmp"), "{").unwrap();
        let (found, failures) = shelf.read();
        assert_eq!(found.len(), 1);
        let aside = folder.path().join("2.damaged");
        assert_eq!(
            failures,
            [Failure::ParcelDamaged {
                path: aside.clone()
            }]
        );
        assert!(aside.exists());
        assert!(!folder.path().join("1.tmp").exists());
        assert_eq!(shelf.read().1, [], "told once");
    }
}
