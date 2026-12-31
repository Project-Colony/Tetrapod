//! What a device offers, compared with what is already here: which files are new,
//! which may not come in, and where the others would go.

use super::begun;
use super::computer::Computer;
use super::failure::Failure;
use super::fingerprint::Fingerprint;
use super::landing::{self, Old};
use super::ledger::{self, Ledger};
use super::settings::Rule;
use super::state::{Here, Odd, Offer, OfferedFile, OldFolder};
use super::{clean, names};
use localsend::model::transfer::FileDto;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// The longest text taken as a message, as LocalSend does. A longer one is a
/// file.
const LONGEST_MESSAGE: usize = 16 * 1024;

/// A file that was announced.
#[derive(Debug, Clone)]
pub struct Expected {
    /// The clean path.
    pub parts: Vec<String>,
    pub bytes: u64,
    pub modified: Option<SystemTime>,
    pub sha256: Option<String>,
    /// The path that was sent is not the one above.
    pub is_renamed: bool,
}

impl Expected {
    pub fn new(file: &FileDto) -> Self {
        let parts = names::parts(&file.file_name);
        Self {
            is_renamed: file.file_name.replace('\\', "/") != parts.join("/"),
            parts,
            bytes: file.size,
            modified: file
                .metadata
                .as_ref()
                .and_then(|dates| dates.modified_time()),
            sha256: file.sha256.clone(),
        }
    }

    pub fn name(&self) -> String {
        self.parts.join("/")
    }

    /// What the user should notice about its name.
    fn odd(&self) -> Option<Odd> {
        if self.parts.iter().any(|part| part.starts_with('.')) {
            Some(Odd::Hidden)
        } else if self.is_renamed {
            Some(Odd::Renamed)
        } else {
            None
        }
    }
}

/// The text of a request that is only a message.
pub fn message(files: &HashMap<String, FileDto>) -> Option<&str> {
    let mut all = files.values();
    let (file, None) = (all.next()?, all.next()) else {
        return None;
    };
    let text = file.preview.as_deref()?;
    // The size shows that the preview is the whole of it.
    let whole = text.len() as u64 == file.size && text.len() <= LONGEST_MESSAGE;
    let is_text = file.file_type == "text" || file.file_type.starts_with("text/");
    (whole && is_text).then_some(text)
}

/// The sum of the announced sizes. `None` when it does not fit in a number.
pub fn total(files: &HashMap<String, FileDto>) -> Option<u64> {
    files
        .values()
        .try_fold(0_u64, |total, file| total.checked_add(file.size))
}

/// Where the files of a device go, and what is known of it.
pub struct Ways {
    pub device: Fingerprint,
    /// The folder of the device or the usual one, or the one the user has just
    /// chosen, for everything.
    pub folder: PathBuf,
    /// For the files that come without a folder.
    pub rules: Vec<Rule>,
    /// The lists of what was received.
    pub lists: PathBuf,
    pub made: Vec<Old>,
    /// The device completes its folders, unless the user says otherwise.
    pub completes: bool,
    /// Whether the device is known, and is who it says it is.
    pub is_known: bool,
    /// The user has chosen the folder: nothing goes on elsewhere.
    pub is_chosen: bool,
    /// The user wants all of it this time, what is here already too.
    pub is_again: bool,
}

/// One file of an offer, once it was looked at.
#[derive(Debug, Clone)]
pub struct Line {
    /// Its name for the core.
    pub id: String,
    pub file: Expected,
    pub here: Here,
    /// Where it goes when it is not the folder of the rest.
    pub elsewhere: Option<PathBuf>,
}

/// An offer, looked at.
#[derive(Debug, Clone)]
pub struct Look {
    /// The new ones first, then in the order of a file manager.
    pub lines: Vec<Line>,
    pub folder: PathBuf,
    /// What is free in each folder that would be written to.
    pub free: HashMap<PathBuf, Option<u64>>,
    /// The folders of the offer that the device can complete, each with the name
    /// of the one that would be made instead.
    pub old: Vec<(Old, String)>,
    /// The files go there, unless the user says otherwise.
    pub completes: bool,
    /// It is the rest of a transfer.
    pub rest: Option<Cut>,
}

