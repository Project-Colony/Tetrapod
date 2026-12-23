//! What was exchanged with each known device: names, sizes and how it ended, never
//! a text. One file for each device, written again at each exchange.

use super::bulk::Bulk;
use super::failure::Failure;
use super::files;
use super::fingerprint::Fingerprint;
use super::state::{Count, Direction, Phase, Transfer};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// The exchanges kept for each device, the last ones.
pub const MOST: usize = 50;

/// The paths kept for one of them. With more, it cannot be sent again from here.
const MOST_PATHS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exchange {
    /// No other exchange of the device has the same.
    pub id: u64,
    pub when: SystemTime,
    pub direction: Direction,
    /// The only file or folder, or the first of them.
    pub title: String,
    pub files: Count,
    pub bytes: u64,
    pub outcome: Outcome,
    /// What was chosen here, or where it arrived: files, and the top folders.
    pub paths: Vec<AnyPath>,
    /// There were more of them.
    #[serde(default)]
    pub is_cut_short: bool,
    /// What was left here on purpose.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub without: Vec<Bulk>,
    /// The transfer it was, as long as this run lasts: one that goes on after its
    /// end is still the same exchange.
    #[serde(skip)]
    pub(super) transfer: Option<u64>,
}

/// A path as text, when it is text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AnyPath(#[serde(with = "files::any_path")] pub PathBuf);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Whole,
    /// Some of the files arrived.
    Partly,
    /// The other device wanted none, and that is no failure.
    NotNeeded,
    Refused,
    /// Stopped here.
    Cancelled,
    CancelledThere,
    Failed,
}

impl Outcome {
    fn of(transfer: &Transfer) -> Self {
        let has_part = transfer.files.done > 0;
        match &transfer.phase {
            Phase::Done if transfer.is_whole() => Self::Whole,
            _ if has_part => Self::Partly,
            Phase::Done => Self::NotNeeded,
            Phase::Stopped(Failure::Refused) => Self::Refused,
            Phase::Stopped(Failure::Cancelled) => Self::Cancelled,
            Phase::Stopped(Failure::CancelledByPeer) => Self::CancelledThere,
            _ => Self::Failed,
        }
    }
}

/// The exchanges of the known devices, the newest first.
pub struct Memory {
    folder: PathBuf,
    all: HashMap<Fingerprint, Arc<[Exchange]>>,
    /// What was cleared last, in case the user wants it back.
    cleared: Option<(Fingerprint, Arc<[Exchange]>)>,
}

impl Memory {
    pub fn open<'a>(folder: PathBuf, devices: impl Iterator<Item = &'a Fingerprint>) -> Self {
        let mut memory = Self {
            folder,
            all: HashMap::new(),
            cleared: None,
        };
        for device in devices {
            match files::load::<Vec<Exchange>>(&memory.path(device)) {
                Ok(Some(exchanges)) => {
                    memory.all.insert(device.clone(), exchanges.into());
                }
                Ok(None) => {}
                // Nothing depends on it: the next exchange starts another one.
                Err(error) => tracing::warn!("cannot read the last exchanges: {error}"),
            }
        }
        memory
    }

    fn path(&self, device: &Fingerprint) -> PathBuf {
        self.folder.join(format!("{}.json", device.as_str()))
    }

    pub fn of(&self, device: &Fingerprint) -> Arc<[Exchange]> {
        self.all.get(device).cloned().unwrap_or_default()
    }

    /// Notes a transfer that is over. `chosen` is what it was made of here.
    pub fn note(
        &mut self,
        transfer: &Transfer,
        chosen: Vec<PathBuf>,
        without: Vec<Bulk>,
        now: SystemTime,
    ) -> io::Result<()> {
        let device = &transfer.peer.fingerprint;
        let mut exchanges = self.of(device).to_vec();
        exchanges.retain(|one| one.transfer != Some(transfer.id));
        let paths = match transfer.direction {
            Direction::Sending => chosen,
            Direction::Receiving => transfer.received.clone(),
        };
        let since = now.duration_since(UNIX_EPOCH).unwrap_or_default();
        let last = exchanges.iter().map(|one| one.id).max().unwrap_or(0);
        let exchange = Exchange {
            id: (since.as_millis() as u64).max(last + 1),
            when: now,
            direction: transfer.direction,
            title: transfer.title.clone(),
            files: transfer.files,
            bytes: transfer.bytes.done,
            outcome: Outcome::of(transfer),
            is_cut_short: paths.len() > MOST_PATHS,
            paths: paths.into_iter().take(MOST_PATHS).map(AnyPath).collect(),
            without,
            transfer: Some(transfer.id),
        };
        exchanges.insert(0, exchange);
        self.keep(device.clone(), exchanges)
    }

    fn keep(&mut self, device: Fingerprint, mut exchanges: Vec<Exchange>) -> io::Result<()> {
        exchanges.truncate(MOST);
        let saved = files::save(&self.path(&device), &exchanges);
        self.all.insert(device, exchanges.into());
        saved
    }

    /// Erases what is known of one device, until [`Memory::put_back`].
    pub fn clear(&mut self, device: &Fingerprint) -> io::Result<()> {
        if let Some(exchanges) = self.all.remove(device) {
            self.cleared = Some((device.clone(), exchanges));
        }
        files::remove(&self.path(device))
    }

    pub fn put_back(&mut self) -> io::Result<()> {
        let Some((device, before)) = self.cleared.take() else {
            return Ok(());
        };
        let mut exchanges = self.of(&device).to_vec();
        exchanges.extend(before.iter().cloned());
        self.keep(device, exchanges)
    }

    /// Erases what is known of a device that the user forgets.
    pub fn forget(&mut self, device: &Fingerprint) -> io::Result<()> {
        self.all.remove(device);
        self.cleared.take_if(|(cleared, _)| cleared == device);
        files::remove(&self.path(device))
    }

    /// Erases everything, for good.
    pub fn forget_all(&mut self) -> io::Result<()> {
        self.all.clear();
        self.cleared = None;
        // Those of devices that are no longer known too.
        for path in entries(&self.folder)? {
            if path.extension().is_some_and(|end| end == "json") {
                files::remove(&path)?;
            }
        }
        Ok(())
    }
}

