//! Sending, seen from the engine: a [`Trip`] for each parcel and device, from
//! the click to its result. The outbox says when it leaves, one [`Errand`] is
//! one try, and the shelf keeps it on the disk meanwhile.

use super::{Hub, Note, radar};
use crate::engine::address::Address;
use crate::engine::failure::Failure;
use crate::engine::fingerprint::Fingerprint;
use crate::engine::journal::Step as Past;
use crate::engine::link::Link;
use crate::engine::outbox::{End, Step};
use crate::engine::parcel::{Chosen, Listed};
use crate::engine::progress::{Progress, Speed};
use crate::engine::send::{Cargo, Errand, Load, News};
use crate::engine::shelf::{Found, Open, Settled, Waybill};
use crate::engine::state::{
    Count, Direction, Event, FailedFile, Fate, Peer, Phase, Standing, Transfer, Wait,
};
use crate::engine::stop::Stop;
use crate::engine::{manifest, send};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;
use tokio::sync::mpsc;

/// A parcel for a device, until its transfer leaves the list.
pub(super) struct Trip {
    pub(super) id: u64,
    peer: Peer,
    cargo: Cargo,
    since: SystemTime,
    /// Every file, once they were listed.
    files: Vec<Listed>,
    settled: Settled,
    /// What the device still waits for after a cut.
    open: Option<Open>,
    /// In memory only, for the next try.
    pin: Option<String>,
    /// How many files had arrived before this try.
    had: usize,
    pub(super) running: Option<Running>,
}

/// The try that goes on now.
pub(super) struct Running {
    stop: Stop,
    pins: mpsc::UnboundedSender<String>,
    pub(super) progress: Arc<Progress>,
    pub(super) speed: Speed,
    /// Where the device answered.
    address: Option<Address>,
}

impl Trip {
    /// What goes on the disk. Nothing for a text.
    fn waybill(&self) -> Option<Waybill> {
        let Cargo::Files(chosen) = &self.cargo else {
            return None;
        };
        Some(Waybill {
            to: self.peer.clone(),
            since: self.since,
            chosen: chosen.clone(),
            files: self.files.clone(),
            open: self.open.clone(),
        })
    }

    /// The bytes that arrived, and those of all the files that the device takes.
    fn weigh(&self) -> Count {
        let mut weight = Count::default();
        for (place, file) in self.files.iter().enumerate() {
            if self.settled.done.contains(&place) {
                weight.done += file.bytes;
            }
            if !self.settled.declined.contains(&place) {
                weight.total += file.bytes;
            }
        }
        weight
    }
}

impl Hub {
    pub(super) fn send_parcel(&mut self, to: Fingerprint) {
        let went = self.parcel.chosen();
        if let Some(Wait::Away) = self.send(to, Cargo::Files(went.clone()), None, false) {
            self.parcel.went(&went, Fate::Parked);
        }
    }

    pub(super) fn send_text(&mut self, to: Fingerprint, text: String) {
        self.send(to, Cargo::Text(text.into()), None, false);
    }

    pub(super) fn post(&mut self, ticket: u64, to: Fingerprint, paths: Vec<PathBuf>, later: bool) {
        let chosen = paths.into_iter().map(|path| Chosen { item: None, path });
        self.send(to, Cargo::Files(chosen.collect()), Some(ticket), later);
    }

    /// Puts a parcel in the outbox, which it leaves at once when nothing is in
    /// the way. Gives why it may wait.
    fn send(
        &mut self,
        to: Fingerprint,
        cargo: Cargo,
        ticket: Option<u64>,
        later: bool,
    ) -> Option<Wait> {
        let peer = self.peer(&to)?;
        let devices = self.devices();
        let is_here = devices.iter().any(|one| one.fingerprint == to && one.here);
        // A stranger that left may never come back, so it is tried now or not
        // at all.
        let is_known = matches!(self.standing(&to, &peer.name), Standing::Known(_));
        let wait = if is_known && (later || !is_here) {
            Wait::Away
        } else {
            Wait::Turn
        };
        let id = self.new_id();
        let now = SystemTime::now();
        let title = match &cargo {
            Cargo::Text(text) => text.chars().take(200).collect(),
            Cargo::Files(_) => String::new(),
        };
        self.transfers.push(Transfer {
            ticket,
            ..outgoing(id, peer.clone(), &cargo, title, wait)
        });
        self.trips.push(Trip {
            id,
            peer,
            cargo,
            since: now,
            files: Vec::new(),
            settled: Settled::default(),
            open: None,
            pin: None,
            had: 0,
            running: None,
        });
        self.outbox.add(id, to, wait, now, now);
        self.put_on_shelf(id);
        if wait == Wait::Away {
            self.list_waiting(id);
        }
        Some(wait)
    }

