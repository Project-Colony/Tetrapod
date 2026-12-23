//! Finding the other devices, in stages: the call over multicast with the
//! addresses that are known, then every address of the network. And an address
//! typed by hand.
//!
//! The core has these stages too, in `discover_staged`. It cannot say which one
//! runs, wait for someone to look, or hear of a device without encryption, so
//! they are put together here from its parts.

use super::{Hub, Note};
use crate::engine::address::Address;
use crate::engine::fingerprint::Fingerprint;
use crate::engine::firewall::Opening;
use crate::engine::journal::Step;
use crate::engine::known::Accept;
use crate::engine::link::{self, Link};
use crate::engine::network::Card;
use crate::engine::state::{Device, Event, Kind, Peer, Reception, Search, Standing, Unencrypted};
use crate::engine::{Failure, clean};
use futures_util::{StreamExt, stream};
use localsend::discovery::{
    self, ChannelState, DeviceChannel, DeviceLogEvent, DiscoveredDevice, DiscoveryConfig,
    DiscoveryEvent, DiscoveryHandle, HttpChannel, Outbound, StatefulDevice,
};
use localsend::http::client::LsHttpClientV2;
use localsend::http::dto_v2::RegisterDtoV2;
use localsend::http::server::PeerIp;
use localsend::model::discovery::ProtocolType;
use localsend::multicast::{DEFAULT_MULTICAST_GROUP, DEFAULT_MULTICAST_GROUP_V6, MulticastDevice};
use localsend::util::interface::InterfaceFilter;
use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep, sleep_until, timeout};

/// For one device to answer. A phone that wakes up takes longer than the half
/// second LocalSend allows.
const ANSWER: Duration = Duration::from_secs(1);

/// Between two questions to a device that did not answer the first.
const PAUSE: Duration = Duration::from_secs(1);

/// How often an address typed by hand is tried. A tunnel such as Tailscale
/// loses the first packets while it opens.
const TRIES: usize = 3;

/// How many addresses are tried at once.
const AT_ONCE: usize = 50;

pub(super) struct Radar {
    /// The port where the other devices are looked for.
    others_port: u16,
    pub(super) search: Search,
    /// Which search is running: the end of an older one means nothing.
    round: u64,
    /// The user asked for it.
    by_hand: bool,
    /// Someone looks at the radar.
    pub(super) watched: bool,
    /// How many addresses of this network were tried, 0 until they were.
    pub(super) knocked: u16,
    running: Option<Running>,
    /// What the search before this one had found. Shown until this one is over,
    /// so that the devices do not blink.
    before: Vec<Seen>,
    /// The devices without encryption that were found by their address.
    plain: Vec<Unencrypted>,
    /// The ways to each device, for as long as Tetrapod runs: the core forgets
    /// them with each search.
    links: HashMap<Fingerprint, Vec<Link>>,
}

struct Running {
    handle: Arc<DiscoveryHandle>,
    /// Dropped, it ends the search and closes its sockets.
    _stop: oneshot::Sender<()>,
    events: mpsc::Receiver<DiscoveryEvent>,
    /// The known addresses it tries, and since when.
    asked: Vec<(Fingerprint, Address)>,
    since: SystemTime,
}

/// Who is at an address.
#[derive(Debug)]
pub enum Visit {
    Device(Fingerprint),
    /// It speaks without encryption.
    Plain(Unencrypted),
    Nobody(Failure),
}

/// A device whose certificate was seen.
#[derive(Clone)]
struct Seen {
    peer: Peer,
    model: String,
    here: bool,
    last_seen: SystemTime,
    /// The one to try first, then the others.
    links: Vec<Link>,
}

