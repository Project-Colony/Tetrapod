//! What the window shows, as plain values. The engine sends a whole [`State`]
//! each time something changes; nothing in it can be used to act on the engine.

use super::bulk::{Bulk, Weight};
use super::failure::Failure;
use super::fingerprint::Fingerprint;
use super::firewall::FirewallHelp;
use super::known::Accept;
use super::link::Link;
use super::memory::Exchange;
use localsend::model::discovery::DeviceType;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub me: Me,
    pub reception: Reception,
    pub search: Search,
    /// Everything on the radar, known devices first, then in the order they
    /// were found.
    pub devices: Vec<Device>,
    /// Devices that are there but have encryption switched off. Nothing can be
    /// sent to them, and who they are cannot be checked.
    pub unencrypted: Vec<Unencrypted>,
    pub parcel: Parcel,
    /// The one request that waits for an answer: the protocol lets a single
    /// device ask at a time.
    pub request: Option<Request>,
    /// Running and finished ones, in the order they began. A finished one stays
    /// until [`super::Engine::dismiss`].
    pub transfers: Vec<Transfer>,
    /// What to type to receive files, when firewalld runs.
    pub firewall: Option<FirewallHelp>,
    /// Whether a device of the local network reached this computer on this
    /// network and this port since Tetrapod started. With a firewall and devices
    /// that answer, never being reached means that the port is probably closed.
    /// It proves nothing.
    pub reached: bool,
    /// When a known device reached this computer on this network and this port,
    /// today or another day.
    pub reached_before: Option<SystemTime>,
    /// A VPN is on.
    pub tunnel: Option<Tunnel>,
    /// How many addresses of this network were tried one by one. 0 until they
    /// were.
    pub knocked: u16,
}

impl State {
    /// A device came through on this network and this port, now or before.
    pub fn was_ever_reached(&self) -> bool {
        self.reached || self.reached_before.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tunnel {
    /// It leaves the local network alone, unless everything goes through another
    /// computer.
    Tailscale,
    Other,
}

/// This computer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Me {
    /// The name other devices see.
    pub name: String,
    pub fingerprint: Option<Fingerprint>,
    /// Where other devices can reach it. Empty without a network.
    pub addresses: Vec<String>,
}

/// Whether files can come in.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Reception {
    #[default]
    Starting,
    Open {
        port: u16,
    },
    /// Another program has the port, such as LocalSend.
    PortTaken {
        port: u16,
        /// One that nobody has.
        free: Option<u16>,
    },
    /// Nothing works until the user has answered.
    NoIdentity(Failure),
    Broken {
        detail: String,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Search {
    #[default]
    Idle,
    /// Calling out, and trying the addresses of the known devices.
    Calling,
    /// Trying so many addresses of the network.
    Neighbours(u16),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub fingerprint: Fingerprint,
    /// Clean, and never empty.
    pub name: String,
    pub kind: Kind,
    /// The brand or the system, when it says so.
    pub model: String,
    pub standing: Standing,
    /// Whether it answered during the last search or since.
    pub here: bool,
    pub last_seen: SystemTime,
    /// The address tried first, then the others.
    pub links: Vec<Link>,
    /// It answers on the local network, and not only through a VPN.
    pub near: bool,
    /// It stays on the radar when it leaves: it is known, or the user typed its
    /// address.
    pub kept: bool,
    /// The place it had on the radar.
    pub seat: Option<u8>,
    /// Where its files go, when it is not the usual folder.
    pub folder: Option<PathBuf>,
    /// A folder that it sends again goes into the one that is here.
    pub completes: bool,
    /// It was refused twice, or something at its address was, and is not heard
    /// for a while.
    pub is_silenced: bool,
    /// The last exchanges with it, the newest first.
    pub exchanges: Arc<[Exchange]>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Phone,
    Tablet,
    #[default]
    Computer,
    /// A server or a program without a window.
    Server,
}

impl Kind {
    pub(super) fn of(kind: Option<&DeviceType>, model: &str) -> Self {
        let model = model.to_lowercase();
        match kind {
            Some(DeviceType::Mobile) if model.contains("ipad") || model.contains("tab") => {
                Self::Tablet
            }
            Some(DeviceType::Mobile) => Self::Phone,
            Some(DeviceType::Headless | DeviceType::Server) => Self::Server,
            Some(DeviceType::Desktop | DeviceType::Web) | None => Self::Computer,
        }
    }
}

/// What the user has decided about a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    Known(Accept),
    Unknown,
    /// It has the name of a known device and another certificate.
    Impostor {
        /// The name it was known under until now, when it is a known one too.
        known_as: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unencrypted {
    pub name: String,
    pub kind: Kind,
    pub address: String,
    pub port: u16,
}

/// What is ready to be sent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parcel {
    pub items: Vec<Item>,
    pub fate: Fate,
    /// What stays here because the user said so. The numbers of the items are
    /// without it.
    pub without: Vec<Bulk>,
}

/// What became of a parcel. Once it is no longer ready, what is added next
/// begins another one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Fate {
    #[default]
    Ready,
    /// It waits for a device: one that is away or busy, or that was cut.
    Parked,
    /// All of it has arrived somewhere.
    Sent,
}

impl Parcel {
    pub fn files(&self) -> u64 {
        self.items.iter().map(|item| item.files).sum()
    }