    /// Takes in what the last run left.
    pub(super) fn read_shelf(&mut self) {
        let (found, failures) = self.shelf.read();
        for why in failures {
            self.tell(Event::Trouble(why));
        }
        let now = SystemTime::now();
        for Found {
            id,
            waybill,
            settled,
        } in found
        {
            let has_begun = waybill.open.is_some() || !settled.done.is_empty();
            let wait = if has_begun { Wait::Cut } else { Wait::Away };
            let cargo = Cargo::Files(waybill.chosen);
            let first = waybill.files.first();
            let title = first.map(|file| file.sent_as.clone()).unwrap_or_default();
            let peer = waybill.to;
            let mut transfer = outgoing(id, peer.clone(), &cargo, title, wait);
            self.outbox
                .add(id, peer.fingerprint.clone(), wait, waybill.since, now);
            let trip = Trip {
                id,
                peer,
                cargo,
                since: waybill.since,
                had: settled.done.len(),
                files: waybill.files,
                settled,
                open: waybill.open,
                pin: None,
                running: None,
            };
            transfer.files.total = trip.files.len() as u64;
            transfer.files.done = trip.settled.done.len() as u64;
            transfer.bytes = trip.weigh();
            transfer.kept_until = self.outbox.kept_until(id);
            self.next_id = self.next_id.max(id + 1);
            let is_empty = trip.files.is_empty();
            // A stranger is not on the radar, and may never come back: the user
            // hears that this one did not arrive, and decides.
            let is_known = self.known.trusted(&trip.peer.fingerprint).is_some();
            self.trips.push(trip);
            self.transfers.push(transfer);
            if !is_known {
                self.outbox.remove(id);
                self.over(id, Err(Failure::Closed));
            } else if is_empty {
                self.list_waiting(id);
            }
        }
    }

    /// Notes what the parcel is now, to tell what changed when it leaves.
    fn list_waiting(&self, id: u64) {
        let Some((trip, chosen)) = self.trip(id).and_then(|trip| match &trip.cargo {
            Cargo::Files(chosen) => Some((trip, chosen.clone())),
            Cargo::Text(_) => None,
        }) else {
            return;
        };
        let settled = trip.settled.clone();
        let notes = self.notes.clone();
        tokio::task::spawn_blocking(move || {
            let manifest = manifest::list(&chosen, Vec::new(), &settled, &Stop::default());
            let files = manifest.files;
            let _ = notes.send(Note::Listed { id, files });
        });
    }

    pub(super) fn listed(&mut self, id: u64, files: Vec<Listed>) {
        // Taken back meanwhile, or it left and was listed then.
        let is_waiting = self.outbox.wait(id).is_some();
        let mut trips = self.trips.iter_mut();
        let trip = trips.find(|trip| trip.id == id && trip.files.is_empty());
        let Some(trip) = trip.filter(|_| is_waiting) else {
            return;
        };
        trip.files = files;
        let (count, weight) = (trip.files.len() as u64, trip.weigh());
        let title = trip.files.first().map(|file| file.sent_as.clone());
        if let Some(transfer) = self.transfer(id) {
            transfer.files.total = count;
            transfer.bytes = weight;
            transfer.title = title.unwrap_or_default();
        }
        self.put_on_shelf(id);
    }

    fn trip(&self, id: u64) -> Option<&Trip> {
        self.trips.iter().find(|trip| trip.id == id)
    }

    fn put_on_shelf(&mut self, id: u64) {
        if let Some(waybill) = self.trip(id).and_then(Trip::waybill) {
            let written = self.shelf.write(id, &waybill);
            self.report(written);
        }
    }

    fn mark(&mut self, id: u64, settled: &Settled) {
        if self
            .trip(id)
            .is_some_and(|trip| matches!(trip.cargo, Cargo::Files(_)))
        {
            let marked = self.shelf.mark(id, settled);
            self.report(marked);
        }
    }

