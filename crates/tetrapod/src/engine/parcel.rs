//! What is ready to be sent: files and folders, counted in the background. Only
//! their paths are kept; the folders are read again when they leave.

use super::failure::Failure;
use super::files;
use super::hub::{Note, Notes};
use super::state::{Fate, Item, LeftOut, Parcel, WhyLeftOut};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::SystemTime;

/// How many left out paths are kept to be shown.
const MOST_LEFT_OUT: usize = 200;

/// A file to send, as it was when it was listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    #[serde(with = "files::any_path")]
    pub path: PathBuf,
    /// The path the other device sees: the name of the chosen folder, then what
    /// is inside it, with `/` in between.
    pub sent_as: String,
    pub bytes: u64,
    #[serde(with = "files::any_date")]
    pub modified: Option<SystemTime>,
}

/// Lists the files of `root`, which is a file or a folder, until `each` answers
/// `false`. Gives what was left out.
///
/// A link that was chosen itself is followed: the user pointed at it. A link
/// inside a folder is not, since nobody did.
pub fn list(root: &Path, mut each: impl FnMut(Listed) -> bool) -> Result<Vec<LeftOut>, Failure> {
    let details = fs::metadata(root).map_err(|error| why_not_read(&error))?;
    let name = name_of(root);
    if details.is_file() {
        each(Listed::new(root.into(), name, &details));
        return Ok(Vec::new());
    }
    if !details.is_dir() {
        return Err(Failure::Unreadable);
    }

    let mut left_out = Vec::new();
    let mut folders = vec![(root.to_path_buf(), name)];
    while let Some((folder, sent_as)) = folders.pop() {
        let mut leave = |path: PathBuf, why| {
            if left_out.len() < MOST_LEFT_OUT {
                left_out.push(LeftOut { path, why });
            }
        };
        let mut entries: Vec<fs::DirEntry> = match fs::read_dir(&folder).and_then(Iterator::collect)
        {
            Ok(entries) => entries,
            Err(_) => {
                leave(folder, WhyLeftOut::Unreadable);
                continue;
            }
        };
        if entries.is_empty() {
            leave(folder, WhyLeftOut::EmptyFolder);
            continue;
        }
        entries.sort_by_key(fs::DirEntry::file_name);
        let mut inside = Vec::new();
        for entry in entries {
            let path = entry.path();
            let sent_as = format!("{sent_as}/{}", entry.file_name().to_string_lossy());
            // Neither of the two follows a link.
            let details = match entry.metadata() {
                Ok(details) => details,
                Err(_) => {
                    leave(path, WhyLeftOut::Unreadable);
                    continue;
                }
            };
            if details.is_dir() {
                inside.push((path, sent_as));
            } else if details.is_file() {
                if !each(Listed::new(path, sent_as, &details)) {
                    return Ok(left_out);
                }
            } else if details.is_symlink() {
                leave(path, WhyLeftOut::Link);
            } else {
                leave(path, WhyLeftOut::Special);
            }
        }
        folders.extend(inside.into_iter().rev());
    }
    Ok(left_out)
}

/// The name of a chosen file or folder. A whole disk has none.
pub fn name_of(root: &Path) -> String {
    root.file_name()
        .map_or_else(|| "files".into(), |name| name.to_string_lossy())
        .into_owned()
}

impl Listed {
    fn new(path: PathBuf, sent_as: String, details: &fs::Metadata) -> Self {
        Self {
            path,
            sent_as,
            bytes: details.len(),
            modified: details.modified().ok(),
        }
    }

    /// Whether `details` are still those of the file that was listed.
    pub fn is_still(&self, details: &fs::Metadata) -> bool {
        details.len() == self.bytes && details.modified().ok() == self.modified
    }
}

pub fn why_not_read(error: &io::Error) -> Failure {
    match error.kind() {
        io::ErrorKind::NotFound => Failure::Vanished,
        _ => Failure::Unreadable,
    }
}

fn whole(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.into())
}

