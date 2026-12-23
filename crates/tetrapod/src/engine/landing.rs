//! Where received files are written. Each one is first written under a number
//! in a hidden folder beside its destination, so on the same disk, and gets its
//! name only when it is whole. A name that is taken is numbered: nothing that
//! was there before is ever replaced.
//!
//! A received folder is a new one, unless the user asked to complete the one
//! that Tetrapod made for the same device. What it may add there is limited,
//! see [`Tree`].

use super::diary::Diary;
use super::failure::Failure;
use super::folder::{Folder, Mark};
use super::{files, names};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The start of the name of the hidden folders.
const HIDDEN: &str = ".tetrapod-";

/// What stays free on the disk, in bytes. A full disk breaks the session of the
/// user, not only the transfer.
pub const RESERVE: u64 = 1_000_000_000;

/// The place of one transfer, or of the part of it that goes to one folder.
pub struct Landing {
    folder: Folder,
    staging: Folder,
    hidden: String,
    /// The list of the hidden folders in use, for [`sweep`].
    list: PathBuf,
    next: AtomicU64,
    /// Hears of the folders that are made.
    diary: Option<Arc<Diary>>,
    placed: Mutex<Placed>,
}

#[derive(Default)]
struct Placed {
    /// The folders made for this transfer.
    new: Tree,
    /// Those of an earlier one that the user wants to complete.
    old: Tree,
    /// The first number to try for a name, so that ten thousand files of the
    /// same name do not try ten thousand numbers each.
    numbers: HashMap<PathBuf, u32>,
    /// What appeared in the folder of the user.
    received: Vec<PathBuf>,
    /// Every file that has its name.
    files: Vec<PathBuf>,
}

/// The folders on the disk for those that were sent: their path there, and the
/// name each has here.
#[derive(Default)]
struct Tree {
    names: HashMap<Vec<String>, String>,
    /// It holds more than what this transfer brought: a program, or a
    /// repository by now. Nothing hidden goes in, and nothing at all under a
    /// folder with a `.git`, whose content git runs.
    completes: bool,
}

/// A folder that was received before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Old {
    /// Its name as it was sent.
    pub sent: String,
    #[serde(with = "files::any_path")]
    pub at: PathBuf,
    pub mark: Mark,
}

/// What came of a landing.
#[derive(Debug, Default)]
pub struct Landed {
    /// Files and top folders, as they are on the disk.
    pub received: Vec<PathBuf>,
    /// The top folders that were made or completed.
    pub folders: Vec<Old>,
}

/// Whether `needed` bytes fit in a folder and leave the reserve.
pub fn has_room(needed: u64, free: Option<u64>) -> bool {
    // A folder that cannot be asked fails when it is written to.
    free.is_none_or(|free| {
        needed
            .checked_add(RESERVE)
            .is_some_and(|needed| needed <= free)
    })
}

/// Whether files can be added to the folder at `at`: it is still the one that
/// was received, and no repository.
pub fn can_complete(old: &Old) -> bool {
    Mark::at(&old.at).is_some_and(|mark| mark == old.mark)
        && fs::symlink_metadata(old.at.join(names::REPOSITORY)).is_err()
}