    pub fn bytes(&self) -> u64 {
        self.items.iter().map(|item| item.bytes).sum()
    }

    /// The files that are not already on their way to `device`.
    pub fn files_for(&self, device: &Fingerprint) -> u64 {
        let items = self.items.iter();
        let left = items.filter(|item| !item.going_to.contains(device));
        left.map(|item| item.files).sum()
    }

    pub fn is_counting(&self) -> bool {
        self.items.iter().any(|item| item.counting)
    }

    /// How much of it is of each kind of [`Bulk`], left here or not.
    pub fn bulk(&self) -> Vec<Weight> {
        let weights = || self.items.iter().flat_map(|item| item.bulk.iter());
        let sum = |bulk| {
            let same = weights().filter(|one| one.bulk == bulk);
            same.fold(None, |sum: Option<Weight>, one| {
                let sum = sum.unwrap_or(Weight {
                    bulk,
                    files: 0,
                    bytes: 0,
                });
                Some(Weight {
                    files: sum.files + one.files,
                    bytes: sum.bytes + one.bytes,
                    bulk,
                })
            })
        };
        Bulk::ALL.into_iter().filter_map(sum).collect()
    }

    /// The keys and passwords that are in it.
    pub fn secrets(&self) -> Secrets {
        let mut all = Secrets::default();
        for item in &self.items {
            all.join(&item.secrets);
        }
        all
    }
}

/// Files that open something to whoever has them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Secrets {
    /// The names that they are sent under. The first ones.
    pub names: Vec<String>,
    pub count: u64,
}

impl Secrets {
    /// How many names are kept to be shown.
    const MOST: usize = 50;

    pub fn add(&mut self, name: &str) {
        self.count += 1;
        if self.names.len() < Self::MOST {
            self.names.push(name.to_string());
        }
    }

    fn join(&mut self, other: &Self) {
        self.count += other.count;
        let room = Self::MOST - self.names.len();
        self.names.extend(other.names.iter().take(room).cloned());
    }
}

/// A file or a folder of the parcel.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: u64,
    pub path: PathBuf,
    pub name: String,
    pub folder: bool,
    pub files: u64,
    pub bytes: u64,
    /// The two numbers above still grow.
    pub counting: bool,
    pub left_out: Arc<[LeftOut]>,
    /// The folders in it that a program can make again.
    pub bulk: Arc<[Weight]>,
    pub secrets: Secrets,
    /// The devices that get it already, now or when they can: it does not leave
    /// twice.
    pub going_to: Vec<Fingerprint>,
}

/// Something in a folder that will not be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub path: PathBuf,
    pub why: WhyLeftOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhyLeftOut {
    /// A symbolic link: its target may be anywhere.
    Link,
    Unreadable,
    /// A socket, a pipe or a device.
    Special,
    /// The protocol sends files, so a folder without any does not exist for it.
    EmptyFolder,
}

/// A device asks to send something.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub id: u64,
    pub from: Peer,
    pub standing: Standing,
    pub offer: Offer,
    pub since: SystemTime,
    /// When it is refused by itself.
    pub until: SystemTime,
    /// A stranger that can ask only because the door is open for a moment. It
    /// stays one, unless the user says otherwise.
    pub is_guest: bool,
    /// Why it is asked, for a device that usually is not.
    pub because: Option<Because>,
    /// Why the last attempt to accept did not work: the request still waits.
    pub problem: Option<Failure>,
}

/// The other side of a request or a transfer, as it was at that time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Peer {
    pub fingerprint: Fingerprint,
    pub name: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Offer {
    /// A message, whole. As it was written: it may be long and hold any
    /// character.
    Text(Arc<str>),
    Files {
        /// The new ones first, then in the order of their paths.
        files: Arc<[OfferedFile]>,
        /// Where they would go, except for those that a rule sends elsewhere.
        folder: PathBuf,
        /// What is free there now. `None` when the folder cannot be asked.
        free: Option<u64>,
        /// The folders that came from this device before, and that these files
        /// can complete.
        old: Arc<[OldFolder]>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedFile {
    /// The clean path, with `/` between the folders.
    pub name: String,
    pub bytes: u64,
    pub here: Here,
    pub odd: Option<Odd>,
    /// The folder that a rule gives it.
    pub elsewhere: Option<Arc<Path>>,
}

/// Whether an offered file is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Here {
    New,
    /// It came from the same device, and is still there as it came.
    Already,
    /// It would go into a `.git` folder, whose programs git runs.
    Refused,
}

/// Why a name deserves a second look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Odd {
    /// It starts with a dot, so file managers do not show it.
    Hidden,
    /// It was sent with characters that hide or climb, and is written without.
    Renamed,
}

