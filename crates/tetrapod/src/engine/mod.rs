//! Everything Tetrapod does without a window: finding devices, sending,
//! receiving, and knowing whom to trust.
//!
//! [`Engine::start`] runs it on a thread of its own. The window calls the
//! methods of [`Engine`], which return at once, and reads [`Updates`]: a whole
//! [`State`] each time something changes, and an [`Event`] for what happens
//! once. The network protocol is LocalSend's own core, in the crate
//! `tetrapod-localsend`; nothing here speaks it by hand.

pub mod address;
mod admit;
mod begun;
pub mod bulk;
pub mod cause;
pub mod clean;
pub mod computer;
mod diary;
pub mod failure;
mod files;
pub mod fingerprint;
pub mod firewall;
mod folder;
mod hub;
mod identity;
#[cfg(test)]
pub mod invented;
mod journal;
pub mod known;
mod landing;
mod ledger;
pub mod link;
mod made;
mod manifest;
pub mod memory;
mod names;
pub mod network;
mod offer;
pub mod outbox;
mod parcel;
mod pasted;
mod progress;
mod quiet;
mod receive;
mod report;
mod rest;
mod secrets;
mod send;
pub mod settings;
mod shelf;
mod sleep;
pub mod state;
mod stop;
pub mod weblink;

pub use failure::Failure;
pub use fingerprint::Fingerprint;
pub use known::Accept;
pub use landing::RESERVE;
pub use rest::at_rest;
pub use send::LONGEST_MESSAGE;
pub use settings::{Door, Rule, Settings, USUAL_PORT};
pub use shelf::TakeUp;
pub use state::{Event, State};

use bulk::Bulk;
use computer::Computer;
use futures_util::Stream;
use outbox::Rhythm;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::sync::{mpsc, watch};

/// Tetrapod's own files.
#[derive(Debug, Clone)]
pub struct Places {
    folder: PathBuf,
}

impl Places {
    /// All of them in `folder`, the data folder of the program.
    pub fn inside(folder: &Path) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    fn identity(&self) -> PathBuf {
        self.folder.join("identity.json")
    }

    fn known(&self) -> PathBuf {
        self.folder.join("known.json")
    }

    /// The rules of the firewall whose commands were copied.
    fn copied(&self) -> PathBuf {
        self.folder.join("firewall.json")
    }

    /// The parcels that are not over.
    fn outbox(&self) -> PathBuf {
        self.folder.join("outbox")
    }

    /// What each device has sent, to know it again.
    fn received(&self) -> PathBuf {
        self.folder.join("received")
    }

    /// The folders that came from the devices.
    fn folders(&self) -> PathBuf {
        self.folder.join("folders.json")
    }

    /// What was exchanged with each device.
    fn exchanges(&self) -> PathBuf {
        self.folder.join("exchanges")
    }

    /// Where a pasted picture becomes a file. The old ones are removed at the
    /// start.
    pub fn pasted(&self) -> PathBuf {
        self.folder.join("pasted")
    }

    /// The hidden folders of transfers that are not over.
    fn unfinished(&self) -> PathBuf {
        self.folder.join("unfinished.json")
    }
}

/// The most files one request can have.
pub const MOST_FILES: usize = 10_000;

/// How long to wait for others. Shorter in the tests.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// Without any data, a transfer is over.
    pub silence: Duration,
    /// For the user to answer a request: until then, nobody else can ask.
    pub user: Duration,
    /// For the user of the other device to answer.
    pub other_user: Duration,
    /// Between two questions to a device whose user is asked: is it still there?
    pub alive: Duration,
    /// For devices to answer a search.
    pub search: Duration,
    /// Between two looks at the network cards.
    pub glance: Duration,
    /// For the parcels that wait.
    pub outbox: Rhythm,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            silence: Duration::from_secs(60),
            user: Duration::from_secs(180),
            other_user: Duration::from_secs(300),
            alive: Duration::from_secs(15),
            search: Duration::from_secs(5),
            glance: Duration::from_secs(5),
            outbox: Rhythm::default(),
        }
    }
}