/// The transfer of which this is the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cut {
    pub session: String,
    /// The user had said yes to it, and not only to the device.
    pub was_asked: bool,
}

/// Compares an offer with the disk. Thousands of files can be looked at, so not
/// on the task that hears everything.
pub fn look(files: &HashMap<String, Expected>, ways: Ways, computer: &dyn Computer) -> Look {
    let ledger = if ways.is_known {
        Ledger::read(&ledger::path(&ways.lists, &ways.device))
    } else {
        Ledger::default()
    };
    let mut lines: Vec<Line> = files
        .iter()
        .map(|(id, file)| Line {
            id: id.clone(),
            here: if names::is_in_repository(&file.parts) {
                Here::Refused
            } else if !ways.is_again && ledger.has(file) {
                Here::Already
            } else {
                Here::New
            },
            elsewhere: elsewhere(file, &ways.rules).map(Path::to_path_buf),
            file: file.clone(),
        })
        .collect();
    lines.sort_by(|a, b| (a.here, &a.file.parts).cmp(&(b.here, &b.file.parts)));

    let new = lines.iter().filter(|line| line.here == Here::New);
    let new: Vec<&Expected> = new.map(|line| &line.file).collect();
    // What seems to be here has arrived since, or before, and is not missing.
    let may_go_on = ways.is_known
        && !ways.is_chosen
        && !ways.is_again
        && !new.iter().any(|file| ledger.may_have(file));
    let begun = may_go_on.then(|| begun::read(&ways.lists, &ways.device));
    let mut begun = begun.into_iter().flatten().rev();
    let begun = begun.find(|begun| begun.covers(new.iter().copied(), SystemTime::now()));
    let rest = begun.as_ref().map(|begun| Cut {
        session: begun.session.clone(),
        was_asked: !begun.alone,
    });
    let (folder, made) = match begun {
        Some(begun) => (begun.folder, begun.folders),
        None => (ways.folder, ways.made),
    };
    let old = completed(&lines, &folder, made);
    let mut look = Look {
        lines,
        folder,
        free: HashMap::new(),
        old,
        // Taken again, it would be there twice under other names.
        completes: !ways.is_again && (ways.completes || rest.is_some()),
        rest,
    };
    look.measure(computer);
    look
}

/// The folder that a rule gives to a file. A file that came in a folder stays
/// with the others of that folder.
fn elsewhere<'a>(file: &Expected, rules: &'a [Rule]) -> Option<&'a Path> {
    let [name] = file.parts.as_slice() else {
        return None;
    };
    let rule = rules.iter().find(|rule| rule.takes(name))?;
    Some(&rule.folder)
}

/// The folders of the offer that are in `folder` already, from the same device.
fn completed(lines: &[Line], folder: &Path, made: Vec<Old>) -> Vec<(Old, String)> {
    let mut found: Vec<(Old, String)> = Vec::new();
    for old in made {
        let is_offered = |line: &Line| line.file.parts.len() > 1 && line.file.parts[0] == old.sent;
        let is_first = !found.iter().any(|(other, _)| other.sent == old.sent);
        // The last one that was made is the one that the user means.
        if is_first
            && old.at.parent() == Some(folder)
            && lines.iter().any(is_offered)
            && landing::can_complete(&old)
        {
            let new = landing::free_name(folder, &old.sent);
            found.push((old, new));
        }
    }
    found
}

impl Look {
    /// The folders that some of the files go to.
    pub fn folders(&self, takes: impl Fn(&Line) -> bool) -> Vec<PathBuf> {
        let mut folders = Vec::new();
        for line in self.lines.iter().filter(|line| takes(line)) {
            let folder = line.elsewhere.as_ref().unwrap_or(&self.folder);
            if !folders.contains(folder) {
                folders.push(folder.clone());
            }
        }
        folders
    }