    /// Does what the outbox says it is time for.
    pub(super) fn step(&mut self) {
        if !self.outbox.is_waiting() {
            return;
        }
        let waiting: Vec<_> = self
            .trips
            .iter()
            .filter(|trip| trip.running.is_none())
            .map(|trip| trip.peer.fingerprint.clone())
            .collect();
        let answers: Vec<_> = waiting
            .into_iter()
            .map(|device| {
                let links = self.links(&device);
                let last = links.iter().filter_map(|link| link.answered).max();
                (device, last)
            })
            .collect();
        let answered = |device: &Fingerprint| {
            let mut answers = answers.iter();
            answers
                .find(|(one, _)| one == device)
                .and_then(|(_, last)| *last)
        };
        for step in self.outbox.steps(SystemTime::now(), answered) {
            match step {
                Step::Leave(id) => self.leave(id),
                Step::Ask(device) => self.ask_whether_there(&device),
                Step::GiveUp(id, why) => {
                    self.outbox.remove(id);
                    self.over(id, Err(why));
                }
                Step::Outdated(id) => {
                    if let Some(transfer) = self.transfer(id).cloned() {
                        self.tell(Event::Outdated(transfer));
                    }
                }
            }
        }
        for id in self.trips.iter().map(|trip| trip.id).collect::<Vec<_>>() {
            let wait = self.outbox.wait(id);
            let until = self.outbox.kept_until(id).filter(|_| wait.is_some());
            if let Some(transfer) = self.transfer(id) {
                transfer.kept_until = until;
                if let Some(wait) = wait {
                    transfer.phase = Phase::Waiting(wait);
                }
            }
        }
    }

    /// A question that goes out. What it brings is on the radar, for the next
    /// step.
    fn ask_whether_there(&self, device: &Fingerprint) {
        let Some(handle) = self.radar.handle() else {
            return;
        };
        let channels = self.addresses_of(device).into_iter().map(radar::channel);
        let channels: Vec<_> = channels.collect();
        tokio::spawn(async move {
            if let Err(error) = handle.discover_known_http_channels(channels).await {
                tracing::warn!("cannot ask a device whether it is there: {error}");
            }
        });
    }

    /// Begins a try.
    fn leave(&mut self, id: u64) {
        let me = self.introduction();
        let Some(at) = self.trips.iter().position(|trip| trip.id == id) else {
            return;
        };
        let addresses = self.addresses_of(&self.trips[at].peer.fingerprint);
        let trip = &mut self.trips[at];
        trip.had = trip.settled.done.len();
        let stop = Stop::default();
        let progress = Arc::new(Progress::from(trip.weigh().done));
        let (pins, typed_pins) = mpsc::unbounded_channel();
        trip.running = Some(Running {
            stop: stop.clone(),
            pins,
            progress: progress.clone(),
            speed: Speed::default(),
            address: None,
        });
        let errand = Errand {
            id,
            identity: self.identity.clone(),
            me,
            to: trip.peer.fingerprint.clone(),
            addresses,
            cargo: trip.cargo.clone(),
            files: trip.files.clone(),
            settled: trip.settled.clone(),
            open: trip.open.clone(),
            pin: trip.pin.clone(),
            pins: typed_pins,
            progress,
            stop,
            notes: self.notes.clone(),
            patience: self.patience,
        };
        if let Some(transfer) = self.transfer(id) {
            transfer.phase = Phase::Preparing;
            transfer.failures.clear();
        }
        tokio::spawn(errand.run());
    }

    pub(super) fn send_again(&mut self, id: u64) {
        let is_over = self.transfer(id).is_some_and(|transfer| transfer.is_over());
        let now = SystemTime::now();
        let Some(trip) = self.trips.iter_mut().find(|trip| trip.id == id) else {
            return;
        };
        if !is_over {
            return;
        }
        trip.since = now;
        // Nothing is left but what the device did not want: the user offers it
        // once more.
        if (0..trip.files.len()).all(|place| trip.settled.has(place)) {
            trip.settled.declined.clear();
        }
        let (to, settled) = (trip.peer.fingerprint.clone(), trip.settled.clone());
        self.outbox.add(id, to, Wait::Turn, now, now);
        self.put_on_shelf(id);
        self.mark(id, &settled);
        if let Some(transfer) = self.transfer(id) {
            transfer.phase = Phase::Waiting(Wait::Turn);
        }
    }

    pub(super) fn pin(&mut self, id: u64, pin: String) {
        if let Some(trip) = self.trips.iter_mut().find(|trip| trip.id == id)
            && let Some(running) = &trip.running
        {
            trip.pin = Some(pin.clone());
            let _ = running.pins.send(pin);
            self.outbox.asks_pin(id, false);
        }
    }