/// What the engine needs to start.
#[derive(Debug, Clone)]
pub struct Setup {
    pub places: Places,
    pub settings: Settings,
    pub patience: Patience,
    /// The port where the other devices are looked for. The one they expect
    /// this computer on is in the settings.
    pub others_port: u16,
    pub computer: Arc<dyn Computer>,
    /// The parcels of the last run to go on with.
    pub takes_up: TakeUp,
}

impl Setup {
    pub fn new(places: Places, settings: Settings, computer: Arc<dyn Computer>) -> Self {
        Self {
            places,
            settings,
            patience: Patience::default(),
            others_port: USUAL_PORT,
            computer,
            takes_up: TakeUp::All,
        }
    }
}

/// How a request of files is accepted.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Yes {
    /// The files, by their place in the offer. `None`: all the new ones.
    pub files: Option<Vec<usize>>,
    /// Whether a folder goes into the one that the same device sent before.
    /// `None`: as [`state::OldFolder::is_usual`] says.
    pub completes: Option<bool>,
    /// Changes how the device is accepted from now on, and makes a known one of
    /// a guest. No effect on one that has the name of another.
    pub trust: Option<Accept>,
    /// The same as `completes`, for the next times.
    pub habit: Option<bool>,
}

/// Files to send, whatever the parcel holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Post {
    pub paths: Vec<PathBuf>,
    /// A number that the caller chooses, to find the transfer by.
    pub ticket: Option<u64>,
    /// They are in the outbox before anybody is asked, even for a device that is
    /// there: when the transfer is listed, [`state::Transfer::unkept`] says
    /// whether that worked.
    pub later: bool,
    /// What stays here.
    pub without: Vec<Bulk>,
    /// The user has agreed to the keys and passwords in them.
    pub with_secrets: bool,
}

/// What the window asks of the engine.
#[derive(Debug)]
#[cfg_attr(test, derive(PartialEq))]
pub(crate) enum Command {
    Configure(Settings),
    RenewIdentity,
    Search,
    Refresh,
    Watched(bool),
    Sit(Fingerprint, u8),
    Report,
    RulesCopied,
    AddAddress(String),
    Add(Vec<PathBuf>),
    Remove(u64),
    Clear,
    PutBack,
    LeaveOut(Bulk, bool),
    Send(Fingerprint),
    Post(Fingerprint, Post),
    SendAgain(u64),
    Hurry(u64),
    Keep(u64),
    LetSecretsGo(u64),
    SendText(Fingerprint, String),
    Pin(u64, String),
    Cancel(u64),
    Dismiss(u64),
    Accept(u64, Yes),
    PutRequestIn(u64, PathBuf),
    PutIn(Fingerprint, Option<PathBuf>),
    Complete(Fingerprint, bool),
    TakeAgain(Fingerprint),
    ListenAgain(Fingerprint),
    Refuse(u64),
    SetAccept(Fingerprint, Accept),
    Forget(Fingerprint),
    ClearExchanges(Fingerprint),
    PutExchangesBack,
}

/// The running engine. Dropped, it ends the transfers, tells the other devices,
/// and waits for its thread.
pub struct Engine {
    /// `None` only while it is dropped.
    commands: Option<mpsc::UnboundedSender<Command>>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn start(setup: Setup) -> io::Result<(Self, Updates)> {
        let (commands, orders) = mpsc::unbounded_channel();
        let (state, states) = watch::channel(State::default());
        let (events_tx, events) = mpsc::unbounded_channel();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("network")
            .enable_all()
            .build()?;
        let thread = std::thread::Builder::new()
            .name("engine".to_string())
            .spawn(move || {
                runtime.block_on(hub::run(setup, orders, state, events_tx));
                // A file on a disk that no longer answers must not keep the
                // program open.
                runtime.shutdown_timeout(Duration::from_secs(1));
            })?;
        let engine = Self {
            commands: Some(commands),
            thread: Some(thread),
        };
        Ok((engine, Updates { states, events }))
    }