/// Each of `paths` once, and none that is inside another: the same file would
/// leave twice, under two names.
pub fn distinct(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let paths: Vec<PathBuf> = paths.iter().map(|path| whole(path)).collect();
    let all: HashSet<&Path> = paths.iter().map(PathBuf::as_path).collect();
    let mut taken = HashSet::new();
    let mut distinct = Vec::new();
    for path in &paths {
        let is_inside = path.ancestors().skip(1).any(|above| all.contains(above));
        if !is_inside && taken.insert(path) {
            distinct.push(path.clone());
        }
    }
    distinct
}

/// The parcel being prepared.
#[derive(Default)]
pub struct Preparing {
    entries: Vec<Entry>,
    next_id: u64,
    fate: Fate,
}

/// A file or a folder on its way out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    /// Its number in the parcel, which is never given to another one. `None`
    /// when it did not come from there, or before a restart.
    #[serde(skip)]
    pub item: Option<u64>,
    #[serde(with = "files::any_path")]
    pub path: PathBuf,
}

struct Entry {
    item: Item,
    count: Arc<Counter>,
}

#[derive(Default)]
struct Counter {
    files: AtomicU64,
    bytes: AtomicU64,
    stop: AtomicBool,
}

impl Drop for Entry {
    fn drop(&mut self) {
        self.count.stop.store(true, Ordering::Relaxed);
    }
}

impl Preparing {
    /// Adds files and folders, to another parcel when this one has gone.
    pub fn add(&mut self, paths: &[PathBuf], notes: &Notes) {
        if self.fate != Fate::Ready {
            self.clear();
        }
        for path in paths {
            self.add_one(path, notes);
        }
    }

    /// Adds a file or a folder and starts to count it. What is already in the
    /// parcel, alone or inside a folder of it, is not added twice.
    fn add_one(&mut self, path: &Path, notes: &Notes) {
        let path = whole(path);
        if self
            .entries
            .iter()
            .any(|entry| path.starts_with(&entry.item.path))
        {
            return;
        }
        self.entries
            .retain(|entry| !entry.item.path.starts_with(&path));

        let id = self.next_id;
        self.next_id += 1;
        let count = Arc::new(Counter::default());
        self.entries.push(Entry {
            item: Item {
                id,
                name: name_of(&path),
                path: path.clone(),
                folder: false,
                files: 0,
                bytes: 0,
                counting: true,
                left_out: Arc::new([]),
                going_to: Vec::new(),
            },
            count: count.clone(),
        });
        let notes = notes.clone();
        tokio::task::spawn_blocking(move || {
            let result = list(&path, |file| {
                count.files.fetch_add(1, Ordering::Relaxed);
                count.bytes.fetch_add(file.bytes, Ordering::Relaxed);
                !count.stop.load(Ordering::Relaxed)
            });
            let _ = notes.send(Note::Counted {
                item: id,
                folder: path.is_dir(),
                result,
            });
        });
    }

    /// The end of a count. Gives the path back when it could not be read, and
    /// is then no longer in the parcel.
    pub fn counted(
        &mut self,
        id: u64,
        folder: bool,
        result: Result<Vec<LeftOut>, Failure>,
    ) -> Option<(PathBuf, Failure)> {
        let at = self.entries.iter().position(|entry| entry.item.id == id)?;
        match result {
            Ok(left_out) => {
                self.refresh();
                let item = &mut self.entries[at].item;
                item.folder = folder;
                item.counting = false;
                item.left_out = left_out.into();
                None
            }
            Err(why) => Some((self.entries.remove(at).item.path.clone(), why)),
        }
    }

