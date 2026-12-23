//! The engine itself: one task that owns everything and hears about everything
//! through channels. The rest of the work happens in tasks that report to it.
//!
//! `radar` finds devices, `outgoing` sends, `incoming` receives.

mod incoming;
mod outgoing;
mod radar;

use super::address::Address;
use super::failure::Failure;
use super::firewall::{self, FirewallHelp};
use super::identity::Identity;
use super::known::{Accept, Known, KnownDevice, put_first};
use super::network::{self, Lan};
use super::parcel::Preparing;
use super::send::{Cargo, News};
use super::state::{
    Event, FailedFile, LeftOut, Me, Peer, Phase, Reception, Search, Standing, State, Transfer,
};
use super::{Command, Fingerprint, Patience, Places, Settings, Setup, clean, landing};
use incoming::{Pending, Receiving};
use localsend::discovery::DiscoveryEvent;
use localsend::http::dto_v2::RegisterDtoV2;
use localsend::http::server::v2::ServerEventV2;
use localsend::http::server::{self, ServerConfigV2, ServerHandle};
use localsend::http::state::ClientInfo;
use localsend::model::discovery::{DeviceType, PROTOCOL_VERSION_V2, ProtocolType};
use outgoing::Sending;
use radar::Radar;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, MissedTickBehavior, interval, timeout, timeout_at};

/// How often a running transfer is looked at.
const BEAT: Duration = Duration::from_millis(200);

/// How often the network cards are looked at.
const GLANCE: Duration = Duration::from_secs(5);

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
    Arrived {
        transfer: u64,
        file: String,
        result: Result<PathBuf, Failure>,
    },
    /// The search that began as this round is over.
    SearchOver {
        round: u64,
    },
    NeighboursOver {
        round: u64,
    },
    Zone(Option<String>),
    Typed {
        typed: String,
        result: Result<Fingerprint, Failure>,
    },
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
    /// The port has to be opened again, once nothing is being received.
    reopen: bool,
    identity: Arc<Identity>,
    lans: Vec<Lan>,
    zone: Option<String>,
    known: Known,
    reception: Reception,
    listener: Option<Listener>,
    radar: Radar,
    parcel: Preparing,
    request: Option<Pending>,
    receiving: Vec<Receiving>,
    sending: Vec<Sending>,
    transfers: Vec<Transfer>,
    /// What each transfer of the list that goes out is made of, to send it
    /// again.
    cargoes: HashMap<u64, Cargo>,
    /// The tasks that tell a device its transfer is over.
    goodbyes: JoinSet<()>,
    next_id: u64,
    reached: bool,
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
    } = setup;
    let (notes, mut inbox) = mpsc::unbounded_channel();
    let mut parcel = Preparing::default();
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
    let mut hub = Hub {
        places,
        patience,
        settings,
        reopen: false,
        identity: Arc::new(identity),
        lans: network::lans(),
        zone: None,
        known,
        reception: Reception::Starting,
        listener: None,
        radar: Radar::new(others_port),
        parcel,
        request: None,
        receiving: Vec::new(),
        sending: Vec::new(),
        transfers: Vec::new(),
        cargoes: HashMap::new(),
        goodbyes: JoinSet::new(),
        next_id: 1,
        reached: false,
        trouble: None,
        notes,
        inbox,
        commands,
        state,
        events,
    };
    hub.open().await;
    hub.search().await;
    hub.live().await;
    hub.close().await;
}

