//! The engine itself: one task that owns everything and hears about everything
//! through channels. The rest of the work happens in tasks that report to it.
//!
//! `radar` finds devices, `outgoing` sends, `closing` tells the devices what will
//! not be finished, `incoming` receives, `awake` keeps the computer from sleeping
//! meanwhile.

mod awake;
mod closing;
mod incoming;
mod outgoing;
mod radar;

use super::address::Address;
use super::computer::{Awake, Computer};
use super::failure::Failure;
use super::firewall::{self, FirewallHelp, Opening, Rule};
use super::identity::Identity;
use super::journal::{Journal, Step};
use super::known::{Accept, Known, KnownDevice};
use super::link::{self, Link};
use super::made::Folders;
use super::memory::Memory;
use super::network::{self, Card, CardKind};
use super::offer::Look;
use super::outbox::Outbox;
use super::parcel::{Listed, Preparing};
use super::quiet::Quiet;
use super::report::{self, Facts};
use super::send::News;
use super::shelf::Shelf;
use super::state::{
    Direction, Event, FailedFile, LeftOut, Me, Peer, Phase, Reception, Search, Standing, State,
    Transfer, Tunnel, Unencrypted,
};
use super::{
    Command, Fingerprint, Patience, Places, Settings, Setup, USUAL_PORT, begun, clean, files,
    landing, ledger, sleep,
};
use awake::Lock;
use closing::Goodbye;
use futures_util::StreamExt;
use incoming::{Pending, Receiving};
use localsend::discovery::DiscoveryEvent;
use localsend::http::dto_v2::RegisterDtoV2;
use localsend::http::server::v2::ServerEventV2;
use localsend::http::server::{self, ServerConfigV2, ServerHandle};
use localsend::http::state::ClientInfo;
use localsend::model::discovery::{DeviceType, PROTOCOL_VERSION_V2, ProtocolType};
use outgoing::Trip;
use radar::{Radar, Visit};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, TcpListener};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, MissedTickBehavior, interval, timeout, timeout_at};

/// How often a running transfer is looked at.
const BEAT: Duration = Duration::from_millis(200);

/// How often the parcels that wait are looked at.
const PULSE: Duration = Duration::from_secs(1);

/// How many ports after a taken one are tried, to offer one that is free.
const OTHER_PORTS: u16 = 20;

/// The least time between two moments the computer wakes up: two clocks can
/// tell the same one.
const ONE_WAKE: Duration = Duration::from_secs(10);

/// How long the closing program waits for its transfers to say goodbye.
const GOODBYE: Duration = Duration::from_secs(4);

/// How many finished transfers are kept when nobody dismisses them.
const MOST_FINISHED: usize = 100;

/// What the tasks tell the hub.
#[derive(Debug)]
pub enum Note {
    Counted {
        item: u64,
        folder: bool,
        result: Result<Vec<LeftOut>, Failure>,
    },
    Sending {
        id: u64,
        news: News,
    },
    /// What a parcel that waits is made of.
    Listed {
        id: u64,
        files: Vec<Listed>,
        /// The names of the keys and passwords among them.
        secrets: Vec<String>,
    },
    Awake(Option<Awake>),
    /// Whether a device heard that the rest of a transfer will not come.
    Goodbye {
        session: String,
        was_heard: bool,
    },
    /// The files of a request were compared with what is here.
    Looked {
        request: u64,
        look: Look,
    },
    Arrived {
        transfer: u64,
        file: String,
        result: Result<PathBuf, Failure>,
    },
    /// The search that began as this round is over. Of the devices without
    /// encryption that were `asked`, `plain` are still there.
    SearchOver {
        round: u64,
        asked: Vec<Address>,
        plain: Vec<Unencrypted>,
    },
    /// So many addresses were tried in each of these neighbourhoods.
    KnockingOver {
        round: u64,
        tried: Vec<(Ipv4Addr, u16)>,
        plain: Vec<Unencrypted>,
    },
    /// The answer to one question about the firewall.
    Zones {
        number: u64,
        openings: Vec<Opening>,
    },
    Typed {
        round: u64,
        typed: String,
        visit: Visit,
    },
    /// The computer slept.
    Woke,
    /// Time to look again at something that broke.
    Reopen,
    SearchAgain,
}

pub type Notes = mpsc::UnboundedSender<Note>;

/// The open port.
struct Listener {
    handle: Arc<ServerHandle>,
    /// Dropped, it closes the port.
    _stop: oneshot::Sender<()>,
    events: mpsc::Receiver<ServerEventV2>,
}