impl Landing {
    /// Prepares `folder` to receive a transfer. `mark` tells its hidden folder
    /// from the others. The folders of `completed` are in `folder`.
    pub fn open(
        folder: &Path,
        mark: &str,
        list: &Path,
        completed: &[Old],
        diary: Option<Arc<Diary>>,
    ) -> Result<Self, Failure> {
        let missing = || Failure::FolderMissing {
            path: folder.into(),
        };
        let folder = Folder::open(folder).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => missing(),
            _ => cannot_write(folder, &error),
        })?;
        let failed = |error: io::Error| cannot_write(folder.path(), &error);
        let mut number = 0;
        let hidden = loop {
            let hidden = names::numbered(&format!("{HIDDEN}{mark}"), number);
            let path = folder.path().join(&hidden);
            // Before the folder exists: one that is not listed would stay for
            // ever.
            change(list, |list| list.push(path.clone()))
                .map_err(|error| Failure::storage(list, &error))?;
            match folder.make_private(&hidden) {
                Ok(()) => break hidden,
                Err(error) => {
                    // Not made here, so not to be removed here.
                    let _ = change(list, |list| list.retain(|one| *one != path));
                    if error.kind() != io::ErrorKind::AlreadyExists {
                        return Err(failed(error));
                    }
                }
            }
            number += 1;
        };
        let staging = folder.enter(&hidden).map_err(failed)?;
        let mut placed = Placed::default();
        placed.old.completes = true;
        for old in completed.iter().filter(|old| can_complete(old)) {
            let name = old.at.file_name().and_then(|name| name.to_str());
            if let Some(name) = name {
                let sent = vec![old.sent.clone()];
                placed.old.names.insert(sent, name.to_string());
            }
        }
        Ok(Self {
            folder,
            staging,
            hidden,
            list: list.into(),
            next: AtomicU64::new(0),
            diary,
            placed: Mutex::new(placed),
        })
    }

    pub fn folder(&self) -> &Path {
        self.folder.path()
    }

    /// A new file to write to, and the number it has until it is whole.
    pub fn stage(&self) -> Result<(String, File), Failure> {
        let number = self.next.fetch_add(1, Ordering::Relaxed).to_string();
        let file = self.staging.create(&number);
        let file = file.map_err(|error| cannot_write(self.folder(), &error))?;
        Ok((number, file))
    }

    /// Removes a file that was not whole.
    pub fn discard(&self, staged: &str) {
        if let Err(error) = self.staging.remove(staged)
            && error.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!("cannot remove an unfinished file: {error}");
        }
    }

    /// Gives a whole file its name, or the first free one after it, in the
    /// folders it was sent with. `parts` comes from [`names::parts`].
    pub fn place(&self, staged: &str, parts: &[String]) -> Result<PathBuf, Failure> {
        let mut placed = self.placed.lock().expect("no panic while it is held");
        self.place_in(&mut placed, staged, parts)
            .or_else(|error| match error.kind() {
                io::ErrorKind::InvalidInput | io::ErrorKind::InvalidFilename => {
                    self.place_in(&mut placed, staged, &names::for_any_disk(parts))
                }
                _ => Err(error),
            })
            .map_err(|error| cannot_write(self.folder(), &error))
    }

    fn place_in(&self, placed: &mut Placed, staged: &str, parts: &[String]) -> io::Result<PathBuf> {
        let (name, folders) = parts.split_last().expect("a path has a name");
        let Placed {
            new,
            old,
            numbers,
            received,
            files,
        } = placed;
        let completed = folders.first().is_some_and(|top| {
            let is_hidden = parts.iter().any(|part| part.starts_with('.'));
            !is_hidden && old.names.contains_key(std::slice::from_ref(top))
        });
        let mut found = None;
        if completed {
            // What may not go there has a folder of its own.
            found = old.folder(&self.folder, numbers, folders).ok();
        }
        let folder = match found {
            Some(folder) => folder,
            None => {
                let top = folders.get(..1).unwrap_or_default();
                let before = new.names.get(top).cloned();
                let folder = new.folder(&self.folder, numbers, folders)?;
                let after = new.names.get(top);
                // Before a file is in it: after a crash, the others go there.
                if let Some(diary) = &self.diary
                    && let Some(name) = after.filter(|after| before.as_ref() != Some(after))
                    && let Some(made) = self.top(&top[0], name)
                {
                    diary.made(&made);
                }
                folder
            }
        };
        let name = first_free(numbers, &folder, name, |name| {
            self.staging.publish(staged, &folder, name)
        })?;
        let target = folder.path().join(name);
        files.push(target.clone());
        match folders.len().checked_sub(1) {
            None => received.push(target.clone()),
            Some(above) => {
                let top = folder.path().ancestors().nth(above);
                let top = top.unwrap_or(folder.path()).to_path_buf();
                if !received.contains(&top) {
                    received.push(top);
                }
            }
        }
        Ok(target)
    }

    /// Removes the hidden folder with what is unfinished in it, and gives what
    /// was received. Only what was made here is removed.
    pub fn close(&self) -> Landed {
        for number in 0..self.next.load(Ordering::Relaxed) {
            // Most of them have their name and their place by now.
            let _ = self.staging.remove(&number.to_string());
        }
        match self.folder.remove_folder(&self.hidden) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                tracing::warn!("cannot remove the folder of unfinished files: {error}");
            }
            _ => {
                let hidden = self.folder().join(&self.hidden);
                if let Err(error) = change(&self.list, |list| list.retain(|one| *one != hidden)) {
                    tracing::warn!("cannot update the list of unfinished files: {error}");
                }
            }
        }
        let mut placed = self.placed.lock().expect("no panic while it is held");
        let mut received = std::mem::take(&mut placed.received);
        received.retain(|path| path.exists());
        let folders = [&placed.new, &placed.old].into_iter().flat_map(|tree| {
            let tops = tree.names.iter().filter(|(sent, _)| sent.len() == 1);
            tops.filter_map(|(sent, name)| self.top(&sent[0], name))
        });
        Landed {
            folders: folders.filter(|old| received.contains(&old.at)).collect(),
            received,
        }
    }
}