    pub(super) fn hurry(&mut self, id: u64) {
        self.outbox.hurry(id, SystemTime::now());
    }

    pub(super) fn keep_waiting(&mut self, id: u64) {
        let now = SystemTime::now();
        self.outbox.keep(id, now);
        if let Some(trip) = self.trips.iter_mut().find(|trip| trip.id == id) {
            trip.since = now;
            self.put_on_shelf(id);
        }
    }

    pub(super) fn stop_sending(&mut self, id: u64, why: Failure) {
        let Some(trip) = self.trip(id) else {
            return;
        };
        if let Some(running) = &trip.running {
            running.stop.now(why);
        } else if self.outbox.wait(id).is_some() {
            self.close_there(id);
            self.outbox.remove(id);
            self.over(id, Err(why));
        }
    }

    /// Nobody will finish what was cut: the device must not wait for it.
    fn close_there(&mut self, id: u64) {
        let Some(trip) = self.trips.iter_mut().find(|trip| trip.id == id) else {
            return;
        };
        let Some(open) = trip.open.take() else {
            return;
        };
        let (identity, to) = (self.identity.clone(), trip.peer.fingerprint.clone());
        self.goodbyes
            .spawn(async move { send::close_open(&identity, &to, &open).await });
    }

    /// The parcels that wait for a device no longer do.
    pub(super) fn forget_waiting(&mut self, device: &Fingerprint) {
        let waiting: Vec<u64> = self
            .trips
            .iter()
            .filter(|trip| trip.peer.fingerprint == *device && trip.running.is_none())
            .map(|trip| trip.id)
            .collect();
        for id in waiting {
            self.stop_sending(id, Failure::Cancelled);
        }
    }

    /// The device stops a transfer, by the name it gave to it. Only from the
    /// address the files go to: anyone can send this.
    pub(super) fn stopped_by_peer(&mut self, host: &str, session: &str) {
        // A host name says nothing about the address; the name of the transfer
        // alone, random and told to nobody else, has to do.
        let comes_from = |known: &str| known == host || known.parse::<IpAddr>().is_err();
        let asked = self.trips.iter().find(|trip| {
            let open = trip.open.as_ref();
            open.is_some_and(|open| open.session == session && comes_from(&open.address.host))
        });
        let Some(id) = asked.map(|trip| trip.id) else {
            return;
        };
        self.stop_sending(id, Failure::CancelledByPeer);
    }

    pub(super) fn sending_news(&mut self, id: u64, news: News) {
        let Some(at) = self.trips.iter().position(|trip| trip.id == id) else {
            return;
        };
        let trip = &mut self.trips[at];
        match news {
            News::Phase(phase) => {
                self.outbox.asks_pin(id, matches!(phase, Phase::Pin { .. }));
                if let Some(transfer) = self.transfer(id) {
                    transfer.phase = phase;
                }
            }
            News::Load(load) => self.loaded(at, *load),
            News::Declined(places) => {
                let settled = Settled {
                    declined: places,
                    ..Settled::default()
                };
                trip.settled.declined.extend(&settled.declined);
                let weight = trip.weigh();
                if let Some(transfer) = self.transfer(id) {
                    transfer.bytes.total = weight.total;
                }
                self.mark(id, &settled);
            }
            News::Tried { address, answered } => {
                let peer = &trip.peer.fingerprint;
                self.radar.tried(peer, address.clone(), answered);
                if let Some(running) = trip.running.as_mut().filter(|_| answered) {
                    running.address = Some(address);
                }
            }
            News::Open(open) => {
                let has_begun = open.is_some();
                trip.open = open;
                if has_begun {
                    // Before the first mark, which is a place in this list.
                    self.put_on_shelf(id);
                    self.welcomed(at);
                }
            }
            News::FileSent(place) => {
                trip.settled.done.insert(place);
                let settled = Settled {
                    done: [place].into(),
                    ..Settled::default()
                };
                if let Some(transfer) = self.transfer(id) {
                    transfer.files.done += 1;
                }
                self.mark(id, &settled);
            }
            News::FileFailed { name, why } => self.failed(id, name, why),
            News::Over(result) => self.try_over(at, result),
        }
    }

