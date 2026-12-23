//! Where received files are written. Each one is first written under a number
//! in a hidden folder beside its destination, so on the same disk, and gets its
//! name only when it is whole. A name that is taken is numbered: nothing that
//! was there before is ever replaced or added to.

use super::failure::Failure;
use super::{files, names};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// The start of the name of the hidden folders.
const HIDDEN: &str = ".tetrapod-";

/// What stays free on the disk, in bytes. A full disk breaks the session of the
/// user, not only the transfer.
pub const RESERVE: u64 = 1_000_000_000;

/// The place of one transfer.
pub struct Landing {
    folder: PathBuf,
    hidden: PathBuf,
    /// The list of the hidden folders in use, for [`sweep`].
    ledger: PathBuf,
    next: AtomicU64,
    placed: Mutex<Placed>,
}

#[derive(Default)]
struct Placed {
    /// The folders made for this transfer: what was sent, and where it is.
    folders: HashMap<Vec<String>, PathBuf>,
    /// The first number to try for a name, so that ten thousand files of the
    /// same name do not try ten thousand numbers each.
    numbers: HashMap<PathBuf, u32>,
    /// What appeared in the folder of the user.
    received: Vec<PathBuf>,
}

/// What is free in `folder`. `None` when it cannot be asked.
pub fn free(folder: &Path) -> Option<u64> {
    fs4::available_space(folder).ok()
}

/// Whether `needed` bytes fit in `folder` and leave the reserve.
pub fn has_room(needed: u64, free: Option<u64>) -> bool {
    // A folder that cannot be asked fails when it is written to.
    free.is_none_or(|free| {
        needed
            .checked_add(RESERVE)
            .is_some_and(|needed| needed <= free)
    })
}

