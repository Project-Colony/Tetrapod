//! What is ready to be sent: files and folders, counted in the background. Only
//! their paths are kept; the folders are read again when they leave.

use super::bulk::{Bulk, Weight};
use super::failure::Failure;
use super::files;
use super::hub::{Note, Notes};
use super::secrets::is_secret;
use super::state::{Fate, Item, LeftOut, Parcel, Secrets, WhyLeftOut};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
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
/// `false`. It hears for each one in which bulk it is, if any. Those that are in
/// a bulk of `without` are not listed at all. Gives what else was left out.
///
/// A link that was chosen itself is followed: the user pointed at it. A link
/// inside a folder is not, since nobody did.
pub fn list(
    root: &Path,
    without: &[Bulk],
    mut each: impl FnMut(Listed, Option<Bulk>) -> bool,
) -> Result<Vec<LeftOut>, Failure> {
    let details = fs::metadata(root).map_err(|error| why_not_read(&error))?;
    let name = name_of(root);
    if details.is_file() {
        each(Listed::new(root.into(), name, &details), None);
        return Ok(Vec::new());
    }
    if !details.is_dir() {
        return Err(Failure::Unreadable);
    }

    let mut left_out = Vec::new();
    let mut folders = vec![(root.to_path_buf(), name, None)];
    while let Some((folder, sent_as, bulk)) = folders.pop() {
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
                // Inside of one, everything is a part of it.
                let bulk = bulk.or_else(|| Bulk::of(&folder, &entry.file_name()));
                if bulk.is_none_or(|bulk| !without.contains(&bulk)) {
                    inside.push((path, sent_as, bulk));
                }
            } else if details.is_file() {
                if !each(Listed::new(path, sent_as, &details), bulk) {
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
    /// What the user leaves here, of all that is chosen.
    without: Vec<Bulk>,
    /// What the user took out last, and could want back.
    removed: Option<Removed>,
}

/// Entries that were taken out, with the place that each one had.
struct Removed {
    entries: Vec<(usize, Entry)>,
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
    /// What the user leaves here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub without: Vec<Bulk>,
}

struct Entry {
    item: Item,
    count: Arc<Counter>,
}

#[derive(Default)]
struct Counter {
    files: AtomicU64,
    bytes: AtomicU64,
    /// The part of the two that is in each [`Bulk`], in the order of their list.
    bulk: [(AtomicU64, AtomicU64); Bulk::ALL.len()],
    secrets: Mutex<Secrets>,
    stop: AtomicBool,
}

impl Counter {
    fn add(&self, file: &Listed, bulk: Option<Bulk>) {
        self.files.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(file.bytes, Ordering::Relaxed);
        let at = bulk.and_then(|bulk| Bulk::ALL.iter().position(|one| *one == bulk));
        if let Some((files, bytes)) = at.map(|at| &self.bulk[at]) {
            files.fetch_add(1, Ordering::Relaxed);
            bytes.fetch_add(file.bytes, Ordering::Relaxed);
        }
        if keeps_secret(file, bulk) {
            let mut secrets = self.secrets.lock().expect("no panic while it is held");
            secrets.add(&file.sent_as);
        }
    }
}

/// Whether the user has to know that this file leaves. The packages that are
/// downloaded or built have keys too, for their own tests, which are no secret.
pub fn keeps_secret(file: &Listed, bulk: Option<Bulk>) -> bool {
    bulk.is_none() && is_secret(&file.path)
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
            self.entries.clear();
            self.fate = Fate::Ready;
            self.removed = None;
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
                bulk: Arc::new([]),
                secrets: Secrets::default(),
                going_to: Vec::new(),
            },
            count: count.clone(),
        });
        let notes = notes.clone();
        tokio::task::spawn_blocking(move || {
            let result = list(&path, &[], |file, bulk| {
                count.add(&file, bulk);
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
        self.refresh();
        let taken_out = self
            .removed
            .iter_mut()
            .flat_map(|removed| &mut removed.entries);
        let taken_out = taken_out.map(|(_, entry)| entry);
        let mut entries = self.entries.iter_mut().chain(taken_out);
        let item = &mut entries.find(|entry| entry.item.id == id)?.item;
        item.folder = folder;
        item.counting = false;
        match result {
            Ok(left_out) => {
                item.left_out = left_out.into();
                None
            }
            Err(why) => {
                let at = self.entries.iter().position(|entry| entry.item.id == id)?;
                Some((self.entries.remove(at).item.path.clone(), why))
            }
        }
    }

    /// Reads the counts that are still going.
    pub fn refresh(&mut self) {
        for entry in &mut self.entries {
            entry.read(&self.without);
        }
    }

    /// Takes one out, until [`Preparing::put_back`].
    pub fn remove(&mut self, id: u64) {
        self.take_out(|entry| entry.item.id == id);
    }

    /// Takes everything out.
    pub fn clear(&mut self) {
        self.take_out(|_| true);
    }

    fn take_out(&mut self, is_taken: impl Fn(&Entry) -> bool) {
        let fate = self.fate;
        let entries = std::mem::take(&mut self.entries).into_iter().enumerate();
        let (taken, kept): (Vec<_>, Vec<_>) = entries.partition(|(_, entry)| is_taken(entry));
        self.entries = kept.into_iter().map(|(_, entry)| entry).collect();
        if self.entries.is_empty() {
            self.fate = Fate::Ready;
        }
        if !taken.is_empty() {
            self.removed = Some(Removed {
                entries: taken,
                fate,
            });
        }
    }

    /// Puts what was taken out last where it was, with what was added since.
    pub fn put_back(&mut self) {
        let Some(removed) = self.removed.take() else {
            return;
        };
        // Alone, it is the same parcel as before.
        let is_same = self.entries.is_empty();
        for (at, entry) in removed.entries {
            let path = &entry.item.path;
            let mut others = self.entries.iter().map(|other| &other.item.path);
            if !others.any(|other| path.starts_with(other) || other.starts_with(path)) {
                let at = at.min(self.entries.len());
                self.entries.insert(at, entry);
            }
        }
        if is_same {
            self.fate = removed.fate;
        }
        self.refresh();
    }

    /// Leaves what is of this kind here, or takes it along again.
    pub fn leave_out(&mut self, bulk: Bulk, is_left: bool) {
        self.without.retain(|one| *one != bulk);
        if is_left {
            self.without.push(bulk);
        }
        self.refresh();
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
            // What was taken out before did not go with it.
            self.removed = None;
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
                without: self.without.clone(),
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
            without: self.without.clone(),
        }
    }
}

impl Entry {
    /// Takes in what was counted until now, without what stays here.
    fn read(&mut self, without: &[Bulk]) {
        let read = |number: &AtomicU64| number.load(Ordering::Relaxed);
        let weights = Bulk::ALL.iter().zip(&self.count.bulk);
        let weights = weights.map(|(bulk, (files, bytes))| Weight {
            bulk: *bulk,
            files: read(files),
            bytes: read(bytes),
        });
        let weights: Vec<Weight> = weights.filter(|weight| weight.files > 0).collect();
        let left = weights.iter().filter(|one| without.contains(&one.bulk));
        let left = left.fold((0, 0), |sum, one| (sum.0 + one.files, sum.1 + one.bytes));
        // One is counted before the other: they can be apart for a moment.
        self.item.files = read(&self.count.files).saturating_sub(left.0);
        self.item.bytes = read(&self.count.bytes).saturating_sub(left.1);
        if *self.item.bulk != *weights {
            self.item.bulk = weights.into();
        }
        let secrets = self.count.secrets.lock();
        self.item.secrets = secrets.expect("no panic while it is held").clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    fn all(root: &Path) -> (Vec<(String, u64)>, Vec<LeftOut>) {
        let mut files = Vec::new();
        let left_out = list(root, &[], |file, _| {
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
            list(&root.path().join("gone"), &[], |_, _| true),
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
    async fn what_was_taken_out_comes_back_where_it_was() {
        let (notes, _inbox) = mpsc::unbounded_channel();
        let root = tempfile::tempdir().unwrap();
        let [a, b, c] = ["a", "b", "c"].map(|name| root.path().join(name));
        let mut parcel = Preparing::default();
        parcel.add(&[a.clone(), b.clone(), c.clone()], &notes);
        let before = parcel.chosen();
        parcel.remove(before[1].item.unwrap());
        assert_eq!(paths(&parcel), [a.as_path(), c.as_path()]);
        parcel.put_back();
        assert_eq!(parcel.chosen(), before, "with its number");
        parcel.put_back();
        assert_eq!(parcel.chosen(), before, "once");

        // A parcel that arrived is still that one after the list was emptied.
        parcel.went(&before, Fate::Sent);
        parcel.clear();
        assert!(is_ready(&parcel) && paths(&parcel).is_empty());
        parcel.put_back();
        assert_eq!(parcel.chosen(), before);
        assert_eq!(parcel.shown().fate, Fate::Sent);

        // Not into another parcel, nor beside the folder that holds it now.
        parcel.remove(before[0].item.unwrap());
        parcel.add(std::slice::from_ref(&b), &notes);
        parcel.put_back();
        assert_eq!(paths(&parcel), [b.as_path()]);
        parcel.clear();
        parcel.add(&[root.path().into()], &notes);
        parcel.put_back();
        assert_eq!(paths(&parcel), [root.path()]);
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