    /// One that only writes down what it is asked, for the tests of the window.
    #[cfg(test)]
    pub(crate) fn recorded() -> (Self, mpsc::UnboundedReceiver<Command>) {
        let (commands, orders) = mpsc::unbounded_channel();
        let engine = Self {
            commands: Some(commands),
            thread: None,
        };
        (engine, orders)
    }

    /// Applies new settings. A new name or port waits for the running transfers
    /// to end.
    pub fn configure(&self, settings: Settings) {
        self.order(Command::Configure(settings));
    }

    /// Answers [`state::Reception::NoIdentity`]: makes a new certificate. Every
    /// device will see this computer as a new one.
    pub fn renew_identity(&self) {
        self.order(Command::RenewIdentity);
    }

    /// Looks for the devices because the user asks for it: calls out, tries the
    /// addresses of the known ones, then every address of the network.
    pub fn search(&self) {
        self.order(Command::Search);
    }

    /// Calls out and tries the known addresses without a word, to learn who has
    /// come and who has left.
    pub fn refresh(&self) {
        self.order(Command::Refresh);
    }

    /// Says whether someone looks at the radar. It begins with a search, which
    /// ends with every address of the network when the call may not have been
    /// enough: once an hour at most for each network, and never while nobody
    /// looks.
    pub fn watched(&self, is_watched: bool) {
        self.order(Command::Watched(is_watched));
    }

    /// Keeps the place of a device on the radar, if the device itself is kept.
    pub fn sit(&self, device: Fingerprint, seat: u8) {
        self.order(Command::Sit(device, seat));
    }

    /// Writes the report for someone who helps. Answered by [`Event::Report`].
    pub fn report(&self) {
        self.order(Command::Report);
    }

    /// The user copied the commands that open the firewall. What undoes them is
    /// shown from then on, even once the port or the network is another one.
    pub fn rules_copied(&self) {
        self.order(Command::RulesCopied);
    }

    /// Looks for a device at an address the user typed. Answered by
    /// [`Event::Added`], and the device stays on the radar from then on, or by
    /// [`Event::NotFound`].
    pub fn add_address(&self, typed: String) {
        self.order(Command::AddAddress(typed));
    }

    /// Adds files and folders to the parcel, or begins another one when it was
    /// sent.
    pub fn add(&self, paths: Vec<PathBuf>) {
        self.order(Command::Add(paths));
    }

    pub fn remove(&self, item: u64) {
        self.order(Command::Remove(item));
    }

    pub fn clear(&self) {
        self.order(Command::Clear);
    }

    /// Puts what was taken out of the parcel last, or all of it, where it was.
    pub fn put_back(&self) {
        self.order(Command::PutBack);
    }

    /// Leaves the folders of this kind here when the parcel leaves, or no longer.
    pub fn leave_out(&self, bulk: Bulk, is_left: bool) {
        self.order(Command::LeaveOut(bulk, is_left));
    }

    /// Sends the parcel as it is now, without what is on its way to this device
    /// already. It stays there, for another device. When a known device is away,
    /// it waits for it on the disk.
    pub fn send(&self, to: Fingerprint) {
        self.order(Command::Send(to));
    }

    /// Sends files that are not the parcel.
    pub fn post(&self, to: Fingerprint, post: Post) {
        self.order(Command::Post(to, post));
    }

    /// Answers [`state::Wait::Secrets`]: the user has read the names, and the
    /// parcel leaves with these files. [`Engine::cancel`] is the other answer.
    pub fn let_secrets_go(&self, transfer: u64) {
        self.order(Command::LetSecretsGo(transfer));
    }

    /// Sends what is left of a finished transfer: all of it when nothing had
    /// arrived, else the files that did not go through. It is still the same
    /// transfer.
    pub fn send_again(&self, transfer: u64) {
        self.order(Command::SendAgain(transfer));
    }

    /// Tries now to send a parcel that waits.
    pub fn hurry(&self, transfer: u64) {
        self.order(Command::Hurry(transfer));
    }

    /// Answers [`Event::Outdated`]: the parcel waits for another week.
    /// [`Engine::cancel`] is the other answer.
    pub fn keep(&self, transfer: u64) {
        self.order(Command::Keep(transfer));
    }