impl Landing {
    /// Prepares `folder` to receive a transfer. `mark` tells its hidden folder
    /// from the others.
    pub fn open(folder: &Path, mark: &str, ledger: &Path) -> Result<Self, Failure> {
        if !folder.is_dir() {
            return Err(Failure::FolderMissing {
                path: folder.into(),
            });
        }
        let hidden = folder.join(format!("{HIDDEN}{mark}"));
        // Before the folder exists: one that is not listed would stay for ever.
        change(ledger, |list| list.push(hidden.clone()))
            .map_err(|error| Failure::storage(ledger, &error))?;
        fs::create_dir(&hidden).map_err(|error| cannot_write(folder, &error))?;
        Ok(Self {
            folder: folder.into(),
            hidden,
            ledger: ledger.into(),
            next: AtomicU64::new(0),
            placed: Mutex::default(),
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// A new path to write a file to.
    pub fn staged(&self) -> PathBuf {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        self.hidden.join(number.to_string())
    }

    /// Gives a whole file its name, or the first free one after it, in the
    /// folders it was sent with. `parts` comes from [`names::parts`].
    pub fn place(&self, staged: &Path, parts: &[String]) -> Result<PathBuf, Failure> {
        let mut placed = self.placed.lock().expect("no panic while it is held");
        self.place_in(&mut placed, staged, parts)
            .or_else(|error| match error.kind() {
                io::ErrorKind::InvalidInput | io::ErrorKind::InvalidFilename => {
                    self.place_in(&mut placed, staged, &names::for_any_disk(parts))
                }
                _ => Err(error),
            })
            .map_err(|error| cannot_write(&self.folder, &error))
    }

    fn place_in(
        &self,
        placed: &mut Placed,
        staged: &Path,
        parts: &[String],
    ) -> io::Result<PathBuf> {
        let (name, folders) = parts.split_last().expect("a path has a name");
        let folder = self.folder_for(placed, folders)?;
        let target = placed.first_free(folder.join(name), |path| {
            // Made empty, it is ours alone; the rename then replaces nothing
            // of anyone's. One call that does both does not exist everywhere.
            fs::File::options()
                .write(true)
                .create_new(true)
                .open(path)?;
            Ok(())
        })?;
        if let Err(error) = fs::rename(staged, &target) {
            let _ = fs::remove_file(&target);
            return Err(error);
        }
        if folders.is_empty() {
            placed.received.push(target.clone());
        }
        Ok(target)
    }

    /// The folder on the disk for the one that was sent. The first time, it is
    /// made, and never shared with one that was there.
    fn folder_for(&self, placed: &mut Placed, sent: &[String]) -> io::Result<PathBuf> {
        let Some((name, parents)) = sent.split_last() else {
            return Ok(self.folder.clone());
        };
        // The user can have renamed or removed it during the transfer.
        if let Some(folder) = placed.folders.get(sent).filter(|folder| folder.is_dir()) {
            return Ok(folder.clone());
        }
        let wanted = self.folder_for(placed, parents)?.join(name);
        if placed.folders.contains_key(sent) {
            placed.numbers.remove(&wanted);
        }
        let folder = placed.first_free(wanted, |path| fs::create_dir(path))?;
        placed.folders.insert(sent.to_vec(), folder.clone());
        if parents.is_empty() && !placed.received.contains(&folder) {
            placed.received.push(folder.clone());
        }
        Ok(folder)
    }

    /// Removes the hidden folder with what is unfinished in it, and gives what
    /// was received.
    pub fn close(&self) -> Vec<PathBuf> {
        match fs::remove_dir_all(&self.hidden) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                tracing::warn!("cannot remove the unfinished files: {error}");
            }
            _ => {
                if let Err(error) = change(&self.ledger, |list| {
                    list.retain(|hidden| *hidden != self.hidden);
                }) {
                    tracing::warn!("cannot update the list of unfinished files: {error}");
                }
            }
        }
        let mut placed = self.placed.lock().expect("no panic while it is held");
        let mut received = std::mem::take(&mut placed.received);
        received.retain(|path| path.exists());
        received
    }
}

impl Placed {
    /// Makes `path`, or the first numbered one that `make` does not find taken.
    fn first_free(
        &mut self,
        path: PathBuf,
        make: impl Fn(&Path) -> io::Result<()>,
    ) -> io::Result<PathBuf> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mut number = self.numbers.get(&path).copied().unwrap_or(0);
        loop {
            let candidate = path.with_file_name(names::numbered(&name, number));
            number += 1;
            match make(&candidate) {
                Ok(()) => {
                    self.numbers.insert(path, number);
                    return Ok(candidate);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }
}

/// Removes what a crash or a power cut left behind: only the folders that
/// Tetrapod wrote down as its own.
pub fn sweep(ledger: &Path) {
    let list: Vec<PathBuf> = match files::load(ledger) {
        Ok(list) => list.unwrap_or_default(),
        Err(error) => {
            tracing::warn!("cannot read the list of unfinished files: {error}");
            return;
        }
    };
    let ours = |path: &Path| {
        path.file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(HIDDEN))
            // Not through a link.
            && fs::symlink_metadata(path).is_ok_and(|details| details.is_dir())
    };
    // A disk that is not plugged in keeps its entry.
    let kept: Vec<PathBuf> = list
        .into_iter()
        .filter(|hidden| {
            if ours(hidden) {
                fs::remove_dir_all(hidden).is_err()
            } else {
                hidden.parent().is_some_and(|folder| !folder.is_dir())
            }
        })
        .collect();
    if let Err(error) = files::save(ledger, &kept) {
        tracing::warn!("cannot update the list of unfinished files: {error}");
    }
}

fn change(ledger: &Path, change: impl FnOnce(&mut Vec<PathBuf>)) -> io::Result<()> {
    // Two transfers can end at the same moment.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().expect("no panic while it is held");
    // A list that cannot be read is worth less than the files to come.
    let mut list = files::load(ledger).ok().flatten().unwrap_or_default();
    change(&mut list);
    files::save(ledger, &list)
}

/// What an error while writing in `folder` means.
pub fn cannot_write(folder: &Path, error: &io::Error) -> Failure {
    use io::ErrorKind::{QuotaExceeded, StorageFull};
    if matches!(error.kind(), StorageFull | QuotaExceeded) {
        return Failure::NoRoom {
            needed: 0,
            free: free(folder).unwrap_or(0),
        };
    }
    if !folder.is_dir() {
        return Failure::FolderMissing {
            path: folder.into(),
        };
    }
    Failure::CannotWrite {
        path: folder.into(),
        detail: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Desk {
        _root: tempfile::TempDir,
        folder: PathBuf,
        ledger: PathBuf,
    }

    fn desk() -> Desk {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Downloads");
        fs::create_dir(&folder).unwrap();
        Desk {
            folder,
            ledger: root.path().join("data/unfinished.json"),
            _root: root,
        }
    }

    impl Desk {
        fn land(&self, mark: &str) -> Landing {
            Landing::open(&self.folder, mark, &self.ledger).unwrap()
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = walk(&self.folder)
                .iter()
                .map(|path| {
                    let inside = path.strip_prefix(&self.folder).unwrap();
                    inside.to_string_lossy().replace('\\', "/")
                })
                .collect();
            names.sort();
            names
        }
    }

    fn walk(folder: &Path) -> Vec<PathBuf> {
        fs::read_dir(folder)
            .unwrap()
            .flat_map(|entry| {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path)
                } else {
                    vec![path]
                }
            })
            .collect()
    }

    fn receive(landing: &Landing, sent: &str, content: &str) -> PathBuf {
        let staged = landing.staged();
        fs::write(&staged, content).unwrap();
        landing.place(&staged, &names::parts(sent)).unwrap()
    }

    #[test]
    fn a_folder_renamed_meanwhile_does_not_lose_the_rest() {
        let desk = desk();
        let landing = desk.land("1");
        receive(&landing, "Camera/sub/1.jpg", "one");
        let renamed = desk.folder.join("Rome");
        fs::rename(desk.folder.join("Camera"), renamed).unwrap();
        receive(&landing, "Camera/sub/2.jpg", "two");
        receive(&landing, "Camera/3.jpg", "three");

        assert_eq!(landing.close(), [desk.folder.join("Camera")]);
        assert_eq!(
            desk.names(),
            ["Camera/3.jpg", "Camera/sub/2.jpg", "Rome/sub/1.jpg"]
        );
    }