fn entries(folder: &Path) -> io::Result<Vec<PathBuf>> {
    match fs::read_dir(folder) {
        Ok(entries) => entries.map(|entry| Ok(entry?.path())).collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::invented::{LAPTOP, PHONE, fingerprint, received, sending};
    use std::time::Duration;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000 + seconds)
    }

    fn sent(id: u64, done: u64, phase: Phase) -> Transfer {
        Transfer {
            id,
            files: Count { done, total: 12 },
            phase,
            ..sending()
        }
    }

    #[test]
    fn the_last_exchanges_are_there_after_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("exchanges");
        let devices = [PHONE, LAPTOP].map(fingerprint);
        let open = || Memory::open(place.clone(), devices.iter());
        let mut memory = open();
        for id in 0..60 {
            let transfer = sent(id, 12, Phase::Done);
            let paths = vec![format!("/home/ada/{id}").into()];
            memory.note(&transfer, paths, Vec::new(), at(id)).unwrap();
        }
        memory
            .note(&received(), Vec::new(), Vec::new(), at(0))
            .unwrap();

        let memory = open();
        let phone = memory.of(&devices[0]);
        assert_eq!(phone.len(), MOST);
        assert_eq!(phone[0].paths[0].0, Path::new("/home/ada/59"));
        assert_eq!(phone[0].outcome, Outcome::Whole);
        let laptop = memory.of(&devices[1]);
        assert_eq!(laptop[0].direction, Direction::Receiving);
        assert_eq!(
            laptop[0].paths[0].0,
            Path::new("/home/ada/Téléchargements/photos.zip")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let details = fs::metadata(memory.path(&devices[0])).unwrap();
            assert_eq!(details.permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn a_transfer_that_goes_on_is_one_exchange() {
        let folder = tempfile::tempdir().unwrap();
        let mut memory = Memory::open(folder.path().into(), [].iter());
        let phone = fingerprint(PHONE);
        let mut note = |transfer: &Transfer, now| {
            let paths = vec!["/home/ada/Vacances".into()];
            memory.note(transfer, paths, Vec::new(), now).unwrap();
            memory.of(&phone)
        };
        let cut = sent(7, 5, Phase::Stopped(Failure::Busy));
        assert_eq!(note(&cut, at(0))[0].outcome, Outcome::Partly);
        let whole = note(&sent(7, 12, Phase::Done), at(60));
        assert_eq!((whole.len(), whole[0].outcome), (1, Outcome::Whole));
        // At the same moment, and still another one.
        let refused = sent(8, 0, Phase::Stopped(Failure::Refused));
        let both = note(&refused, at(60));
        assert_eq!((both.len(), both[0].outcome), (2, Outcome::Refused));
        assert_ne!(both[0].id, both[1].id);
        let none = note(&sent(9, 0, Phase::Done), at(61));
        assert_eq!(none[0].outcome, Outcome::NotNeeded);
    }

    #[test]
    fn what_is_cleared_is_gone_and_can_come_back() {
        let folder = tempfile::tempdir().unwrap();
        let phone = fingerprint(PHONE);
        let mut memory = Memory::open(folder.path().into(), [].iter());
        let note = |memory: &mut Memory, id| {
            let done = sent(id, 12, Phase::Done);
            memory.note(&done, Vec::new(), Vec::new(), at(id)).unwrap();
        };
        note(&mut memory, 1);
        note(&mut memory, 2);
        memory.clear(&phone).unwrap();
        assert!(memory.of(&phone).is_empty() && !memory.path(&phone).exists());
        note(&mut memory, 3);
        memory.put_back().unwrap();
        let ids = |memory: &Memory| -> Vec<_> {
            let all = memory.of(&phone);
            all.iter().map(|one| one.transfer).collect()
        };
        assert_eq!(ids(&memory), [Some(3), Some(2), Some(1)]);
        memory.put_back().unwrap();
        assert_eq!(ids(&memory).len(), 3, "once");

        memory.clear(&phone).unwrap();
        memory.forget(&phone).unwrap();
        memory.put_back().unwrap();
        assert!(memory.of(&phone).is_empty(), "a forgotten device stays so");
        note(&mut memory, 4);
        memory.forget_all().unwrap();
        assert!(entries(folder.path()).unwrap().is_empty());
    }

    #[test]
    fn a_long_list_is_cut_and_says_so() {
        let folder = tempfile::tempdir().unwrap();
        let mut memory = Memory::open(folder.path().into(), [].iter());
        let paths = (0..500).map(|number| format!("/{number}").into()).collect();
        let done = sent(1, 12, Phase::Done);
        memory.note(&done, paths, Vec::new(), at(0)).unwrap();
        let exchange = &memory.of(&fingerprint(PHONE))[0];
        assert!(exchange.is_cut_short && exchange.paths.len() == MOST_PATHS);
    }
}