impl Landing {
    /// The top folder that is here as `name`.
    fn top(&self, sent: &str, name: &str) -> Option<Old> {
        let at = self.folder().join(name);
        Some(Old {
            sent: sent.to_string(),
            mark: Mark::at(&at)?,
            at,
        })
    }

    /// Waits until what arrived is safe from a power cut: the sender will not
    /// send it again. Slow.
    pub fn sync(&self) {
        let mut placed = self.placed.lock().expect("no panic while it is held");
        let files = std::mem::take(&mut placed.files);
        drop(placed);
        if let Err(error) = self.folder.sync(&files) {
            tracing::warn!("cannot wait for the disk: {error}");
        }
    }
}

impl Tree {
    /// The folder on the disk for the one that was sent, made when it is not
    /// there yet. One that was there before is never shared with, unless this
    /// tree completes it.
    fn folder(
        &mut self,
        root: &Folder,
        numbers: &mut HashMap<PathBuf, u32>,
        sent: &[String],
    ) -> io::Result<Folder> {
        let mut folder = root.again()?;
        for depth in 1..=sent.len() {
            let sent = &sent[..depth];
            let wanted = &sent[depth - 1];
            let known = self.names.get(sent).cloned();
            // Entered again for each file: the folder can have changed
            // meanwhile.
            let there = match &known {
                Some(name) => folder.enter(name).ok(),
                None if self.completes => match folder.enter(wanted) {
                    Ok(inside) => Some(inside),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                    // A link, or something that is not a folder.
                    Err(error) => return Err(error),
                },
                None => None,
            };
            let (name, inside) = match there {
                Some(inside) => (known.clone().unwrap_or_else(|| wanted.clone()), inside),
                // The user renamed or removed the folder during the transfer.
                None if self.completes && depth == 1 => {
                    return Err(io::ErrorKind::NotFound.into());
                }
                None => {
                    if known.is_some() {
                        numbers.remove(&folder.path().join(wanted));
                    }
                    let name = first_free(numbers, &folder, wanted, |name| folder.make(name))?;
                    let inside = folder.enter(&name)?;
                    (name, inside)
                }
            };
            if self.completes && inside.has(names::REPOSITORY) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            if known.as_ref() != Some(&name) {
                self.names.insert(sent.to_vec(), name);
            }
            folder = inside;
        }
        Ok(folder)
    }
}