/// A folder that was received before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldFolder {
    /// Its name in the offer.
    pub sent: String,
    /// Its name on the disk.
    pub name: String,
    /// The one that would be made instead.
    pub new: String,
    /// What happens unless the user chooses: the files go into it.
    pub is_usual: bool,
}

/// Why a device that comes in without a question is asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Because {
    /// More than one parcel may have.
    Large,
    /// More than it may send in 24 hours.
    Day,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Transfer {
    pub id: u64,
    pub direction: Direction,
    pub peer: Peer,
    /// The first name, or the start of the text.
    pub title: String,
    /// What was written, when it is a text that goes out.
    pub text: Option<Arc<str>>,
    /// The total is what was chosen.
    pub files: Count,
    /// Of the files that the other device takes, once it has answered.
    pub bytes: Count,
    /// Bytes per second.
    pub speed: Option<u64>,
    /// For how long nothing has moved, when it is long enough to be shown.
    pub silent: Option<Duration>,
    pub phase: Phase,
    /// The files that did not go through.
    pub failures: Vec<FailedFile>,
    /// The files of the offer that were here already, and were not taken again.
    pub known: u64,
    /// Those that never come in, because git would run them.
    pub refused: u64,
    /// Where the received files are: the folder made for them, or the one they
    /// were put in.
    pub folder: Option<PathBuf>,
    /// What was received, as it is on the disk: files and the top folders.
    pub received: Vec<PathBuf>,
    /// Files that changed after they were chosen, and left as they are now.
    pub renewed: Vec<String>,
    /// When the user is asked whether it still has to go, while it waits.
    pub kept_until: Option<SystemTime>,
    /// The number that [`super::Engine::post`] was given.
    pub ticket: Option<u64>,
    /// The device has answered since this was given to it.
    pub was_heard: bool,
    /// The keys and passwords in it that the user was not asked about yet.
    pub secrets: Secrets,
    /// Why it is not on the disk, although it should be: it is lost if Tetrapod
    /// ends before it arrives.
    pub unkept: Option<Failure>,
}

impl Transfer {
    /// One that goes out, and has not left yet.
    pub fn to(id: u64, peer: Peer, wait: Wait) -> Self {
        Self {
            id,
            direction: Direction::Sending,
            peer,
            title: String::new(),
            text: None,
            files: Count::default(),
            bytes: Count::default(),
            speed: None,
            silent: None,
            phase: Phase::Waiting(wait),
            failures: Vec::new(),
            known: 0,
            refused: 0,
            folder: None,
            received: Vec::new(),
            renewed: Vec::new(),
            kept_until: None,
            ticket: None,
            was_heard: false,
            secrets: Secrets::default(),
            unkept: None,
        }
    }

    pub fn is_over(&self) -> bool {
        matches!(self.phase, Phase::Done | Phase::Stopped(_))
    }

    /// Why it does not travel now, although it is not over.
    pub fn wait(&self) -> Option<Wait> {
        match self.phase {
            Phase::Waiting(wait) => Some(wait),
            _ => None,
        }
    }

    /// Something goes on between the two devices.
    pub fn is_running(&self) -> bool {
        !self.is_over() && self.wait().is_none()
    }

    /// It waits, and it is nowhere else than in memory.
    pub fn ends_with_us(&self) -> bool {
        self.wait().is_some() && (self.text.is_some() || self.unkept.is_some())
    }

    /// How many files the other device did not want, once it is over.
    pub fn left_there(&self) -> u64 {
        if self.phase != Phase::Done {
            return 0;
        }
        let told = self.files.done + self.failures.len() as u64;
        self.files.total.saturating_sub(told)
    }

    /// Everything that was chosen went through.
    pub fn is_whole(&self) -> bool {
        self.phase == Phase::Done && self.failures.is_empty() && self.left_there() == 0
    }

    /// Between 0 and 1.
    pub fn part_done(&self) -> f32 {
        match (&self.phase, self.bytes.total) {
            (Phase::Done, _) => 1.0,
            (_, 0) => 0.0,
            (_, total) => (self.bytes.done as f64 / total as f64).min(1.0) as f32,
        }
    }