    /// Sends a text: a message up to [`LONGEST_MESSAGE`] bytes, a file beyond.
    /// When its device is away it waits, in memory only.
    pub fn send_text(&self, to: Fingerprint, text: String) {
        self.order(Command::SendText(to, text));
    }

    /// Answers [`state::Phase::Pin`].
    pub fn pin(&self, transfer: u64, pin: String) {
        self.order(Command::Pin(transfer, pin));
    }

    /// Ends a transfer, in either direction, or a parcel that waits.
    pub fn cancel(&self, transfer: u64) {
        self.order(Command::Cancel(transfer));
    }

    /// Takes a finished transfer off the list.
    pub fn dismiss(&self, transfer: u64) {
        self.order(Command::Dismiss(transfer));
    }

    /// Accepts a request.
    pub fn accept(&self, request: u64, yes: Yes) {
        self.order(Command::Accept(request, yes));
    }

    /// Chooses another folder for all the files of a request. The offer says what
    /// that changes.
    pub fn put_request_in(&self, request: u64, folder: PathBuf) {
        self.order(Command::PutRequestIn(request, folder));
    }

    /// Chooses where the files of a known device go from now on, `None` for the
    /// usual folder.
    pub fn put_in(&self, device: Fingerprint, folder: Option<PathBuf>) {
        self.order(Command::PutIn(device, folder));
    }

    /// Chooses whether a folder that a known device sends again goes into the one
    /// that is here. What may go there is limited, see [`landing`].
    pub fn complete(&self, device: Fingerprint, completes: bool) {
        self.order(Command::Complete(device, completes));
    }

    /// The next offer of a device, if it comes within 10 minutes, is taken whole:
    /// what is here already comes again, in a new folder.
    pub fn take_again(&self, device: Fingerprint) {
        self.order(Command::TakeAgain(device));
    }

    /// Hears a device again, before the end of its silence, whatever its
    /// certificate was when it was refused.
    pub fn listen_again(&self, device: Fingerprint) {
        self.order(Command::ListenAgain(device));
    }

    /// Refuses a request. A device that is refused twice in a row is not heard
    /// for 10 minutes, nor is a stranger that leaves twice before the answer.
    pub fn refuse(&self, request: u64) {
        self.order(Command::Refuse(request));
    }

    /// Makes a device known, or changes how it is accepted.
    pub fn set_accept(&self, device: Fingerprint, accept: Accept) {
        self.order(Command::SetAccept(device, accept));
    }

    pub fn forget(&self, device: Fingerprint) {
        self.order(Command::Forget(device));
    }

    /// Erases the last exchanges with a device.
    pub fn clear_exchanges(&self, device: Fingerprint) {
        self.order(Command::ClearExchanges(device));
    }

    /// Takes the last [`Engine::clear_exchanges`] back.
    pub fn put_exchanges_back(&self) {
        self.order(Command::PutExchangesBack);
    }

    fn order(&self, command: Command) {
        if let Some(commands) = &self.commands
            && commands.send(command).is_err()
        {
            tracing::error!("the engine has stopped");
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.commands = None;
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::error!("the engine ended badly");
        }
    }
}

/// What the engine says. [`Updates::stream`] fits `iced::Task::run`.
pub struct Updates {
    states: watch::Receiver<State>,
    events: mpsc::UnboundedReceiver<Event>,
}

#[derive(Debug, Clone)]
pub enum Update {
    /// The latest state. Those in between are skipped when the window is slow.
    State(Box<State>),
    /// Never skipped.
    Event(Box<Event>),
}

impl Updates {
    /// The next update, `None` once the engine has stopped.
    pub async fn next(&mut self) -> Option<Update> {
        tokio::select! {
            biased;
            Some(event) = self.events.recv() => Some(Update::Event(Box::new(event))),
            Ok(()) = self.states.changed() => {
                Some(Update::State(Box::new(self.states.borrow_and_update().clone())))
            }
            else => None,
        }
    }

    pub fn stream(self) -> impl Stream<Item = Update> + Send + 'static {
        futures_util::stream::unfold(self, |mut updates| async {
            Some((updates.next().await?, updates))
        })
    }
}