    #[test]
    fn nothing_is_overwritten_nor_mixed() {
        let desk = desk();
        fs::write(desk.folder.join("a.txt"), "mine").unwrap();
        fs::create_dir(desk.folder.join("Camera")).unwrap();
        fs::write(desk.folder.join("Camera/1.jpg"), "mine").unwrap();

        let landing = desk.land("1");
        receive(&landing, "a.txt", "one");
        receive(&landing, "a.txt", "two");
        receive(&landing, "Camera/1.jpg", "new");
        receive(&landing, "Camera/sub/2.jpg", "new");
        receive(&landing, "Camera/sub", "a file named like the folder");
        let received = landing.close();

        assert_eq!(
            desk.names(),
            [
                "Camera (1)/1.jpg",
                "Camera (1)/sub (1)",
                "Camera (1)/sub/2.jpg",
                "Camera/1.jpg",
                "a (1).txt",
                "a (2).txt",
                "a.txt",
            ]
        );
        assert_eq!(
            fs::read_to_string(desk.folder.join("a.txt")).unwrap(),
            "mine"
        );
        assert_eq!(
            fs::read_to_string(desk.folder.join("a (2).txt")).unwrap(),
            "two"
        );
        assert_eq!(
            received,
            ["a (1).txt", "a (2).txt", "Camera (1)"].map(|name| desk.folder.join(name))
        );
    }

    #[test]
    fn a_hostile_path_stays_in_the_folder() {
        let desk = desk();
        let landing = desk.land("1");
        for sent in [
            "../../.bashrc",
            "/etc/passwd",
            r"C:\Windows\x",
            "$(touch x).png",
            "a/../../../b",
            "",
            &"n".repeat(300),
        ] {
            let path = receive(&landing, sent, "x");
            assert!(path.starts_with(&desk.folder), "{sent}");
        }
        landing.close();
        assert_eq!(desk.names().len(), 7);
        let outside = walk(desk.folder.parent().unwrap()).len() - desk.names().len();
        assert_eq!(outside, 1, "the ledger alone");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_the_way_is_not_followed() {
        let desk = desk();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("target");
        std::os::unix::fs::symlink(&target, desk.folder.join("a.txt")).unwrap();
        std::os::unix::fs::symlink(outside.path(), desk.folder.join("Camera")).unwrap();

        let landing = desk.land("1");
        receive(&landing, "a.txt", "x");
        receive(&landing, "Camera/x.jpg", "x");
        landing.close();

        assert!(walk(outside.path()).is_empty());
        assert!(desk.folder.join("a (1).txt").is_file());
        assert!(desk.folder.join("Camera (1)/x.jpg").is_file());
    }

    #[test]
    fn only_our_own_leftovers_are_removed() {
        let desk = desk();
        let landing = desk.land("crashed");
        fs::write(landing.staged(), "half").unwrap();
        drop(landing);
        let stranger = desk.folder.join(".tetrapod-stranger");
        fs::create_dir(&stranger).unwrap();
        fs::write(stranger.join("x"), "x").unwrap();
        let mine = desk.folder.join("mine");
        fs::create_dir(&mine).unwrap();
        change(&desk.ledger, |list| list.push(mine.clone())).unwrap();
        let unplugged = desk.folder.join("disk/.tetrapod-x");
        change(&desk.ledger, |list| list.push(unplugged.clone())).unwrap();

        sweep(&desk.ledger);
        assert!(!desk.folder.join(".tetrapod-crashed").exists());
        assert!(stranger.exists(), "not in the list");
        assert!(mine.exists(), "in the list, but not one of ours");
        let left: Vec<PathBuf> = files::load(&desk.ledger).unwrap().unwrap();
        assert_eq!(left, [unplugged]);
    }

    #[test]
    fn a_missing_folder_is_said_and_not_made() {
        let desk = desk();
        let gone = desk.folder.join("disk");
        assert_eq!(
            Landing::open(&gone, "1", &desk.ledger).err(),
            Some(Failure::FolderMissing { path: gone.clone() })
        );
        assert!(!gone.exists());
    }

    #[test]
    fn a_damaged_list_does_not_stop_a_transfer() {
        let desk = desk();
        fs::create_dir(desk.ledger.parent().unwrap()).unwrap();
        fs::write(&desk.ledger, "[\"").unwrap();
        sweep(&desk.ledger);
        let landing = desk.land("1");
        receive(&landing, "a.txt", "x");
        assert_eq!(landing.close(), [desk.folder.join("a.txt")]);
    }

    #[test]
    fn the_reserve_is_kept() {
        assert!(has_room(5, Some(RESERVE + 5)));
        assert!(!has_room(6, Some(RESERVE + 5)));
        assert!(!has_room(u64::MAX, Some(u64::MAX)));
        assert!(has_room(1, None));
    }
}