    pub fn time_left(&self) -> Option<Duration> {
        let speed = self.speed.filter(|speed| *speed > 0)?;
        let left = self.bytes.total.saturating_sub(self.bytes.done);
        Some(Duration::from_secs(left.div_ceil(speed)))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Count {
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Sending,
    Receiving,
}

/// Why a parcel does not travel now. It leaves by itself, except for the last two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// Two others travel already, or one to the same device.
    Turn,
    /// The device is not there.
    Away,
    /// It was cut on its way. What has arrived does not leave again.
    Cut,
    /// The device receives something else.
    Busy,
    /// The device still waits for the rest of something that was cut, and takes
    /// nothing else until its user closes that.
    Stuck,
    /// The device no longer listens to this computer, after wrong PINs.
    Blocked,
    /// It has waited for a week: the user is asked.
    Outdated,
    /// There are keys or passwords in it: the user is asked before anybody else.
    Secrets,
}

impl Wait {
    /// The user has to say something first.
    pub fn is_question(self) -> bool {
        matches!(self, Self::Outdated | Self::Secrets)
    }

    /// The device is there and does not want it now.
    pub fn is_refusal(self) -> bool {
        matches!(self, Self::Busy | Self::Stuck | Self::Blocked)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Waiting(Wait),
    /// Reading what has to be sent.
    Preparing,
    /// The other user is asked.
    Asking,
    /// The other device wants its PIN. `wrong` after a bad one, and `left` more
    /// tries.
    Pin {
        wrong: bool,
        left: u8,
    },
    Moving,
    /// Over, even if some files failed.
    Done,
    Stopped(Failure),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedFile {
    pub name: String,
    pub why: Failure,
}

/// Something that happened once, for a notification or a card.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The user is asked; [`State::request`] has the same.
    Asked(Request),
    /// The request is over without an answer from here: the sender gave up.
    Withdrawn(Peer),
    /// Nobody answered in time, so it was refused to let other devices in.
    Missed(Request),
    /// It was refused twice in a row: it is not heard for 10 minutes.
    Silenced(Peer),
    /// A known device offered files that are all here already.
    NothingNew { peer: Peer, count: usize },
    /// A request that was refused without a question.
    TurnedAway { peer: Peer, why: Failure },
    /// A transfer has begun without a question: the device is trusted, or it
    /// `goes_on` with what the user had accepted.
    AcceptedAlone { transfer: Transfer, goes_on: bool },
    /// A transfer is over, well or not.
    Finished(Transfer),
    /// A parcel has waited for a week: does it still have to go?
    Outdated(Transfer),
    /// A text that the user, or an earlier choice, accepted.
    Text { from: Peer, text: Arc<str> },
    /// Something chosen could not be added to the parcel.
    NotAdded { path: PathBuf, why: Failure },
    /// An address typed by hand gave this device. One with the name of another
    /// is shown and not kept.
    Added { peer: Peer, standing: Standing },
    /// An address typed by hand gave nothing.
    NotFound { address: String, why: Failure },
    /// Something went wrong on this side, outside a transfer.
    Trouble(Failure),
    /// The report that was asked for.
    Report(Arc<str>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tablet_is_told_from_a_phone_by_its_model() {
        let kind = |kind, model| Kind::of(Some(&kind), model);
        assert_eq!(kind(DeviceType::Mobile, "iPad"), Kind::Tablet);
        assert_eq!(kind(DeviceType::Mobile, "Galaxy Tab S9"), Kind::Tablet);
        assert_eq!(kind(DeviceType::Mobile, "Samsung"), Kind::Phone);
        assert_eq!(kind(DeviceType::Desktop, "Windows"), Kind::Computer);
        assert_eq!(kind(DeviceType::Headless, ""), Kind::Server);
        assert_eq!(Kind::of(None, ""), Kind::Computer);
    }

    #[test]
    fn progress_ends_at_one_and_never_divides_by_zero() {
        let peer = Peer {
            fingerprint: Fingerprint::parse(&"A".repeat(64)).unwrap(),
            name: "Phone".into(),
            kind: Kind::Phone,
        };
        let mut transfer = Transfer {
            speed: Some(0),
            phase: Phase::Moving,
            ..Transfer::to(1, peer, Wait::Turn)
        };
        assert_eq!((transfer.part_done(), transfer.time_left()), (0.0, None));
        transfer.bytes = Count {
            done: 50,
            total: 200,
        };
        transfer.speed = Some(100);
        assert_eq!(transfer.part_done(), 0.25);
        assert_eq!(transfer.time_left(), Some(Duration::from_secs(2)));
        transfer.phase = Phase::Stopped(Failure::Cut);
        assert_eq!(transfer.part_done(), 0.25, "the ring keeps its value");
        transfer.phase = Phase::Done;
        assert_eq!(transfer.part_done(), 1.0);
    }
}