impl Seen {
    /// `Err` for a device that cannot be reached with encryption: who it is
    /// was never proven.
    fn of(device: &StatefulDevice) -> Result<Self, Option<Unencrypted>> {
        let model = clean::name(device.device.device_model.as_deref().unwrap_or_default());
        let kind = Kind::of(device.device.device_type.as_ref(), &model);
        let name = clean::name(&device.device.alias);
        let channels: Vec<(&HttpChannel, ChannelState)> = device
            .get_ranked_channels()
            .into_iter()
            .filter_map(|channel| Some((channel.http()?, device.channels[channel])))
            .collect();
        let encrypted: Vec<_> = channels
            .iter()
            .filter(|(channel, _)| channel.protocol == ProtocolType::Https)
            .collect();
        let fingerprint = Fingerprint::parse(&device.device.fingerprint);
        let (Some((_, best)), Some(fingerprint)) = (encrypted.first(), fingerprint) else {
            return Err(channels.first().map(|(channel, _)| Unencrypted {
                name: if name.is_empty() {
                    channel.host.clone()
                } else {
                    name
                },
                kind,
                address: channel.host.clone(),
                port: channel.port,
            }));
        };
        let last_seen = device
            .logs
            .iter()
            .filter(|log| {
                matches!(
                    log.event,
                    DeviceLogEvent::Outbound { .. } | DeviceLogEvent::Inbound { .. }
                )
            })
            .map(|log| log.timestamp)
            .max()
            .unwrap_or(SystemTime::UNIX_EPOCH);
        Ok(Self {
            peer: peer(fingerprint, name, kind),
            model,
            here: !matches!(best.outbound, Outbound::Failed(_)),
            last_seen,
            links: encrypted
                .iter()
                .map(|(channel, state)| {
                    let (answered, failed) = match state.outbound {
                        Outbound::Reachable(when) => (Some(when), None),
                        Outbound::Failed(when) => (None, Some(when)),
                        Outbound::Untested => (None, None),
                    };
                    Link {
                        address: Address {
                            host: channel.host.clone(),
                            port: channel.port,
                        },
                        answered,
                        called: state.inbound,
                        failed,
                    }
                })
                .collect(),
        })
    }
}

/// A device without a usable name is called by its code.
fn peer(fingerprint: Fingerprint, name: String, kind: Kind) -> Peer {
    Peer {
        name: if name.is_empty() {
            fingerprint.code().to_string()
        } else {
            name
        },
        fingerprint,
        kind,
    }
}

impl Radar {
    pub(super) fn new(others_port: u16, watched: bool) -> Self {
        Self {
            others_port,
            search: Search::Idle,
            round: 0,
            by_hand: false,
            watched,
            knocked: 0,
            running: None,
            before: Vec::new(),
            plain: Vec::new(),
            links: HashMap::new(),
        }
    }

    pub(super) fn others_port(&self) -> u16 {
        self.others_port
    }

    pub(super) fn has_multicast(&self) -> bool {
        let running = self.running.as_ref();
        running.is_some_and(|running| running.handle.multicast_error().is_none())
    }

    /// The next thing it has to say. Waits for ever before the first search.
    pub(super) async fn event(&mut self) -> Option<DiscoveryEvent> {
        match &mut self.running {
            Some(running) => running.events.recv().await,
            None => std::future::pending().await,
        }
    }

    fn found(&self) -> Vec<StatefulDevice> {
        self.running
            .as_ref()
            .map(|running| running.handle.devices())
            .unwrap_or_default()
    }

    /// Every device seen by this search, and by the one before while this one
    /// runs.
    fn seen(&self) -> Vec<Seen> {
        let now: Vec<Seen> = self
            .found()
            .iter()
            .filter_map(|device| Seen::of(device).ok())
            .collect();
        let is_now = |old: &&Seen| {
            now.iter()
                .any(|seen| seen.peer.fingerprint == old.peer.fingerprint)
        };
        let old: Vec<Seen> = self
            .before
            .iter()
            .filter(|old| !is_now(old))
            .cloned()
            .collect();
        now.into_iter().chain(old).collect()
    }

    fn seen_one(&self, fingerprint: &Fingerprint) -> Option<Seen> {
        let running = self.running.as_ref()?;
        running
            .handle
            .device_by_fingerprint(fingerprint.as_str())
            .and_then(|device| Seen::of(&device).ok())
            .or_else(|| {
                let mut before = self.before.iter();
                before
                    .find(|seen| seen.peer.fingerprint == *fingerprint)
                    .cloned()
            })
    }

    pub(super) fn unencrypted(&self) -> Vec<Unencrypted> {
        let found = self.found();
        let called = found
            .iter()
            .filter_map(|device| Seen::of(device).err().flatten());
        let mut all: Vec<Unencrypted> = Vec::new();
        for device in called.chain(self.plain.iter().cloned()) {
            if !all.iter().any(|other| other.address == device.address) {
                all.push(device);
            }
        }
        all
    }

    /// Adds devices without encryption, once for each address.
    fn heard_plain(&mut self, found: Vec<Unencrypted>) {
        for device in found {
            self.plain.retain(|other| other.address != device.address);
            self.plain.push(device);
        }
    }

    /// Keeps what is known now of the ways to a device.
    fn learn(&mut self, fingerprint: &Fingerprint, links: &[Link]) {
        let known = self.links.entry(fingerprint.clone()).or_default();
        for link in links {
            link::learn(known, link.clone());
        }
    }

