//! Finding the other devices: the call over multicast, the addresses that are
//! known, the 254 neighbours, and an address typed by hand.

use super::{Hub, Note};
use crate::engine::address::Address;
use crate::engine::fingerprint::Fingerprint;
use crate::engine::state::{Device, Event, Kind, Peer, Reception, Search, Unencrypted};
use crate::engine::{Failure, clean, firewall};
use localsend::discovery::{
    self, DeviceChannel, DeviceLogEvent, DiscoveredDevice, DiscoveryConfig, DiscoveryEvent,
    DiscoveryHandle, HttpChannel, Outbound, StatefulDevice,
};
use localsend::http::client::LsHttpClientV2;
use localsend::http::dto_v2::RegisterDtoV2;
use localsend::http::server::PeerIp;
use localsend::model::discovery::ProtocolType;
use localsend::multicast::{DEFAULT_MULTICAST_GROUP, DEFAULT_MULTICAST_GROUP_V6, MulticastDevice};
use localsend::util::interface::InterfaceFilter;
use std::collections::HashSet;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until, timeout};

/// For one device to answer. A phone that wakes up takes longer than the half
/// second LocalSend allows.
const ANSWER: Duration = Duration::from_secs(1);

pub(super) struct Radar {
    /// The port where the other devices are looked for.
    others_port: u16,
    pub(super) search: Search,
    /// Which search is running: the end of an older one means nothing.
    round: u64,
    running: Option<Running>,
    /// What the search before this one had found. Shown until this one is over,
    /// so that the devices do not blink.
    before: Vec<Seen>,
}

struct Running {
    handle: Arc<DiscoveryHandle>,
    /// Dropped, it ends the search and closes its sockets.
    _stop: oneshot::Sender<()>,
    events: mpsc::Receiver<DiscoveryEvent>,
}

/// A device whose certificate was seen.
#[derive(Clone)]
struct Seen {
    peer: Peer,
    model: String,
    here: bool,
    last_seen: SystemTime,
    addresses: Vec<Address>,
    /// Whether the first address has answered, or only called.
    answers: bool,
}