struct Hub {
    places: Places,
    patience: Patience,
    settings: Settings,
    /// The port and the search have to be opened again, once nothing is being
    /// received: after a sleep or on another network the old sockets can be deaf.
    reopen: bool,
    identity: Arc<Identity>,
    computer: Arc<dyn Computer>,
    cards: Vec<Card>,
    /// The networks of this computer, with their zone. Empty without firewalld.
    openings: Vec<Opening>,
    /// How many times that was asked.
    zones_asked: u64,
    /// What the user may have let through the firewall, on every network.
    copied: Vec<Rule>,
    journal: Journal,
    /// When the clocks were last compared.
    clocks: (SystemTime, std::time::Instant),
    woke: Option<std::time::Instant>,
    known: Known,
    reception: Reception,
    listener: Option<Listener>,
    radar: Radar,
    parcel: Preparing,
    request: Option<Pending>,
    receiving: Vec<Receiving>,
    /// The folders that came from each device. The transfers note theirs.
    made: Arc<Mutex<Folders>>,
    /// The devices whose next offer is taken whole, and since when.
    again: HashMap<Fingerprint, Instant>,
    /// Those who are not heard for a while.
    quiet: Quiet,
    memory: Memory,
    transfers: Vec<Transfer>,
    /// The other half of each transfer of the list that goes out.
    trips: Vec<Trip>,
    /// When each of them leaves.
    outbox: Outbox,
    shelf: Shelf,
    unclosed: Vec<Goodbye>,
    lock: Lock,
    /// The tasks that tell a device its transfer is over.
    goodbyes: JoinSet<()>,
    next_id: u64,
    /// The port a device of the local network came to since this network is
    /// there: a firewall can let that one in and no other.
    reached: Option<u16>,
    /// The last thing that could not be written, until it can.
    trouble: Option<Failure>,
    notes: Notes,
    inbox: mpsc::UnboundedReceiver<Note>,
    commands: mpsc::UnboundedReceiver<Command>,
    state: watch::Sender<State>,
    events: mpsc::UnboundedSender<Event>,
}

/// Runs until the window lets go of its end of `commands`.
pub async fn run(
    setup: Setup,
    mut commands: mpsc::UnboundedReceiver<Command>,
    state: watch::Sender<State>,
    events: mpsc::UnboundedSender<Event>,
) {
    let Setup {
        places,
        mut settings,
        patience,
        others_port,
        computer,
        takes_up,
    } = setup;
    let (notes, mut inbox) = mpsc::unbounded_channel();
    let mut parcel = Preparing::default();
    let mut watched = false;
    let path = places.identity();
    let mut identity = Identity::open(&path);
    let identity = loop {
        let why = match identity {
            Ok(identity) => break identity,
            Err(why) => why,
        };
        tracing::error!("no identity: {why:?}");
        state.send_modify(|state| state.reception = Reception::NoIdentity(why.clone()));
        // Nothing can be sent until the user has answered, but what is given
        // meanwhile is kept.
        identity = loop {
            tokio::select! {
                command = commands.recv() => match command {
                    None => return,
                    Some(Command::RenewIdentity) => break Identity::renew(&path),
                    Some(Command::Configure(new)) => settings = new,
                    Some(Command::Add(paths)) => parcel.add(&paths, &notes),
                    Some(Command::Remove(item)) => parcel.remove(item),
                    Some(Command::Clear) => parcel.clear(),
                    Some(Command::AddAddress(typed)) => {
                        let address = clean::name(&typed);
                        let why = why.clone();
                        let _ = events.send(Event::NotFound { address, why });
                    }
                    Some(Command::Report) => {
                        let text = report::write(&Facts {
                            state: &state.borrow(),
                            cards: &computer.cards(),
                            settings: &settings,
                            zones: Vec::new(),
                            multicast: false,
                            journal: &Journal::default(),
                            now: SystemTime::now(),
                        });
                        let _ = events.send(Event::Report(text.into()));
                    }
                    Some(Command::Watched(is_watched)) => watched = is_watched,
                    Some(_) => {}
                },
                Some(note) = inbox.recv() => {
                    if let Note::Counted { item, folder, result } = note
                        && let Some((path, why)) = parcel.counted(item, folder, result)
                    {
                        let _ = events.send(Event::NotAdded { path, why });
                    }
                }
            }
            state.send_modify(|state| state.parcel = parcel.shown());
        };
    };

    landing::sweep(&places.unfinished());
    let (known, damaged) = Known::open(places.known());
    if let Some(why) = damaged {
        let _ = events.send(Event::Trouble(why));
    }
    let copied = files::load(&places.copied()).unwrap_or_else(|error| {
        tracing::warn!("cannot read the rules that were copied: {error}");
        None
    });
    let made = Folders::open(places.folders());
    let devices = known.all().iter().map(|device| &device.fingerprint);
    let memory = Memory::open(places.exchanges(), devices);
    let mut hub = Hub {
        shelf: Shelf::new(places.outbox()),
        outbox: Outbox::new(patience.outbox),
        places,
        patience,
        settings,
        reopen: false,
        identity: Arc::new(identity),
        cards: computer.cards(),
        computer,
        openings: Vec::new(),
        zones_asked: 0,
        copied: copied.unwrap_or_default(),
        journal: Journal::default(),
        clocks: (SystemTime::now(), std::time::Instant::now()),
        woke: None,
        known,
        reception: Reception::Starting,
        listener: None,
        radar: Radar::new(others_port, watched),
        parcel,
        request: None,
        receiving: Vec::new(),
        made: Arc::new(Mutex::new(made)),
        again: HashMap::new(),
        quiet: Quiet::default(),
        memory,
        transfers: Vec::new(),
        trips: Vec::new(),
        unclosed: Vec::new(),
        lock: Lock::default(),
        goodbyes: JoinSet::new(),
        next_id: 1,
        reached: None,
        trouble: None,
        notes,
        inbox,
        commands,
        state,
        events,
    };
    hub.read_shelf(&takes_up);
    let sleeping = hub.listen_to_sleep();
    hub.open().await;
    hub.search(false).await;
    hub.live().await;
    sleeping.abort();
    hub.close().await;
}