    /// Notes the known addresses where nobody has answered this search.
    fn note_silence(&mut self) {
        let Some(running) = &self.running else {
            return;
        };
        let since = running.since;
        for (fingerprint, address) in running.asked.clone() {
            let now = self.seen_one(&fingerprint);
            let links = now.iter().flat_map(|seen| &seen.links);
            let has_answered = links
                .filter(|link| link.address.host == address.host)
                .any(|link| link.answered >= Some(since));
            if !has_answered {
                let link = Link {
                    failed: Some(SystemTime::now()),
                    ..Link::to(address)
                };
                self.learn(&fingerprint, &[link]);
            }
        }
    }

    pub(super) fn peer(&self, fingerprint: &Fingerprint) -> Option<Peer> {
        self.seen_one(fingerprint).map(|seen| seen.peer)
    }

    pub(super) fn addresses(&self, fingerprint: &Fingerprint) -> Vec<Address> {
        self.seen_one(fingerprint)
            .map(|seen| seen.links.into_iter().map(|link| link.address).collect())
            .unwrap_or_default()
    }

    /// Notes whether a device answered during a transfer.
    pub(super) fn tried(&self, fingerprint: &Fingerprint, address: Address, answered: bool) {
        if let Some(running) = &self.running {
            let channel = DeviceChannel::Http(HttpChannel {
                host: address.host,
                port: address.port,
                protocol: ProtocolType::Https,
            });
            let result = answered.then_some(()).ok_or_else(String::new);
            running
                .handle
                .report_outbound(fingerprint.as_str(), channel, result);
        }
    }

    /// Notes a device that reached this computer, which proves who it is.
    pub(super) async fn reached_us(&self, ip: PeerIp, info: &RegisterDtoV2) {
        if let Some(running) = &self.running {
            running
                .handle
                .observe_inbound(DiscoveredDevice {
                    alias: info.alias.clone(),
                    version: info.version.clone(),
                    device_model: info.device_model.clone(),
                    device_type: info.device_type.clone(),
                    fingerprint: info.fingerprint.clone(),
                    channel: DeviceChannel::Http(HttpChannel {
                        host: ip.to_string(),
                        port: info.port,
                        protocol: info.protocol,
                    }),
                    download: info.download,
                })
                .await;
        }
    }
}

impl Hub {
    /// Calls out to every device and tries the addresses already known. The
    /// sockets are opened anew each time: after a sleep or a change of network
    /// the old ones hear nothing, and a router can have stopped sending the
    /// calls to this computer.
    pub(super) async fn search(&mut self, by_hand: bool) {
        self.radar.search = Search::Calling;
        self.radar.by_hand = by_hand;
        self.look_around().await;
        let running = self.radar.running.as_ref();
        let known = running.map_or(0, |running| running.asked.len());
        self.journal.note(Step::Searching { known, by_hand });
        if !self.radar.has_multicast() {
            self.journal.note(Step::NoMulticast);
        }
    }

    /// The search, without showing it.
    pub(super) async fn look_around(&mut self) {
        self.cards = self.computer.cards();
        self.ask_firewall();

        let mut asked: Vec<(Fingerprint, Address)> = Vec::new();
        for device in self.devices() {
            let addresses = self.addresses_of(&device.fingerprint).into_iter();
            asked.extend(addresses.map(|address| (device.fingerprint.clone(), address)));
        }
        let mut once = HashSet::new();
        let targets = asked.iter().map(|(_, address)| address.clone());
        let targets: Vec<Address> = targets
            .filter(|address| once.insert(address.clone()))
            .collect();

        // Only the answer can come to a port that is open.
        let is_open = matches!(self.reception, Reception::Open { .. });
        let me = self.introduction();
        let (stop, stopped) = oneshot::channel();
        let (event_tx, events) = mpsc::channel(256);
        let handle = discovery::start(
            DiscoveryConfig {
                group: DEFAULT_MULTICAST_GROUP,
                group_v6: Some(DEFAULT_MULTICAST_GROUP_V6),
                port: self.radar.others_port,
                interface_filter: InterfaceFilter {
                    whitelist: Some(self.lans().map(|lan| lan.address.to_string()).collect()),
                    blacklist: None,
                },
                device: MulticastDevice {
                    alias: me.alias,
                    version: me.version,
                    device_model: me.device_model,
                    device_type: me.device_type,
                    fingerprint: me.fingerprint,
                    port: me.port,
                    protocol: me.protocol,
                    download: false,
                },
                identity: self.identity.for_discovery(),
                timeout: ANSWER,
                event_tx: Some(event_tx),
            },
            stopped,
        )
        .await;
        if let Some(error) = handle.multicast_error() {
            tracing::info!("no multicast: {error:#}");
        }
        handle.set_answer_announcements(is_open);

        let handle = Arc::new(handle);
        self.radar.before = self.radar.seen();
        self.radar.running = Some(Running {
            handle: handle.clone(),
            _stop: stop,
            events,
            asked,
            since: SystemTime::now(),
        });
        self.radar.round += 1;
        let round = self.radar.round;
        let end = Instant::now() + self.patience.search;
        let plain = self.radar.plain.clone();
        let notes = self.notes.clone();
        tokio::spawn(async move {
            let call = async {
                if is_open {
                    handle.announce().await;
                }
            };
            let again = plain.into_iter().map(|device| Address {
                host: device.address,
                port: device.port,
            });
            let ((), plain, ()) = tokio::join!(
                ask(&handle, targets, end),
                visit_all(&handle, again.collect()),
                call
            );
            sleep_until(end).await;
            let _ = notes.send(Note::SearchOver { round, plain });
        });
    }