impl Seen {
    /// `Err` for a device that cannot be reached with encryption: who it is
    /// was never proven.
    fn of(device: &StatefulDevice) -> Result<Self, Option<Unencrypted>> {
        let model = clean::name(device.device.device_model.as_deref().unwrap_or_default());
        let kind = Kind::of(device.device.device_type.as_ref(), &model);
        let name = clean::name(&device.device.alias);
        let channels: Vec<(&HttpChannel, Outbound)> = device
            .get_ranked_channels()
            .into_iter()
            .filter_map(|channel| Some((channel.http()?, device.channels[channel].outbound)))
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
            here: !matches!(best, Outbound::Failed(_)),
            last_seen,
            answers: matches!(best, Outbound::Reachable(_)),
            addresses: encrypted
                .iter()
                .map(|(channel, _)| Address {
                    host: channel.host.clone(),
                    port: channel.port,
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
    pub(super) fn new(others_port: u16) -> Self {
        Self {
            others_port,
            search: Search::Idle,
            round: 0,
            running: None,
            before: Vec::new(),
        }
    }

    /// The next thing it has to say. Waits for ever before the first search.
    pub(super) async fn event(&mut self) -> Option<DiscoveryEvent> {
        match &mut self.running {
            Some(running) => running.events.recv().await,
            None => std::future::pending().await,
        }
    }

    pub(super) fn search_over(&mut self, round: u64) {
        if round == self.round {
            self.before.clear();
            if self.search == Search::Calling {
                self.search = Search::Idle;
            }
        }
    }

    pub(super) fn neighbours_over(&mut self, round: u64) {
        if round == self.round && self.search == Search::Neighbours {
            self.search = Search::Idle;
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
        self.found()
            .iter()
            .filter_map(|device| Seen::of(device).err().flatten())
            .collect()
    }

    pub(super) fn peer(&self, fingerprint: &Fingerprint) -> Option<Peer> {
        self.seen_one(fingerprint).map(|seen| seen.peer)
    }

    pub(super) fn addresses(&self, fingerprint: &Fingerprint) -> Vec<Address> {
        self.seen_one(fingerprint)
            .map(|seen| seen.addresses)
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
    /// the old ones hear nothing.
    pub(super) async fn search(&mut self) {
        self.radar.search = Search::Calling;
        self.look_around().await;
    }

    /// The search, without showing it.
    pub(super) async fn look_around(&mut self) {
        self.lans = crate::engine::network::lans();
        self.ask_firewall();

        let mut targets: Vec<Address> = Vec::new();
        for device in self.devices() {
            targets.extend(self.addresses_of(&device.fingerprint));
        }
        let mut once = HashSet::new();
        targets.retain(|address| once.insert(address.clone()));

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
                    whitelist: Some(
                        self.lans
                            .iter()
                            .map(|lan| lan.address.to_string())
                            .collect(),
                    ),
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
        });
        self.radar.round += 1;
        let round = self.radar.round;
        let end = Instant::now() + self.patience.search;
        let notes = self.notes.clone();
        tokio::spawn(async move {
            let channels = targets.into_iter().map(channel).collect();
            let call = async {
                if is_open {
                    handle.announce().await;
                }
            };
            let (tried, ()) = tokio::join!(handle.discover_known_http_channels(channels), call);
            if let Err(error) = tried {
                tracing::warn!("cannot try the known addresses: {error}");
            }
            sleep_until(end).await;
            let _ = notes.send(Note::SearchOver { round });
        });
    }

    fn ask_firewall(&self) {
        let Some(card) = self.lans.first().map(|lan| lan.card.clone()) else {
            return;
        };
        let notes = self.notes.clone();
        tokio::spawn(async move {
            let _ = notes.send(Note::Zone(firewall::zone_of(&card).await));
        });
    }

    /// Knocks at every address of the private networks that ends differently.
    pub(super) fn search_neighbours(&mut self) {
        let Some(running) = &self.radar.running else {
            return;
        };
        let homes: Vec<Ipv4Addr> = self
            .lans
            .iter()
            .filter(|lan| lan.is_home())
            .map(|lan| lan.address)
            .collect();
        let handle = running.handle.clone();
        let (round, port) = (self.radar.round, self.radar.others_port);
        self.radar.search = Search::Neighbours;
        let notes = self.notes.clone();
        tokio::spawn(async move {
            for home in homes {
                if let Err(error) = handle.scan_subnet(home, port, ProtocolType::Https).await {
                    tracing::warn!("cannot knock at the neighbours: {error}");
                }
            }
            let _ = notes.send(Note::NeighboursOver { round });
        });
    }

    /// Looks for a device at an address typed by hand.
    pub(super) fn knock(&mut self, typed: String) {
        let own = self.lans.first().map(|lan| lan.address);
        let address = Address::read(&typed, own, self.radar.others_port);
        let handle = self.radar.running.as_ref().map(|one| one.handle.clone());
        let notes = self.notes.clone();
        tokio::spawn(async move {
            let result = match (address, handle) {
                (Ok(address), Some(handle)) => who_is_at(&handle, address).await,
                (Err(why), _) => Err(why),
                (_, None) => Err(Failure::Unreachable),
            };
            let _ = notes.send(Note::Typed { typed, result });
        });
    }

    pub(super) fn typed(&mut self, typed: String, result: Result<Fingerprint, Failure>) {
        let found = result.and_then(|fingerprint| {
            let peer = self.peer(&fingerprint);
            peer.ok_or(Failure::Unreachable)
        });
        self.tell(match found {
            Ok(peer) => Event::Added(peer),
            Err(why) => Event::NotFound {
                address: clean::name(&typed),
                why,
            },
        });
    }

    /// A device answered or called: keeps what a known one says of itself.
    pub(super) fn met(&mut self, fingerprint: &str) {
        let Some(seen) =
            Fingerprint::parse(fingerprint).and_then(|known| self.radar.seen_one(&known))
        else {
            return;
        };
        if seen.here {
            let address = seen.addresses.into_iter().next().filter(|_| seen.answers);
            let Peer {
                fingerprint,
                name,
                kind,
            } = seen.peer;
            let kept = self
                .known
                .seen(&fingerprint, &name, kind, address, seen.last_seen);
            self.report(kept);
        }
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
                addresses: Vec::new(),
                answers: false,
            };
            let seen = at.map_or_else(away, |at| seen.remove(at));
            devices.push(self.device(seen));
        }
        devices.extend(seen.into_iter().map(|seen| self.device(seen)));
        devices
    }

    fn device(&self, seen: Seen) -> Device {
        Device {
            standing: self.standing(&seen.peer.fingerprint, &seen.peer.name),
            addresses: self
                .with_known_addresses(&seen.peer.fingerprint, seen.addresses)
                .iter()
                .map(Address::to_string)
                .collect(),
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
        self.with_known_addresses(fingerprint, self.radar.addresses(fingerprint))
    }

    fn with_known_addresses(
        &self,
        fingerprint: &Fingerprint,
        mut addresses: Vec<Address>,
    ) -> Vec<Address> {
        if let Some(known) = self.known.get(fingerprint) {
            for address in &known.addresses {
                if !addresses.contains(address) {
                    addresses.push(address.clone());
                }
            }
        }
        addresses
    }

    /// Searches again when the computer has changed network: after a sleep, or
    /// when the program started before the Wi-Fi.
    pub(super) async fn look_at_network(&mut self) {
        if crate::engine::network::lans() != self.lans {
            tracing::info!("the network has changed, searching again");
            self.search().await;
        }
    }
}

fn channel(address: Address) -> HttpChannel {
    HttpChannel {
        host: address.host,
        port: address.port,
        protocol: ProtocolType::Https,
    }
}

async fn who_is_at(handle: &DiscoveryHandle, address: Address) -> Result<Fingerprint, Failure> {
    let Address { host, port } = &address;
    match handle.discover(host, *port, ProtocolType::Https).await {
        Ok(Some(found)) => {
            Fingerprint::parse(&found.device.fingerprint).ok_or(Failure::Unexpected { status: 200 })
        }
        Ok(None) => Err(Failure::Itself),
        Err(error) if error.is_unreachable() => {
            // Does it speak without encryption? Only a question: nothing about
            // this computer is said.
            let plain = async {
                let client = LsHttpClientV2::try_new_without_cert().ok()?;
                client.info(ProtocolType::Http, host, *port).await.ok()
            };
            match timeout(ANSWER, plain).await {
                Ok(Some(_)) => Err(Failure::NotEncrypted),
                _ => Err(Failure::Unreachable),
            }
        }
        Err(_) => Err(Failure::Unexpected { status: 0 }),
    }
}