impl Hub {
    async fn live(&mut self) {
        let mut beat = interval(BEAT);
        beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut glance = interval(self.patience.glance);
        glance.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut pulse = interval(PULSE.min(self.patience.outbox.ask));
        pulse.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            self.step();
            self.mind_sleep();
            // Thousands of small files say something each. The window needs only
            // what came of all of them.
            if self.inbox.is_empty() {
                self.show();
            }
            let is_busy = self.is_busy();
            let is_waiting = self.outbox.is_waiting();
            tokio::select! {
                command = self.commands.recv() => match command {
                    Some(command) => self.obey(command).await,
                    None => return,
                },
                Some(note) = self.inbox.recv() => self.note(note).await,
                Some(event) = heard(&mut self.listener) => self.server_said(event).await,
                Some(event) = self.radar.event() => self.radar_said(event),
                Some(_) = self.goodbyes.join_next() => {}
                _ = beat.tick(), if is_busy => self.beat(),
                // The time is all that the parcels that wait look at.
                _ = pulse.tick(), if is_waiting => {}
                _ = glance.tick() => self.glance().await,
            }
            if self.reopen && !self.is_receiving() {
                self.reopen = false;
                self.open().await;
                self.search(false).await;
            }
        }
    }

    /// Whether something changes by itself, and has to be looked at.
    fn is_busy(&self) -> bool {
        let is_sending = self.trips.iter().any(|trip| trip.running.is_some());
        self.is_receiving() || is_sending || self.parcel.is_counting()
    }

    fn is_receiving(&self) -> bool {
        self.request.is_some() || !self.receiving.is_empty()
    }

    async fn obey(&mut self, command: Command) {
        match command {
            Command::Configure(settings) => {
                let before = (self.name(), self.settings.port);
                let forgets = self.settings.remembers && !settings.remembers;
                self.settings = settings;
                if forgets {
                    let forgotten = self.memory.forget_all();
                    self.report_exchanges(forgotten);
                }
                let closed = !matches!(self.reception, Reception::Open { .. });
                self.reopen |= before != (self.name(), self.settings.port) || closed;
            }
            // Only means something before there is an identity.
            Command::RenewIdentity => {}
            Command::Search => self.search(true).await,
            Command::Refresh if self.radar.search == Search::Idle => self.look_around().await,
            Command::Refresh => {}
            Command::Watched(is_watched) => {
                self.radar.watched = is_watched;
                // One that runs already sees that someone looks now.
                if is_watched && self.radar.search == Search::Idle {
                    self.search(false).await;
                }
            }
            Command::Sit(device, seat) => {
                let sat = self.known.sit(&device, seat);
                self.report(sat);
            }
            Command::Report => self.write_report(),
            Command::RulesCopied => self.rules_copied(),
            Command::AddAddress(typed) => self.look_at(typed),
            Command::Add(paths) => self.parcel.add(&paths, &self.notes),
            Command::Remove(item) => self.parcel.remove(item),
            Command::Clear => self.parcel.clear(),
            Command::PutBack => self.parcel.put_back(),
            Command::LeaveOut(bulk, is_left) => self.parcel.leave_out(bulk, is_left),
            Command::Send(to) => self.send_parcel(to),
            Command::Post(to, post) => self.post(to, post),
            Command::SendAgain(id) => self.send_again(id),
            Command::Hurry(id) => self.hurry(id),
            Command::Keep(id) => self.keep_waiting(id),
            Command::LetSecretsGo(id) => self.let_secrets_go(id),
            Command::SendText(to, text) => self.send_text(to, text),
            Command::Pin(id, pin) => self.pin(id, pin),
            Command::Cancel(id) => {
                self.stop_sending(id, Failure::Cancelled);
                self.stop_receiving(id, Failure::Cancelled);
            }
            Command::Dismiss(id) => self.dismiss(id),
            Command::Accept(request, yes) => self.accept(request, yes),
            Command::PutRequestIn(request, folder) => self.put_request_in(request, folder),
            Command::PutIn(device, folder) => {
                let put = self.known.put_in(&device, folder);
                self.report(put);
            }
            Command::Complete(device, completes) => {
                let changed = self.known.complete(&device, completes);
                self.report(changed);
            }
            Command::TakeAgain(device) => {
                self.again.insert(device, Instant::now());
            }
            Command::ListenAgain(device) => self.listen_again(&device),
            Command::Refuse(request) => self.refuse(request),
            Command::SetAccept(device, accept) => self.set_accept(&device, accept),
            Command::Forget(device) => {
                self.forget_waiting(&device);
                self.all_closed_at(&device);
                let forgotten = self.known.forget(&device);
                self.report(forgotten);
                self.forget_received(&device);
                let forgotten = self.memory.forget(&device);
                self.report_exchanges(forgotten);
            }
            Command::ClearExchanges(device) => {
                let cleared = self.memory.clear(&device);
                self.report_exchanges(cleared);
            }
            Command::PutExchangesBack => {
                let kept = self.memory.put_back();
                self.report_exchanges(kept);
            }
        }
    }

    async fn note(&mut self, note: Note) {
        match note {
            Note::Counted {
                item,
                folder,
                result,
            } => {
                if let Some((path, why)) = self.parcel.counted(item, folder, result) {
                    self.tell(Event::NotAdded { path, why });
                }
            }
            Note::Sending { id, news } => self.sending_news(id, news),
            Note::Listed { id, files, secrets } => self.listed(id, files, secrets),
            Note::Awake(lock) => self.awake(lock),
            Note::Goodbye { session, was_heard } => self.goodbye_said(&session, was_heard),
            Note::Looked { request, look } => self.looked(request, look),
            Note::Arrived {
                transfer,
                file,
                result,
            } => self.arrived(transfer, &file, result),
            Note::SearchOver {
                round,
                asked,
                plain,
            } => self.search_over(round, &asked, plain),
            Note::KnockingOver {
                round,
                tried,
                plain,
            } => self.knocking_over(round, tried, plain),
            // An older answer can come later, about the network before.
            Note::Zones { number, openings } => {
                if number == self.zones_asked {
                    self.openings = openings;
                }
            }
            Note::Typed {
                round,
                typed,
                visit,
            } => self.typed(round, typed, visit),
            Note::Woke => self.woke().await,
            Note::Reopen => self.reopen = true,
            Note::SearchAgain => self.search(false).await,
        }
    }

    fn beat(&mut self) {
        self.parcel.refresh();
        self.expire_request();
        self.watch_receiving();
        let now = std::time::Instant::now();
        let sending = self.trips.iter_mut();
        let sending = sending.filter_map(|trip| Some((trip.id, trip.running.as_mut()?)));
        let receiving = self.receiving.iter_mut();
        let running = sending
            .map(|(id, one)| (id, &one.progress, &mut one.speed))
            .chain(receiving.map(|one| (one.id, &one.progress, &mut one.speed)));
        for (id, progress, speed) in running {
            let mut transfers = self.transfers.iter_mut();
            let Some(transfer) = transfers.find(|transfer| transfer.id == id) else {
                continue;
            };
            transfer.bytes.done = progress.bytes();
            if transfer.phase == Phase::Moving {
                speed.sample(now, transfer.bytes.done);
                transfer.speed = speed.value();
                // In whole seconds, so that the window is not told each time.
                let silence = Duration::from_secs(progress.silence().as_secs());
                transfer.silent = (silence >= Duration::from_secs(5)).then_some(silence);
            }
        }
    }

    /// Tells the hub when the computer wakes up.
    fn listen_to_sleep(&self) -> tokio::task::JoinHandle<()> {
        let (computer, notes) = (self.computer.clone(), self.notes.clone());
        tokio::spawn(async move {
            let mut wakes = computer.wakes();
            while wakes.next().await.is_some() {
                let _ = notes.send(Note::Woke);
            }
        })
    }

    /// Looks at what can change without a word: the clocks after a sleep, the
    /// network, and the program that has the port.
    async fn glance(&mut self) {
        let now = (SystemTime::now(), std::time::Instant::now());
        let (wall, steady) = std::mem::replace(&mut self.clocks, now);
        let wall = now.0.duration_since(wall).unwrap_or_default();
        if sleep::slept(wall, now.1 - steady) {
            self.woke().await;
        }

        if self.read_network() && self.is_receiving() {
            self.search(false).await;
        }
        if let Reception::PortTaken { port, .. } = self.reception
            && is_free(port)
        {
            self.reopen = true;
        }
    }

    /// Looks at the network cards. Another network makes everything start again,
    /// and forgets what was learnt about the one before.
    fn read_network(&mut self) -> bool {
        let cards = self.computer.cards();
        let lans = |cards: &[Card]| -> Vec<Card> {
            let lans = cards.iter().filter(|card| card.is_lan());
            lans.cloned().collect()
        };
        let networks = lans(&cards);
        let has_moved = networks != lans(&self.cards);
        self.cards = cards;
        if has_moved {
            tracing::info!("the network has changed");
            let networks = networks.len();
            self.journal.note(Step::NetworkChanged { networks });
            self.reached = None;
            self.reopen = true;
        }
        has_moved
    }

    async fn woke(&mut self) {
        let is_same = self.woke.is_some_and(|last| last.elapsed() < ONE_WAKE);
        if !is_same {
            tracing::info!("the computer woke up, searching again");
            self.woke = Some(std::time::Instant::now());
            self.journal.note(Step::Woke);
            self.reopen = true;
            if self.is_receiving() {
                self.search(false).await;
            }
        }
    }

    fn lans(&self) -> impl Iterator<Item = &Card> {
        self.cards.iter().filter(|card| card.is_lan())
    }

    /// The name other devices see.
    fn name(&self) -> String {
        let chosen = self.settings.name.as_deref().map(clean::name);
        chosen
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| clean::name(&gethostname::gethostname().to_string_lossy()))
    }

    /// Opens the port, again if it was open.
    async fn open(&mut self) {
        if let Some(listener) = self.listener.take() {
            let handle = listener.handle.clone();
            drop(listener);
            let _ = timeout(Duration::from_secs(2), handle.wait_stopped()).await;
        }
        let port = self.settings.port;
        let (stop, stopped) = oneshot::channel();
        // Requests come one at a time, and registrations that do not fit are
        // sent again by the devices.
        let (event_tx, events) = mpsc::channel(256);
        let started = server::start_with_port(
            port,
            Some(self.identity.for_server()),
            ClientInfo {
                alias: self.name(),
                version: PROTOCOL_VERSION_V2.to_string(),
                device_model: Some(model().to_string()),
                device_type: Some(DeviceType::Desktop),
                token: self.identity.fingerprint.as_str().to_string(),
            },
            None,
            Some(ServerConfigV2 {
                pin: None,
                verify_checksums: true,
                event_tx,
            }),
            Default::default(),
            stopped,
        )
        .await;
        self.reception = match started {
            Ok(handle) => {
                let port = handle.port();
                let usual = port == USUAL_PORT;
                self.journal.note(Step::PortOpen { usual });
                self.listener = Some(Listener {
                    handle: Arc::new(handle),
                    _stop: stop,
                    events,
                });
                Reception::Open { port }
            }
            Err(error) => {
                tracing::warn!("cannot listen on port {port}: {error:#}");
                let kind = error
                    .downcast_ref::<std::io::Error>()
                    .map(std::io::Error::kind);
                if kind == Some(std::io::ErrorKind::AddrInUse) {
                    self.journal.note(Step::PortTaken);
                    let others = port.saturating_add(1)..=port.saturating_add(OTHER_PORTS);
                    let free = others.into_iter().find(|port| is_free(*port));
                    Reception::PortTaken { port, free }
                } else {
                    self.journal.note(Step::PortClosed);
                    Reception::Broken {
                        detail: error.to_string(),
                    }
                }
            }
        };
    }

    /// The port that is open.
    fn port(&self) -> Option<u16> {
        match self.reception {
            Reception::Open { port } => Some(port),
            _ => None,
        }
    }

    /// How this computer introduces itself in its requests.
    fn introduction(&self) -> RegisterDtoV2 {
        RegisterDtoV2 {
            alias: self.name(),
            version: PROTOCOL_VERSION_V2.to_string(),
            device_model: Some(model().to_string()),
            device_type: Some(DeviceType::Desktop),
            fingerprint: self.identity.fingerprint.as_str().to_string(),
            port: self.port().unwrap_or(self.settings.port),
            protocol: ProtocolType::Https,
            download: false,
        }
    }

    fn radar_said(&mut self, event: DiscoveryEvent) {
        match event {
            DiscoveryEvent::Discovered { device } | DiscoveryEvent::Updated { device } => {
                self.met(&device.fingerprint);
            }
            DiscoveryEvent::Unreachable { .. } => {}
            DiscoveryEvent::MulticastFailed => {
                tracing::warn!("the search for devices broke, starting it again");
                self.journal.note(Step::MulticastBroke);
                self.later(Duration::from_secs(5), Note::SearchAgain);
            }
        }
    }

    fn later(&self, wait: Duration, note: Note) {
        let notes = self.notes.clone();
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            let _ = notes.send(note);
        });
    }

    fn tell(&self, event: Event) {
        let _ = self.events.send(event);
    }

    /// Says what could not be written, once: it is tried again each time a
    /// device is seen.
    fn report(&mut self, result: Result<(), Failure>) {
        let trouble = result.err();
        if let Some(why) = &trouble
            && self.trouble != trouble
        {
            tracing::warn!("cannot keep a change: {why:?}");
            self.tell(Event::Trouble(why.clone()));
        }
        self.trouble = trouble;
    }

    fn new_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn transfer(&mut self, id: u64) -> Option<&mut Transfer> {
        self.transfers.iter_mut().find(|transfer| transfer.id == id)
    }

    /// Notes that a file of `transfer` did not go through.
    fn failed(&mut self, id: u64, name: String, why: Failure) {
        if let Some(transfer) = self.transfer(id) {
            transfer.failures.push(FailedFile { name, why });
        }
    }

    /// The end of a transfer, in either direction.
    fn finish(&mut self, id: u64, result: Result<(), Failure>) {
        let Some(transfer) = self.transfers.iter_mut().find(|one| one.id == id) else {
            return;
        };
        let step = Step::TransferOver(transfer.direction, result.clone());
        self.journal.note(step);
        transfer.speed = None;
        transfer.silent = None;
        transfer.phase = match (result, transfer.failures.first()) {
            (Err(why), _) => Phase::Stopped(why),
            // Every file failed: nothing was done.
            (Ok(()), Some(first)) if transfer.files.done == 0 => Phase::Stopped(first.why.clone()),
            (Ok(()), _) => Phase::Done,
        };
        let transfer = transfer.clone();
        self.remember_exchange(&transfer);
        self.tell(Event::Finished(transfer));
        let over = self.transfers.iter().filter(|transfer| transfer.is_over());
        if over.count() > MOST_FINISHED
            && let Some(oldest) = self.transfers.iter().find(|one| one.is_over())
        {
            self.dismiss(oldest.id);
        }
    }

    /// Notes an exchange with a known device. Never a text, and nothing about a
    /// guest.
    fn remember_exchange(&mut self, transfer: &Transfer) {
        let is_known = self.known.trusted(&transfer.peer.fingerprint).is_some();
        // The rest of it leaves another day.
        let goes_on = transfer.phase == Phase::Stopped(Failure::Closed)
            && transfer.direction == Direction::Sending;
        if !self.settings.remembers || !is_known || transfer.text.is_some() || goes_on {
            return;
        }
        let (chosen, without) = self.chosen_for(transfer.id);
        let now = SystemTime::now();
        let noted = self.memory.note(transfer, chosen, without, now);
        self.report_exchanges(noted);
    }

    fn report_exchanges(&mut self, result: std::io::Result<()>) {
        let folder = self.places.exchanges();
        self.report(result.map_err(|error| Failure::storage(&folder, &error)));
    }

    /// Takes a finished transfer off the list.
    fn dismiss(&mut self, id: u64) {
        if self.transfer(id).is_some_and(|transfer| transfer.is_over()) {
            self.transfers.retain(|transfer| transfer.id != id);
            self.trips.retain(|trip| trip.id != id);
        }
    }

    fn standing(&self, fingerprint: &Fingerprint, name: &str) -> Standing {
        self.known.standing(fingerprint, name)
    }

    /// Adds `peer` to the known devices, or changes how it is accepted. `None`
    /// keeps what was chosen.
    fn remember(&mut self, peer: &Peer, accept: Option<Accept>, link: Option<Link>) {
        let before = self.known.trusted(&peer.fingerprint);
        if before.is_some() && accept.is_none() {
            return;
        }
        let mut links = self.links(&peer.fingerprint);
        if let Some(link) = link {
            link::learn(&mut links, link);
        }
        self.keep(peer, accept.unwrap_or_default(), links, false);
    }

    fn keep(&mut self, peer: &Peer, accept: Accept, mut links: Vec<Link>, typed: bool) {
        links.retain(|link| link.answered.is_some() || link.called.is_some());
        let now = SystemTime::now();
        let kept = self.known.remember(KnownDevice {
            fingerprint: peer.fingerprint.clone(),
            name: peer.name.clone(),
            kind: peer.kind,
            since: now,
            last_seen: now,
            links,
            accept,
            typed,
            seat: None,
            folder: None,
            completes: false,
            taken: Vec::new(),
        });
        self.report(kept);
    }

    fn set_accept(&mut self, device: &Fingerprint, accept: Accept) {
        if let Some(peer) = self.peer(device) {
            self.remember(&peer, Some(accept), None);
        }
    }

    /// Forgets which files and folders came from a device. They stay where they
    /// are.
    fn forget_received(&mut self, device: &Fingerprint) {
        self.again.remove(device);
        for receiving in &self.receiving {
            receiving.forget(device);
        }
        let lists = self.places.received();
        let mut made = self.made.lock().expect("no panic while it is held");
        let forgotten = files::remove(&ledger::path(&lists, device))
            .and(files::remove(&begun::path(&lists, device)))
            .and(made.forget(device));
        drop(made);
        self.report(forgotten.map_err(|error| Failure::storage(&lists, &error)));
    }

    /// What is known of a device now: from the radar, else from the list.
    fn peer(&self, fingerprint: &Fingerprint) -> Option<Peer> {
        self.radar.peer(fingerprint).or_else(|| {
            self.known.get(fingerprint).map(|device| Peer {
                fingerprint: device.fingerprint.clone(),
                name: device.name.clone(),
                kind: device.kind,
            })
        })
    }

    fn folder(&self) -> PathBuf {
        if let Some(chosen) = &self.settings.folder {
            return chosen.clone();
        }
        let usual = self.computer.downloads();
        // The usual folder can be missing on a new account. One that was chosen
        // is not made: it may be on a disk that is not there.
        let _ = std::fs::create_dir_all(&usual);
        usual
    }

    /// Sends the state to the window, if it changed.
    fn show(&mut self) {
        let state = self.shown();
        self.state.send_if_modified(|shown| {
            let changed = *shown != state;
            *shown = state;
            changed
        });
    }

    fn shown(&self) -> State {
        State {
            me: Me {
                name: self.name(),
                fingerprint: Some(self.identity.fingerprint.clone()),
                addresses: self.lans().map(|lan| lan.address.to_string()).collect(),
            },
            reception: self.reception.clone(),
            search: self.radar.search,
            devices: self.devices(),
            unencrypted: self.radar.unencrypted(),
            parcel: self.shown_parcel(),
            request: self.request.as_ref().and_then(Pending::shown),
            transfers: self.transfers.clone(),
            firewall: self.firewall_help(),
            reached: self.is_reached(),
            reached_before: self.reached_before(),
            tunnel: self.tunnel(),
            knocked: self.knocked(),
        }
    }

    /// The VPN that is on. The one that can be in the way, when there are two.
    fn tunnel(&self) -> Option<Tunnel> {
        let tunnels = self.cards.iter();
        let tunnels = tunnels.filter(|card| card.kind == CardKind::Tunnel);
        let kinds = tunnels.map(|card| match card.name.starts_with("tailscale") {
            true => Tunnel::Tailscale,
            false => Tunnel::Other,
        });
        kinds.max_by_key(|kind| *kind == Tunnel::Other)
    }

    /// What the firewall has to let in now.
    fn rules(&self) -> Vec<Rule> {
        let port = self.port().unwrap_or(self.settings.port);
        firewall::rules(&self.openings, port, self.radar.others_port())
    }

    fn firewall_help(&self) -> Option<FirewallHelp> {
        let is_open = !self.openings.is_empty();
        is_open.then(|| firewall::help(&self.rules(), &self.copied))
    }

    fn rules_copied(&mut self) {
        let rules = self.rules();
        firewall::copy(&mut self.copied, rules);
        let path = self.places.copied();
        let saved = files::save(&path, &self.copied);
        self.report(saved.map_err(|error| Failure::storage(&path, &error)));
    }

    /// Whether something at `host` is another device of the local network.
    /// Containers and virtual machines are not, nor is what comes through a VPN:
    /// they say nothing of what the firewall does to a phone. Nor does an IPv6
    /// address, since the rules to show are for IPv4.
    fn is_near(&self, host: &str) -> bool {
        let address = host.parse::<Ipv4Addr>();
        address.is_ok_and(|address| network::is_near(&self.cards, address))
    }

    /// A device came to this computer.
    fn was_reached(&mut self, from: IpAddr) {
        if self.is_near(&from.to_string()) && self.reached != self.port() {
            self.reached = self.port();
            self.journal.note(Step::Reached);
        }
    }

    /// Whether a device came to the port that is open now.
    fn is_reached(&self) -> bool {
        self.reached.is_some() && self.reached == self.port()
    }

    /// When a known device last came to this port, on one of the networks this
    /// computer is on now.
    fn reached_before(&self) -> Option<SystemTime> {
        let port = self.port()?;
        let links = self.known.all().iter().flat_map(|device| &device.links);
        links
            .filter(|link| link.called_port == Some(port) && self.is_near(&link.address.host))
            .filter_map(|link| link.called)
            .max()
    }

    fn write_report(&self) {
        let text = report::write(&Facts {
            state: &self.shown(),
            cards: &self.cards,
            settings: &self.settings,
            zones: self.openings.iter().map(|one| &*one.zone).collect(),
            multicast: self.radar.has_multicast(),
            journal: &self.journal,
            now: SystemTime::now(),
        });
        self.tell(Event::Report(text.into()));
    }

    /// Ends everything and says so to the other devices.
    async fn close(&mut self) {
        self.request = None;
        let running = self.trips.iter().filter(|trip| trip.running.is_some());
        for id in running.map(|trip| trip.id).collect::<Vec<_>>() {
            self.stop_sending(id, Failure::Closed);
        }
        for id in self.receiving.iter().map(|one| one.id).collect::<Vec<_>>() {
            self.stop_receiving(id, Failure::Closed);
        }
        let end = Instant::now() + GOODBYE;
        while self.trips.iter().any(|trip| trip.running.is_some()) || !self.receiving.is_empty() {
            match timeout_at(end, self.inbox.recv()).await {
                Ok(Some(note)) => self.note(note).await,
                _ => break,
            }
        }
        while let Ok(Some(_)) = timeout_at(end, self.goodbyes.join_next()).await {}
        while let Ok(note) = self.inbox.try_recv() {
            if let Note::Goodbye { session, was_heard } = note {
                self.goodbye_said(&session, was_heard);
            }
        }
        if let Some(listener) = self.listener.take() {
            let handle = listener.handle.clone();
            drop(listener);
            let _ = timeout(Duration::from_secs(1), handle.wait_stopped()).await;
        }
    }
}

async fn heard(listener: &mut Option<Listener>) -> Option<ServerEventV2> {
    match listener {
        Some(listener) => listener.events.recv().await,
        None => std::future::pending().await,
    }
}

/// Whether nobody listens on a port of this computer.
fn is_free(port: u16) -> bool {
    TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).is_ok()
}

/// The system, shown by the other devices under the name.
fn model() -> &'static str {
    match std::env::consts::OS {
        "linux" => "Linux",
        "windows" => "Windows",
        "macos" => "macOS",
        other => other,
    }
}