/// Does `make` with `name`, or with the first numbered one that it does not find
/// taken, and says which.
fn first_free(
    numbers: &mut HashMap<PathBuf, u32>,
    folder: &Folder,
    name: &str,
    make: impl Fn(&str) -> io::Result<()>,
) -> io::Result<String> {
    let path = folder.path().join(name);
    let mut number = numbers.get(&path).copied().unwrap_or(0);
    loop {
        let candidate = names::numbered(name, number);
        number += 1;
        match make(&candidate) {
            Ok(()) => {
                numbers.insert(path, number);
                return Ok(candidate);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

/// The name that a new folder would get in `folder` now.
pub fn free_name(folder: &Path, name: &str) -> String {
    let mut names = (0..).map(|number| names::numbered(name, number));
    let is_free = |name: &String| fs::symlink_metadata(folder.join(name)).is_err();
    names.find(is_free).expect("the numbers do not run out")
}

/// Removes what a crash or a power cut left behind: only the folders that
/// Tetrapod wrote down as its own.
pub fn sweep(list: &Path) {
    let hidden: Vec<PathBuf> = match files::load(list) {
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
    let kept: Vec<PathBuf> = hidden
        .into_iter()
        .filter(|hidden| {
            if ours(hidden) {
                fs::remove_dir_all(hidden).is_err()
            } else {
                hidden.parent().is_some_and(|folder| !folder.is_dir())
            }
        })
        .collect();
    if let Err(error) = files::save(list, &kept) {
        tracing::warn!("cannot update the list of unfinished files: {error}");
    }
}

fn change(path: &Path, change: impl FnOnce(&mut Vec<PathBuf>)) -> io::Result<()> {
    // Two transfers can end at the same moment.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().expect("no panic while it is held");
    // A list that cannot be read is worth less than the files to come.
    let mut list = files::load(path).ok().flatten().unwrap_or_default();
    change(&mut list);
    files::save(path, &list)
}

/// What an error while writing in `folder` means.
pub fn cannot_write(folder: &Path, error: &io::Error) -> Failure {
    use io::ErrorKind::{QuotaExceeded, StorageFull};
    if matches!(error.kind(), StorageFull | QuotaExceeded) {
        return Failure::NoRoom {
            needed: 0,
            free: fs4::available_space(folder).unwrap_or(0),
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
    use std::io::Write as _;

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
            self.land_on(mark, &[])
        }

        /// The same, which completes the folders of `old`.
        fn land_on(&self, mark: &str, old: &[Old]) -> Landing {
            Landing::open(&self.folder, mark, &self.ledger, old, None).unwrap()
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
        let (staged, mut file) = landing.stage().unwrap();
        file.write_all(content.as_bytes()).unwrap();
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

        assert_eq!(landing.close().received, [desk.folder.join("Camera")]);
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
        let received = landing.close().received;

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

    #[cfg(unix)]
    #[test]
    fn a_link_planted_in_the_hidden_folder_leads_nowhere() {
        use std::os::unix::fs::symlink;
        let desk = desk();
        let outside = tempfile::tempdir().unwrap();
        // The name of the hidden folder is taken by a link.
        symlink(outside.path(), desk.folder.join(".tetrapod-1")).unwrap();
        let landing = desk.land("1");
        // So is the one of the first file.
        let hidden = desk.folder.join(".tetrapod-1 (1)");
        symlink(outside.path().join("x"), hidden.join("0")).unwrap();
        assert!(landing.stage().is_err());
        receive(&landing, "a.txt", "x");

        // And the hidden folder is moved away during the transfer.
        let moved = outside.path().join("moved");
        fs::rename(&hidden, &moved).unwrap();
        symlink(outside.path(), &hidden).unwrap();
        let (staged, _file) = landing.stage().unwrap();
        assert!(moved.join(&staged).exists());
        landing.close();
        assert_eq!(moved.read_dir().unwrap().count(), 0);
        assert_eq!(outside.path().read_dir().unwrap().count(), 1);
    }

    /// The folder that a first transfer made, with one file in it.
    fn first(desk: &Desk) -> Old {
        let landing = desk.land("1");
        receive(&landing, "Camera/1.jpg", "one");
        landing.close().folders.remove(0)
    }

    #[test]
    fn completing_a_folder_adds_and_never_replaces() {
        let desk = desk();
        let old = first(&desk);
        assert_eq!(
            (&*old.sent, &old.at),
            ("Camera", &desk.folder.join("Camera"))
        );
        fs::create_dir(old.at.join("trip")).unwrap();

        let landing = desk.land_on("2", std::slice::from_ref(&old));
        receive(&landing, "Camera/1.jpg", "another");
        receive(&landing, "Camera/2.jpg", "two");
        receive(&landing, "Camera/trip/3.jpg", "three");
        receive(&landing, "Camera/new/4.jpg", "four");
        receive(&landing, "Other/5.jpg", "five");
        let landed = landing.close();
        assert_eq!(
            desk.names(),
            [
                "Camera/1 (1).jpg",
                "Camera/1.jpg",
                "Camera/2.jpg",
                "Camera/new/4.jpg",
                "Camera/trip/3.jpg",
                "Other/5.jpg",
            ]
        );
        let first = fs::read_to_string(old.at.join("1.jpg")).unwrap();
        assert_eq!(first, "one");
        assert_eq!(landed.received, [old.at.clone(), desk.folder.join("Other")]);
        assert!(landed.folders.contains(&old));
    }

    #[test]
    fn what_may_not_complete_a_folder_gets_another_one() {
        let desk = desk();
        let old = first(&desk);
        for repository in ["code", "worktree"] {
            fs::create_dir(old.at.join(repository)).unwrap();
        }
        fs::create_dir(old.at.join("code/.git")).unwrap();
        // A worktree has a file in its place.
        fs::write(old.at.join("worktree/.git"), "gitdir: x").unwrap();
        let landing = desk.land_on("2", std::slice::from_ref(&old));
        receive(&landing, "Camera/.hidden", "x");
        receive(&landing, "Camera/.config/x", "x");
        receive(&landing, "Camera/code/x", "x");
        receive(&landing, "Camera/worktree/deeper/x", "x");
        receive(&landing, "Camera/2.jpg", "two");
        // It becomes a repository during the transfer.
        fs::create_dir(old.at.join(".git")).unwrap();
        receive(&landing, "Camera/3.jpg", "three");
        landing.close();
        assert_eq!(
            desk.names(),
            [
                "Camera (1)/.config/x",
                "Camera (1)/.hidden",
                "Camera (1)/3.jpg",
                "Camera (1)/code/x",
                "Camera (1)/worktree/deeper/x",
                "Camera/1.jpg",
                "Camera/2.jpg",
                "Camera/worktree/.git",
            ]
        );

        // And the next one does not even begin to complete it.
        assert!(!can_complete(&old));
        let landing = desk.land_on("3", &[old]);
        receive(&landing, "Camera/4.jpg", "four");
        landing.close();
        assert!(desk.folder.join("Camera (2)/4.jpg").exists());
    }

    #[cfg(unix)]
    #[test]
    fn completing_a_folder_follows_no_link() {
        use std::os::unix::fs::symlink;
        let desk = desk();
        let old = first(&desk);
        let outside = tempfile::tempdir().unwrap();
        symlink(outside.path(), old.at.join("trip")).unwrap();
        symlink(outside.path().join("x"), old.at.join("2.jpg")).unwrap();
        let landing = desk.land_on("2", std::slice::from_ref(&old));
        receive(&landing, "Camera/trip/a.jpg", "a");
        receive(&landing, "Camera/2.jpg", "two");
        // The folder itself is replaced by a link during the transfer.
        fs::rename(&old.at, desk.folder.join("moved")).unwrap();
        symlink(outside.path(), &old.at).unwrap();
        receive(&landing, "Camera/3.jpg", "three");
        landing.close();
        assert_eq!(outside.path().read_dir().unwrap().count(), 0);
        assert!(desk.folder.join("moved/2 (1).jpg").is_file());
        assert!(desk.folder.join("Camera (1)/trip/a.jpg").is_file());
        assert!(desk.folder.join("Camera (1)/3.jpg").is_file());
        assert!(!can_complete(&old));
    }

    // Windows gives the date of a folder to the next one that has its name.
    #[cfg(unix)]
    #[test]
    fn another_folder_with_the_same_path_is_not_completed() {
        let desk = desk();
        let old = first(&desk);
        assert!(can_complete(&old));
        fs::rename(&old.at, desk.folder.join("moved")).unwrap();
        fs::create_dir(&old.at).unwrap();
        assert!(!can_complete(&old));
    }

    #[test]
    fn only_our_own_leftovers_are_removed() {
        let desk = desk();
        let landing = desk.land("crashed");
        let (_, mut file) = landing.stage().unwrap();
        file.write_all(b"half").unwrap();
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
            Landing::open(&gone, "1", &desk.ledger, &[], None).err(),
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
        assert_eq!(landing.close().received, [desk.folder.join("a.txt")]);
    }

    #[test]
    fn the_reserve_is_kept() {
        assert!(has_room(5, Some(RESERVE + 5)));
        assert!(!has_room(6, Some(RESERVE + 5)));
        assert!(!has_room(u64::MAX, Some(u64::MAX)));
        assert!(has_room(1, None));
    }
}