    /// Nobody else will answer the call. Every address of the network is next,
    /// when it is worth it.
    pub(super) fn search_over(&mut self, round: u64, plain: Vec<Unencrypted>) {
        if round != self.radar.round {
            return;
        }
        self.radar.plain = plain;
        self.radar.before.clear();
        self.radar.note_silence();
        if self.radar.search != Search::Calling {
            return;
        }
        self.radar.search = Search::Idle;
        let (here, plain) = self.count();
        self.journal.note(Step::SearchOver { here, plain });
        let radar = &self.radar;
        if is_worth_knocking(radar.watched, radar.by_hand, radar.knocked > 0, here > 0) {
            self.knock();
        }
    }

    pub(super) fn knocking_over(&mut self, round: u64, plain: Vec<Unencrypted>) {
        if round == self.radar.round && matches!(self.radar.search, Search::Neighbours(_)) {
            self.radar.search = Search::Idle;
            self.radar.heard_plain(plain);
            let (here, plain) = self.count();
            self.journal.note(Step::KnockingOver { here, plain });
        }
    }

    /// How many devices are here, and how many of the others are without
    /// encryption.
    fn count(&self) -> (usize, usize) {
        let devices = self.devices();
        let here = devices.iter().filter(|device| device.here).count();
        (here, self.radar.unencrypted().len())
    }

    fn ask_firewall(&self) {
        let lans: Vec<(String, String)> = self
            .lans()
            .map(|lan| (lan.name.clone(), lan.network()))
            .collect();
        let (computer, notes) = (self.computer.clone(), self.notes.clone());
        tokio::spawn(async move {
            let mut openings = Vec::new();
            for (card, network) in lans {
                if let Some(zone) = computer.zone_of(card).await {
                    openings.push(Opening { zone, network });
                }
            }
            let _ = notes.send(Note::Zones(openings));
        });
    }

    /// Tries every address of the private networks, one by one. This goes out,
    /// so it works where a firewall keeps the answers to the call from coming
    /// in.
    fn knock(&mut self) {
        let mut doors: Vec<Ipv4Addr> = self.lans().flat_map(Card::neighbours).collect();
        doors.retain(|door| !self.cards.iter().any(|card| card.address == *door));
        let mut once = HashSet::new();
        doors.retain(|door| once.insert(*door));
        let (Some(running), false) = (&self.radar.running, doors.is_empty()) else {
            return;
        };
        let handle = running.handle.clone();
        let count = u16::try_from(doors.len()).unwrap_or(u16::MAX);
        self.radar.search = Search::Neighbours(count);
        self.radar.knocked = count;
        self.journal.note(Step::Knocking { doors: doors.len() });
        let (round, port) = (self.radar.round, self.radar.others_port);
        let notes = self.notes.clone();
        tokio::spawn(async move {
            let doors = doors.into_iter().map(|door| Address {
                host: door.to_string(),
                port,
            });
            let plain = visit_all(&handle, doors.collect()).await;
            let _ = notes.send(Note::KnockingOver { round, plain });
        });
    }