    /// Asks again what is free.
    pub fn measure(&mut self, computer: &dyn Computer) {
        for folder in self.folders(|line| line.here != Here::Refused) {
            let free = computer.room(&folder);
            self.free.insert(folder, free);
        }
    }

    /// What keeps the files from being written: a disk that is not there, or one
    /// without enough room.
    pub fn problem(&self, takes: impl Fn(&Line) -> bool) -> Option<Failure> {
        let missing = self.folders(&takes).into_iter().find(|path| !path.is_dir());
        if let Some(path) = missing {
            return Some(Failure::FolderMissing { path });
        }
        // Two folders with the same room to the byte are on the same disk,
        // whatever their names say.
        let mut needed: HashMap<Option<u64>, u64> = HashMap::new();
        for line in self.lines.iter().filter(|line| takes(line)) {
            let folder = line.elsewhere.as_ref().unwrap_or(&self.folder);
            let free = self.free.get(folder).copied().flatten();
            let sum = needed.entry(free).or_default();
            *sum = sum.saturating_add(line.file.bytes);
        }
        let mut short = needed.into_iter();
        let (free, needed) = short.find(|(free, needed)| !landing::has_room(*needed, *free))?;
        let free = free.unwrap_or(0);
        Some(Failure::NoRoom { needed, free })
    }

    pub fn count(&self, here: Here) -> usize {
        self.lines.iter().filter(|line| line.here == here).count()
    }

    pub fn bytes(&self, here: Here) -> u64 {
        let lines = self.lines.iter().filter(|line| line.here == here);
        lines.fold(0, |sum: u64, line| sum.saturating_add(line.file.bytes))
    }