    /// The parcel was listed, and leaves.
    fn loaded(&mut self, at: usize, load: Load) {
        let trip = &mut self.trips[at];
        trip.files = load.files;
        let (id, weight) = (trip.id, trip.weigh());
        if let Some(transfer) = self.transfer(id) {
            transfer.title = load.title;
            transfer.files.total = load.count;
            transfer.bytes = weight;
            for name in load.renewed {
                if !transfer.renewed.contains(&name) {
                    transfer.renewed.push(name);
                }
            }
            let failures = load.failures.into_iter();
            transfer.failures = failures
                .map(|(name, why)| FailedFile { name, why })
                .collect();
        }
    }

    /// The device took the parcel: the user chose it, and it said yes. One that
    /// has the name of another keeps its warning until it is chosen for good.
    fn welcomed(&mut self, at: usize) {
        let trip = &self.trips[at];
        let peer = trip.peer.clone();
        let address = trip.running.as_ref().and_then(|now| now.address.clone());
        if self.standing(&peer.fingerprint, &peer.name) == Standing::Unknown {
            let link = address.map(|address| Link {
                answered: Some(SystemTime::now()),
                ..Link::to(address)
            });
            self.remember(&peer, None, link);
        }
    }

    /// A try is over. The outbox says whether there will be another one.
    fn try_over(&mut self, at: usize, result: Result<(), Failure>) {
        let trip = &mut self.trips[at];
        let id = trip.id;
        let Some(running) = trip.running.take() else {
            return;
        };
        let peer = trip.peer.clone();
        let is_text_read = matches!(trip.cargo, Cargo::Text(_)) && result.is_ok();
        let has_moved = trip.settled.done.len() > trip.had;
        if matches!(result, Err(Failure::WrongPin)) {
            trip.pin = None;
        }
        let is_open_there = trip.open.is_some();
        let standing = self.standing(&peer.fingerprint, &peer.name);
        let end = End {
            result: &result,
            is_known: matches!(standing, Standing::Known(_)),
            has_begun: has_moved || is_open_there || running.progress.bytes() > 0,
            has_moved,
            is_open_there,
        };
        // It stays on the shelf for the next time.
        if result == Err(Failure::Closed) {
            self.put_on_shelf(id);
            self.outbox.remove(id);
            self.finish(id, result);
            return;
        }
        let wait = self.outbox.ended(id, &end, SystemTime::now());
        if let Some(transfer) = self.transfer(id) {
            transfer.bytes.done = running.progress.bytes();
            transfer.speed = None;
            transfer.silent = None;
        }
        if let Some(wait) = wait {
            self.put_on_shelf(id);
            self.journal.note(Past::Waits(wait));
            let kept_until = self.outbox.kept_until(id);
            if let Some(transfer) = self.transfer(id) {
                transfer.phase = Phase::Waiting(wait);
                transfer.kept_until = kept_until;
            }
            if let Some(Cargo::Files(went)) = self.trip(id).map(|trip| trip.cargo.clone())
                && wait == Wait::Away
            {
                self.parcel.went(&went, Fate::Parked);
            }
            return;
        }
        if is_text_read && standing == Standing::Unknown {
            self.remember(&peer, None, None);
        }
        self.over(id, result);
    }

    /// Nothing more is tried for this parcel.
    fn over(&mut self, id: u64, result: Result<(), Failure>) {
        self.shelf.clear(id);
        let was_cancelled = result == Err(Failure::Cancelled);
        if let Some(transfer) = self.transfer(id) {
            transfer.kept_until = None;
        }
        self.finish(id, result);
        let is_whole = self.transfer(id).is_some_and(|sent| sent.is_whole());
        if let Some(Cargo::Files(went)) = self.trip(id).map(|trip| trip.cargo.clone()) {
            if is_whole {
                self.parcel.went(&went, Fate::Sent);
            } else if was_cancelled {
                self.parcel.came_back(&went);
            }
        }
    }
}

/// A transfer that has not left yet.
fn outgoing(id: u64, peer: Peer, cargo: &Cargo, title: String, wait: Wait) -> Transfer {
    Transfer {
        id,
        direction: Direction::Sending,
        peer,
        title,
        text: match cargo {
            Cargo::Text(text) => Some(text.clone()),
            Cargo::Files(_) => None,
        },
        files: Count::default(),
        bytes: Count::default(),
        speed: None,
        silent: None,
        phase: Phase::Waiting(wait),
        failures: Vec::new(),
        folder: None,
        received: Vec::new(),
        renewed: Vec::new(),
        kept_until: None,
        ticket: None,
    }
}