    /// Looks for a device at an address typed by hand.
    pub(super) fn look_at(&mut self, typed: String) {
        let own = self.lans().next().map(|lan| lan.address);
        let address = Address::read(&typed, own, self.radar.others_port);
        let handle = self.radar.running.as_ref().map(|one| one.handle.clone());
        let notes = self.notes.clone();
        tokio::spawn(async move {
            let visit = match (address, handle) {
                (Ok(address), Some(handle)) => who_is_at(&handle, &address, TRIES).await,
                (Err(why), _) => Visit::Nobody(why),
                (_, None) => Visit::Nobody(Failure::Unreachable),
            };
            let _ = notes.send(Note::Typed { typed, visit });
        });
    }

    /// The device stays on the radar from now on, under the certificate it just
    /// showed: another one at the same address is another device.
    pub(super) fn typed(&mut self, typed: String, visit: Visit) {
        let found = match visit {
            Visit::Device(fingerprint) => self.peer(&fingerprint).ok_or(Failure::Unreachable),
            Visit::Plain(device) => {
                self.radar.heard_plain(vec![device]);
                Err(Failure::NotEncrypted)
            }
            Visit::Nobody(why) => Err(why),
        };
        self.journal.note(Step::Typed(
            found.as_ref().map(|_| ()).map_err(Clone::clone),
        ));
        let event = match found {
            Ok(peer) => {
                let is_new = self.known.get(&peer.fingerprint).is_none();
                // One that takes the name of another is only shown.
                if is_new && self.standing(&peer.fingerprint, &peer.name) == Standing::Unknown {
                    let links = self.links(&peer.fingerprint);
                    self.keep(&peer, Accept::Ask, links, true);
                }
                Event::Added(peer)
            }
            Err(why) => Event::NotFound {
                address: clean::name(&typed),
                why,
            },
        };
        self.tell(event);
    }

    /// A device answered or called: keeps what a known one says of itself.
    pub(super) fn met(&mut self, fingerprint: &str) {
        let Some(seen) =
            Fingerprint::parse(fingerprint).and_then(|known| self.radar.seen_one(&known))
        else {
            return;
        };
        self.radar.learn(&seen.peer.fingerprint, &seen.links);
        // Even one that is gone by now, or that only calls: when it did is worth
        // keeping.
        let Peer {
            fingerprint,
            name,
            kind,
        } = seen.peer;
        let kept = self
            .known
            .seen(&fingerprint, &name, kind, &seen.links, seen.last_seen);
        self.report(kept);
    }

    /// Everything on the radar: the known devices, then the others.
    pub(super) fn devices(&self) -> Vec<Device> {
        let mut seen = self.radar.seen();
        let mut devices: Vec<Device> = Vec::new();
        for known in self.known.all() {
            let at = seen
                .iter()
                .position(|seen| seen.peer.fingerprint == known.fingerprint);
            let away = || Seen {
                peer: Peer {
                    fingerprint: known.fingerprint.clone(),
                    name: known.name.clone(),
                    kind: known.kind,
                },
                model: String::new(),
                here: false,
                last_seen: known.last_seen,
                links: Vec::new(),
            };
            let seen = at.map_or_else(away, |at| seen.remove(at));
            devices.push(self.device(seen));
        }
        devices.extend(seen.into_iter().map(|seen| self.device(seen)));
        devices
    }

    fn device(&self, seen: Seen) -> Device {
        let kept = self.known.get(&seen.peer.fingerprint);
        Device {
            standing: self.standing(&seen.peer.fingerprint, &seen.peer.name),
            links: self.links(&seen.peer.fingerprint),
            kept: kept.is_some(),
            seat: kept.and_then(|device| device.seat),
            fingerprint: seen.peer.fingerprint,
            name: seen.peer.name,
            kind: seen.peer.kind,
            model: seen.model,
            here: seen.here,
            last_seen: seen.last_seen,
        }
    }

    /// Where a device may be: where it was just seen, then where it used to be.
    pub(super) fn addresses_of(&self, fingerprint: &Fingerprint) -> Vec<Address> {
        let mut addresses = self.radar.addresses(fingerprint);
        let kept = self.known.get(fingerprint).map(|device| &device.links);
        for link in kept.into_iter().flatten() {
            if !addresses.contains(&link.address) {
                addresses.push(link.address.clone());
            }
        }
        addresses
    }