impl Hub {
    async fn live(&mut self) {
        let mut beat = interval(BEAT);
        beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut glance = interval(GLANCE);
        glance.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            self.show();
            let is_busy = self.is_busy();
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
                _ = glance.tick() => self.look_at_network().await,
            }
            if self.reopen && !self.is_receiving() {
                self.reopen = false;
                self.open().await;
                self.search().await;
            }
        }
    }

    /// Whether something changes by itself, and has to be looked at.
    fn is_busy(&self) -> bool {
        self.is_receiving() || !self.sending.is_empty() || self.parcel.is_counting()
    }

    fn is_receiving(&self) -> bool {
        self.request.is_some() || !self.receiving.is_empty()
    }

    async fn obey(&mut self, command: Command) {
        match command {
            Command::Configure(settings) => {
                let before = (self.name(), self.settings.port);
                self.settings = settings;
                let closed = !matches!(self.reception, Reception::Open { .. });
                self.reopen |= before != (self.name(), self.settings.port) || closed;
            }
            // Only means something before there is an identity.
            Command::RenewIdentity => {}
            Command::Search => self.search().await,
            Command::Refresh if self.radar.search == Search::Idle => self.look_around().await,
            Command::Refresh => {}
            Command::SearchNeighbours => self.search_neighbours(),
            Command::AddAddress(typed) => self.knock(typed),
            Command::Add(paths) => self.parcel.add(&paths, &self.notes),
            Command::Remove(item) => self.parcel.remove(item),
            Command::Clear => self.parcel.clear(),
            Command::Send(to) => self.send_parcel(to),
            Command::SendAgain(id) => self.send_again(id),
            Command::SendText(to, text) => self.send_text(to, text),
            Command::Pin(id, pin) => self.pin(id, pin),
            Command::Cancel(id) => {
                self.stop_sending(id, Failure::Cancelled);
                self.stop_receiving(id, Failure::Cancelled);
            }
            Command::Dismiss(id) => self.dismiss(id),
            Command::Accept {
                request,
                always,
                folder,
            } => self.accept(request, always, folder).await,
            Command::Refuse(request) => self.refuse(request),
            Command::SetAccept(device, accept) => self.set_accept(&device, accept),
            Command::Forget(device) => {
                let forgotten = self.known.forget(&device);
                self.report(forgotten);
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
            Note::Arrived {
                transfer,
                file,
                result,
            } => self.arrived(transfer, &file, result),
            Note::SearchOver { round } => self.radar.search_over(round),
            Note::NeighboursOver { round } => self.radar.neighbours_over(round),
            Note::Zone(zone) => self.zone = zone,
            Note::Typed { typed, result } => self.typed(typed, result),
            Note::Reopen => self.reopen = true,
            Note::SearchAgain => self.search().await,
        }
    }

    fn beat(&mut self) {
        self.parcel.refresh();
        self.expire_request();
        self.watch_receiving();
        let now = std::time::Instant::now();
        let sending = self.sending.iter_mut();
        let receiving = self.receiving.iter_mut();
        let running = sending
            .map(|one| (one.id, &one.progress, &mut one.speed))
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
                    Reception::PortTaken { port }
                } else {
                    Reception::Broken {
                        detail: error.to_string(),
                    }
                }
            }
        };
    }

    /// How this computer introduces itself in its requests.
    fn introduction(&self) -> RegisterDtoV2 {
        RegisterDtoV2 {
            alias: self.name(),
            version: PROTOCOL_VERSION_V2.to_string(),
            device_model: Some(model().to_string()),
            device_type: Some(DeviceType::Desktop),
            fingerprint: self.identity.fingerprint.as_str().to_string(),
            port: match self.reception {
                Reception::Open { port } => port,
                _ => self.settings.port,
            },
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
        let Some(transfer) = self.transfer(id) else {
            return;
        };
        transfer.speed = None;
        transfer.silent = None;
        transfer.phase = match (result, transfer.failures.first()) {
            (Err(why), _) => Phase::Stopped(why),
            // Every file failed: nothing was done.
            (Ok(()), Some(first)) if transfer.files.done == 0 => Phase::Stopped(first.why.clone()),
            (Ok(()), _) => Phase::Done,
        };
        let event = Event::Finished(transfer.clone());
        self.tell(event);
        let over = self.transfers.iter().filter(|transfer| transfer.is_over());
        if over.count() > MOST_FINISHED
            && let Some(oldest) = self.transfers.iter().find(|one| one.is_over())
        {
            self.dismiss(oldest.id);
        }
    }

    /// Takes a finished transfer off the list.
    fn dismiss(&mut self, id: u64) {
        if self.transfer(id).is_some_and(|transfer| transfer.is_over()) {
            self.transfers.retain(|transfer| transfer.id != id);
            self.cargoes.remove(&id);
        }
    }

    fn standing(&self, fingerprint: &Fingerprint, name: &str) -> Standing {
        let known = self.known.get(fingerprint);
        if self.known.is_imitation(fingerprint, name) {
            return Standing::Impostor {
                known_as: known.map(|device| device.name.clone()),
            };
        }
        known.map_or(Standing::Unknown, |device| Standing::Known(device.accept))
    }

    /// Adds `peer` to the known devices, or changes how it is accepted. `None`
    /// keeps what was chosen.
    fn remember(&mut self, peer: &Peer, accept: Option<Accept>, address: Option<Address>) {
        let before = self.known.get(&peer.fingerprint);
        if before.is_some() && accept.is_none() {
            return;
        }
        let now = SystemTime::now();
        let mut addresses = self.radar.addresses(&peer.fingerprint);
        if let Some(address) = address {
            put_first(&mut addresses, address);
        }
        let remembered = self.known.remember(KnownDevice {
            fingerprint: peer.fingerprint.clone(),
            name: peer.name.clone(),
            kind: peer.kind,
            since: now,
            last_seen: now,
            addresses,
            accept: accept.unwrap_or_default(),
        });
        self.report(remembered);
    }

    fn set_accept(&mut self, device: &Fingerprint, accept: Accept) {
        if let Some(peer) = self.peer(device) {
            self.remember(&peer, Some(accept), None);
        }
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
        let usual = dirs::download_dir()
            .or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
            .unwrap_or_default();
        // The usual folder can be missing on a new account. One that was chosen
        // is not made: it may be on a disk that is not there.
        let _ = std::fs::create_dir_all(&usual);
        usual
    }

    /// Sends the state to the window, if it changed.
    fn show(&mut self) {
        let state = State {
            me: Me {
                name: self.name(),
                fingerprint: Some(self.identity.fingerprint.clone()),
                addresses: self
                    .lans
                    .iter()
                    .map(|lan| lan.address.to_string())
                    .collect(),
            },
            reception: self.reception.clone(),
            search: self.radar.search,
            devices: self.devices(),
            unencrypted: self.radar.unencrypted(),
            parcel: self.parcel.shown(),
            request: self.request.as_ref().map(Pending::shown),
            transfers: self.transfers.clone(),
            firewall: self.firewall_help(),
            reached: self.reached,
        };
        self.state.send_if_modified(|shown| {
            let changed = *shown != state;
            *shown = state;
            changed
        });
    }

    fn firewall_help(&self) -> Option<FirewallHelp> {
        let lan = self.lans.first()?;
        let zone = self.zone.as_deref()?;
        Some(firewall::help(zone, &lan.network(), self.settings.port))
    }

    /// Ends everything and says so to the other devices.
    async fn close(&mut self) {
        self.request = None;
        for id in self
            .sending
            .iter()
            .map(|sending| sending.id)
            .collect::<Vec<_>>()
        {
            self.stop_sending(id, Failure::Closed);
        }
        for id in self.receiving.iter().map(|one| one.id).collect::<Vec<_>>() {
            self.stop_receiving(id, Failure::Closed);
        }
        let end = Instant::now() + GOODBYE;
        while !self.sending.is_empty() || !self.receiving.is_empty() {
            match timeout_at(end, self.inbox.recv()).await {
                Ok(Some(note)) => self.note(note).await,
                _ => break,
            }
        }
        while let Ok(Some(_)) = timeout_at(end, self.goodbyes.join_next()).await {}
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

/// The system, shown by the other devices under the name.
fn model() -> &'static str {
    match std::env::consts::OS {
        "linux" => "Linux",
        "windows" => "Windows",
        "macos" => "macOS",
        other => other,
    }
}