    /// What the window shows of it.
    pub fn shown(&self) -> Offer {
        let files = self.lines.iter().map(|line| OfferedFile {
            name: line.file.name(),
            bytes: line.file.bytes,
            here: line.here,
            odd: line.file.odd(),
            elsewhere: line.elsewhere.clone().map(Arc::from),
        });
        Offer::Files {
            files: files.collect(),
            folder: self.folder.clone(),
            free: self.free.get(&self.folder).copied().flatten(),
            old: self
                .old
                .iter()
                .map(|(old, new)| OldFolder {
                    sent: old.sent.clone(),
                    name: clean::name(&old.at.file_name().unwrap_or_default().to_string_lossy()),
                    new: clean::name(new),
                    is_usual: self.completes,
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64, kind: &str, preview: Option<&str>) -> FileDto {
        FileDto {
            id: name.to_string(),
            file_name: name.to_string(),
            size,
            file_type: kind.to_string(),
            sha256: None,
            preview: preview.map(str::to_string),
            metadata: None,
        }
    }

    fn offer(files: &[FileDto]) -> HashMap<String, FileDto> {
        files
            .iter()
            .map(|file| (file.id.clone(), file.clone()))
            .collect()
    }

    #[test]
    fn only_a_whole_text_is_a_message() {
        let text =
            |size, kind, preview| message(&offer(&[file("a", size, kind, preview)])).map(str::len);
        assert_eq!(text(5, "text/plain", Some("hello")), Some(5));
        assert_eq!(text(5, "text", Some("hello")), Some(5));
        assert_eq!(text(6, "text/plain", Some("hello")), None, "a part of it");
        assert_eq!(text(5, "image/png", Some("hello")), None);
        assert_eq!(text(5, "text/plain", None), None);
        let long = "x".repeat(LONGEST_MESSAGE + 1);
        assert_eq!(text(long.len() as u64, "text/plain", Some(&long)), None);
        let two = [
            file("a", 1, "text", Some("a")),
            file("b", 1, "text", Some("b")),
        ];
        assert_eq!(message(&offer(&two)), None);
    }

    #[test]
    fn sizes_that_do_not_add_up_are_caught() {
        let sizes = [file("a", u64::MAX, "", None), file("b", 1, "", None)];
        assert_eq!(total(&offer(&sizes[..1])), Some(u64::MAX));
        assert_eq!(total(&offer(&sizes)), None);
    }

    #[test]
    fn a_name_that_deserves_a_look_has_a_mark() {
        let odd = |name: &str| Expected::new(&file(name, 1, "", None)).odd();
        assert_eq!(odd("Camera/été 1.jpg"), None);
        assert_eq!(odd(r"Camera\1.jpg"), None, "sent from Windows");
        assert_eq!(odd(".bashrc"), Some(Odd::Hidden));
        assert_eq!(odd("../../.bashrc"), Some(Odd::Hidden));
        assert_eq!(odd("../a.txt"), Some(Odd::Renamed));
        assert_eq!(odd("photo\u{202E}gnp.exe"), Some(Odd::Renamed));
    }

    /// Two disks, one of them with little room.
    #[derive(Debug)]
    struct Disks(PathBuf);

    impl Computer for Disks {
        fn cards(&self) -> Vec<super::super::network::Card> {
            Vec::new()
        }

        fn zone_of(
            &self,
            _card: String,
        ) -> futures_util::future::BoxFuture<'static, Option<String>> {
            Box::pin(std::future::ready(None))
        }

        fn wakes(&self) -> futures_util::stream::BoxStream<'static, ()> {
            Box::pin(futures_util::stream::pending())
        }

        fn stay_awake(
            &self,
        ) -> futures_util::future::BoxFuture<'static, Option<super::super::computer::Awake>>
        {
            Box::pin(std::future::ready(None))
        }

        fn downloads(&self) -> PathBuf {
            unreachable!()
        }

        fn room(&self, folder: &Path) -> Option<u64> {
            let is_small = folder.starts_with(&self.0);
            Some(landing::RESERVE + if is_small { 10 } else { 1_000 })
        }
    }

    #[test]
    fn each_kind_has_its_place_and_each_disk_its_room() {
        let root = tempfile::tempdir().unwrap();
        let folder = |name: &str| {
            let path = root.path().join(name);
            std::fs::create_dir_all(&path).unwrap();
            path
        };
        let (downloads, books) = (folder("Downloads"), folder("Books"));
        let sent = [
            file("one.cbz", 6, "", None),
            file("Two.CBZ", 5, "", None),
            file("Series/three.cbz", 900, "", None),
            file("a.txt", 1, "", None),
            file("code/.git/config", 5_000, "", None),
        ];
        let files: HashMap<String, Expected> = offer(&sent)
            .iter()
            .map(|(id, file)| (id.clone(), Expected::new(file)))
            .collect();
        let ways = Ways {
            device: Fingerprint::parse(&"A".repeat(64)).unwrap(),
            folder: downloads.clone(),
            rules: vec![Rule {
                extensions: "cbz".to_string(),
                folder: books.clone(),
            }],
            lists: root.path().join("received"),
            made: Vec::new(),
            completes: false,
            is_known: true,
            is_chosen: false,
            is_again: false,
        };
        let look = look(&files, ways, &Disks(books.clone()));
        let lines: Vec<_> = look
            .lines
            .iter()
            .map(|line| (line.id.as_str(), line.here, line.elsewhere.is_some()))
            .collect();
        assert_eq!(
            lines,
            [
                ("Series/three.cbz", Here::New, false),
                ("Two.CBZ", Here::New, true),
                ("a.txt", Here::New, false),
                ("one.cbz", Here::New, true),
                ("code/.git/config", Here::Refused, false),
            ],
            "what came in a folder stays in it"
        );
        let new = |line: &Line| line.here == Here::New;
        let full = |needed| {
            let free = landing::RESERVE + 10;
            Some(Failure::NoRoom { needed, free })
        };
        assert_eq!(look.problem(new), full(11));
        assert_eq!(look.problem(|line| new(line) && line.id != "one.cbz"), None);

        std::fs::remove_dir(&books).unwrap();
        let path = books.clone();
        assert_eq!(look.problem(new), Some(Failure::FolderMissing { path }));
        assert_eq!(look.problem(|line| line.id == "a.txt"), None);
    }
}