    /// The ways to a device with all that is known of them, the one to try
    /// first at the start.
    pub(super) fn links(&self, fingerprint: &Fingerprint) -> Vec<Link> {
        let mut links = Vec::new();
        let kept = self.known.get(fingerprint).map(|device| &device.links);
        let learnt = self.radar.links.get(fingerprint);
        let now = self.radar.seen_one(fingerprint).map(|seen| seen.links);
        let all = kept.into_iter().chain(learnt).chain(&now);
        for link in all.flatten() {
            link::learn(&mut links, link.clone());
        }
        let order = self.radar.addresses(fingerprint);
        let rank = |link: &Link| order.iter().position(|one| one.host == link.address.host);
        links.sort_by_key(|link| rank(link).unwrap_or(usize::MAX));
        links
    }
}

/// Whether every address of the network is to be tried after the call: nobody
/// has answered it, or the user asked. A firewall can keep the answers to the
/// call out, so a device that is found does not prove that the others are.
fn is_worth_knocking(watched: bool, by_hand: bool, is_done: bool, anyone: bool) -> bool {
    watched && (by_hand || (!is_done && !anyone))
}

fn channel(address: Address) -> HttpChannel {
    HttpChannel {
        host: address.host,
        port: address.port,
        protocol: ProtocolType::Https,
    }
}

/// Asks at the known addresses, and again where nobody answered as long as the
/// search runs: a phone that wakes up misses the first question.
async fn ask(handle: &DiscoveryHandle, addresses: Vec<Address>, end: Instant) {
    let mut silent: Vec<HttpChannel> = addresses.into_iter().map(channel).collect();
    while !silent.is_empty() {
        match handle.discover_known_http_channels(silent.clone()).await {
            Ok(found) => silent.retain(|channel| {
                let answered = |device: &StatefulDevice| device.device.http() == Some(channel);
                !found.iter().any(answered)
            }),
            Err(error) => return tracing::warn!("cannot try the known addresses: {error}"),
        }
        if Instant::now() + PAUSE >= end {
            return;
        }
        sleep(PAUSE).await;
    }
}

/// Looks at each address, and gives the devices without encryption. The others
/// are on the radar already.
async fn visit_all(handle: &DiscoveryHandle, addresses: Vec<Address>) -> Vec<Unencrypted> {
    let visits = stream::iter(addresses).map(|address| async move {
        // Most addresses are nobody's: this is the cheapest way to know.
        let door = TcpStream::connect((&*address.host, address.port));
        timeout(ANSWER, door).await.ok()?.ok()?;
        match who_is_at(handle, &address, 1).await {
            Visit::Plain(device) => Some(device),
            Visit::Device(_) | Visit::Nobody(_) => None,
        }
    });
    let found = visits.buffer_unordered(AT_ONCE);
    found.filter_map(std::future::ready).collect().await
}

async fn who_is_at(handle: &DiscoveryHandle, address: &Address, tries: usize) -> Visit {
    let Address { host, port } = address;
    for _ in 0..tries {
        match handle.discover(host, *port, ProtocolType::Https).await {
            Ok(Some(found)) => {
                return match Fingerprint::parse(&found.device.fingerprint) {
                    Some(fingerprint) => Visit::Device(fingerprint),
                    None => Visit::Nobody(Failure::Unexpected { status: 200 }),
                };
            }
            Ok(None) => return Visit::Nobody(Failure::Itself),
            Err(error) if error.is_unreachable() => {}
            Err(_) => return Visit::Nobody(Failure::Unexpected { status: 0 }),
        }
    }
    // Does it speak without encryption? Only a question: nothing about this
    // computer is said.
    let plain = async {
        let client = LsHttpClientV2::try_new_without_cert().ok()?;
        client.info(ProtocolType::Http, host, *port).await.ok()
    };
    match timeout(ANSWER, plain).await {
        Ok(Some(about)) => {
            let model = clean::name(about.device_model.as_deref().unwrap_or_default());
            Visit::Plain(Unencrypted {
                name: Some(clean::name(&about.alias))
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| host.clone()),
                kind: Kind::of(about.device_type.as_ref(), &model),
                address: address.host.clone(),
                port: *port,
            })
        }
        _ => Visit::Nobody(Failure::Unreachable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_address_is_tried_only_for_someone_who_looks() {
        for (watched, by_hand, is_done, anyone, worth) in [
            (true, false, false, false, true),
            // Once for each network.
            (true, false, true, false, false),
            // The call was enough.
            (true, false, false, true, false),
            // F5.
            (true, true, true, true, true),
            // In the background.
            (false, false, false, false, false),
            (false, true, false, false, false),
        ] {
            assert_eq!(
                is_worth_knocking(watched, by_hand, is_done, anyone),
                worth,
                "watched {watched}, by hand {by_hand}, done {is_done}, anyone {anyone}"
            );
        }
    }
}