    /// Reads the counts that are still going.
    pub fn refresh(&mut self) {
        for entry in &mut self.entries {
            entry.item.files = entry.count.files.load(Ordering::Relaxed);
            entry.item.bytes = entry.count.bytes.load(Ordering::Relaxed);
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.entries.retain(|entry| entry.item.id != id);
        if self.entries.is_empty() {
            self.fate = Fate::Ready;
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.fate = Fate::Ready;
    }

    /// The items `went` have arrived, or wait for their device. Those added
    /// since stay, alone: they have not gone anywhere.
    pub fn went(&mut self, went: &[Chosen], fate: Fate) {
        let has_gone = |entry: &Entry| went.iter().any(|one| one.item == Some(entry.item.id));
        if self.entries.is_empty() {
            return;
        }
        if self.entries.iter().all(has_gone) {
            self.fate = fate;
        } else if self.fate == Fate::Ready {
            self.entries.retain(|entry| !has_gone(entry));
        }
    }

    /// The items `back` no longer wait for a device.
    pub fn came_back(&mut self, back: &[Chosen]) {
        let is_back = |entry: &Entry| back.iter().any(|one| one.item == Some(entry.item.id));
        if self.fate == Fate::Parked && self.entries.iter().all(is_back) {
            self.fate = Fate::Ready;
        }
    }

    pub fn is_counting(&self) -> bool {
        self.entries.iter().any(|entry| entry.item.counting)
    }

    pub fn chosen(&self) -> Vec<Chosen> {
        self.entries
            .iter()
            .map(|entry| Chosen {
                item: Some(entry.item.id),
                path: entry.item.path.clone(),
            })
            .collect()
    }

    pub fn shown(&self) -> Parcel {
        Parcel {
            items: self
                .entries
                .iter()
                .map(|entry| entry.item.clone())
                .collect(),
            fate: self.fate,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    fn all(root: &Path) -> (Vec<(String, u64)>, Vec<LeftOut>) {
        let mut files = Vec::new();
        let left_out = list(root, |file| {
            files.push((file.sent_as, file.bytes));
            true
        })
        .unwrap();
        (files, left_out)
    }

    #[test]
    fn a_folder_is_sent_with_its_name_and_in_order() {
        let root = tempfile::tempdir().unwrap();
        let camera = root.path().join("Camera");
        fs::create_dir_all(camera.join("b/empty")).unwrap();
        fs::write(camera.join("c.jpg"), "333").unwrap();
        fs::write(camera.join("a.jpg"), "1").unwrap();
        fs::write(camera.join("b/x.jpg"), "22").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc", camera.join("b/link")).unwrap();

        let (files, left_out) = all(&camera);
        assert_eq!(
            files,
            [
                ("Camera/a.jpg".to_string(), 1),
                ("Camera/c.jpg".to_string(), 3),
                ("Camera/b/x.jpg".to_string(), 2),
            ]
        );
        let left_out: Vec<_> = left_out.iter().map(|left| left.why).collect();
        #[cfg(unix)]
        assert_eq!(left_out, [WhyLeftOut::Link, WhyLeftOut::EmptyFolder]);
        #[cfg(not(unix))]
        assert_eq!(left_out, [WhyLeftOut::EmptyFolder]);

        // The link was chosen: what it points at is sent.
        #[cfg(unix)]
        {
            let link = root.path().join("album");
            std::os::unix::fs::symlink(&camera, &link).unwrap();
            assert_eq!(all(&link).0[0].0, "album/a.jpg");
        }
        assert_eq!(all(&camera.join("a.jpg")).0, [("a.jpg".to_string(), 1)]);
        assert_eq!(
            list(&root.path().join("gone"), |_| true),
            Err(Failure::Vanished)
        );
    }

    fn paths(parcel: &Preparing) -> Vec<PathBuf> {
        parcel.chosen().into_iter().map(|one| one.path).collect()
    }

    fn is_ready(parcel: &Preparing) -> bool {
        parcel.shown().fate == Fate::Ready
    }

    #[tokio::test]
    async fn a_parcel_that_waits_comes_back_when_it_no_longer_does() {
        let (notes, _inbox) = mpsc::unbounded_channel();
        let mut parcel = Preparing::default();
        parcel.add(&["/a".into(), "/b".into()], &notes);
        let went = parcel.chosen();
        parcel.went(&went, Fate::Parked);
        assert_eq!(parcel.shown().fate, Fate::Parked);
        parcel.came_back(&went);
        assert!(is_ready(&parcel));

        // It arrived at another device meanwhile.
        parcel.went(&went, Fate::Parked);
        parcel.went(&went, Fate::Sent);
        parcel.came_back(&went);
        assert_eq!(parcel.shown().fate, Fate::Sent);

        // Another list by now.
        parcel.add(&["/c".into()], &notes);
        assert_eq!(paths(&parcel).len(), 1);
        parcel.came_back(&went);
        parcel.went(&went, Fate::Sent);
        assert!(is_ready(&parcel));
    }

    #[tokio::test]
    async fn only_what_arrived_counts_as_sent() {
        let (notes, _inbox) = mpsc::unbounded_channel();
        let root = tempfile::tempdir().unwrap();
        let [a, b, c] = ["a", "b", "c"].map(|name| root.path().join(name));
        let mut parcel = Preparing::default();
        let add = |parcel: &mut Preparing, path: &PathBuf| {
            parcel.add(std::slice::from_ref(path), &notes);
        };

        add(&mut parcel, &a);
        let first = parcel.chosen();
        // Added while the first one travels.
        add(&mut parcel, &b);
        parcel.went(&first, Fate::Sent);
        assert_eq!(paths(&parcel), [b.as_path()], "it has not left yet");
        assert!(is_ready(&parcel));

        parcel.went(&parcel.chosen(), Fate::Sent);
        assert!(!is_ready(&parcel) && paths(&parcel) == [b.as_path()]);
        add(&mut parcel, &c);
        assert_eq!(paths(&parcel), [c.as_path()], "another parcel");
        assert!(is_ready(&parcel));

        // Emptied and filled again meanwhile, even with the same file.
        let gone = parcel.chosen();
        parcel.clear();
        add(&mut parcel, &c);
        parcel.went(&gone, Fate::Sent);
        assert!(is_ready(&parcel) && paths(&parcel) == [c.as_path()]);

        parcel.went(&parcel.chosen(), Fate::Sent);
        parcel.remove(parcel.chosen()[0].item.unwrap());
        assert!(is_ready(&parcel), "nothing is left to call sent");
    }

    #[tokio::test]
    async fn nothing_is_in_the_parcel_twice() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("folder");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("inside"), "12345").unwrap();
        fs::write(root.path().join("folder.txt"), "1").unwrap();
        let (notes, mut inbox) = mpsc::unbounded_channel();
        let mut parcel = Preparing::default();

        let inside = folder.join("inside");
        parcel.add(&[inside.clone(), inside.clone()], &notes);
        assert_eq!(paths(&parcel), [inside.as_path()]);
        parcel.add(&[folder.clone(), inside], &notes);
        assert_eq!(paths(&parcel), [folder.as_path()], "the folder has it");
        let others = ["folder.txt", "gone"].map(|name| root.path().join(name));
        parcel.add(&others, &notes);
        assert!(parcel.is_counting());

        let mut gone = Vec::new();
        for _ in 0..4 {
            let Some(Note::Counted {
                item,
                folder,
                result,
            }) = inbox.recv().await
            else {
                panic!("not a count")
            };
            gone.extend(parcel.counted(item, folder, result));
        }
        assert_eq!(gone, [(root.path().join("gone"), Failure::Vanished)]);
        let shown = parcel.shown();
        assert_eq!((shown.files(), shown.bytes()), (2, 6));
        assert!(!shown.is_counting() && shown.items[0].folder && !shown.items[1].folder);

        parcel.remove(shown.items[0].id);
        assert_eq!(parcel.shown().files(), 1);
    }

    #[test]
    fn paths_that_overlap_leave_once() {
        let paths = |all: &[&str]| all.iter().map(PathBuf::from).collect::<Vec<_>>();
        #[cfg(windows)]
        let paths = |all: &[&str]| {
            paths(all)
                .iter()
                .map(|path| whole(path))
                .collect::<Vec<_>>()
        };
        let chosen = [
            "/a/Dir/b/c",
            "/a/Dir",
            "/a/Dir/x",
            "/a/Dir 2",
            "/a/x",
            "/a/x",
        ];
        assert_eq!(
            distinct(paths(&chosen)),
            paths(&["/a/Dir", "/a/Dir 2", "/a/x"])
        );
    }
}
