//! Sending, seen from the engine: a [`Trip`] for each parcel and device, from
//! the click to its result. The outbox says when it leaves, one [`Errand`] is
//! one try, and the shelf keeps it on the disk meanwhile.

use super::{Hub, Note, radar};
use crate::engine::address::Address;
use crate::engine::bulk::Bulk;
use crate::engine::failure::Failure;
use crate::engine::fingerprint::Fingerprint;
use crate::engine::journal::Step as Past;
use crate::engine::link::Link;
use crate::engine::outbox::{End, Step};
use crate::engine::parcel::{Chosen, Listed};
use crate::engine::progress::{Progress, Speed};
use crate::engine::send::{Cargo, Errand, Load, News};
use crate::engine::shelf::{Found, Leave, Open, Settled, Shelf, TakeUp, Waybill};
use crate::engine::state::{
    Count, Event, FailedFile, Fate, Parcel, Peer, Phase, Secrets, Standing, Transfer, Wait,
};
use crate::engine::stop::Stop;
use crate::engine::{Post, manifest, parcel, pasted, rest};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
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
    leave: Leave,
    /// The keys and passwords that the user is asked about.
    secrets: Vec<String>,
    /// What the device still waits for after a cut.
    open: Option<Open>,
    /// The last try that got to the device was cut while its user was asked. If
    /// the answer was yes, nobody here knows it, and the device waits.
    is_unsure: bool,
    /// In memory only, for the next try.
    pin: Option<String>,
    /// How many files had arrived before this try.
    had: usize,
    pub(super) running: Option<Running>,
}

/// The try that goes on now.
pub(super) struct Running {
    stop: Stop,
    /// Why the transfer ends, when somebody stopped it. A try that was already
    /// cut goes on for a moment, to tell the device: it does not end there.
    stopped: Option<Failure>,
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
            renewed: Vec::new(),
            leave: self.leave.clone(),
        })
    }

    fn weigh(&self) -> Count {
        self.settled.weigh(&self.files)
    }

    /// The numbers that the parcel of the window gave to what this one carries.
    fn items(&self) -> impl Iterator<Item = u64> {
        let chosen = match &self.cargo {
            Cargo::Files(chosen) => chosen.as_slice(),
            Cargo::Text(_) => &[],
        };
        chosen.iter().filter_map(|one| one.item)
    }
}

impl Hub {
    pub(super) fn send_parcel(&mut self, to: Fingerprint) {
        let all = self.parcel.chosen();
        let going = self.going();
        let is_going = |one: &Chosen| {
            let mut above = one.path.ancestors().filter_map(|path| going.get(path));
            above.any(|devices| devices.contains(&&to))
        };
        // Two clicks in a row send once.
        let left: Vec<_> = all.iter().filter(|one| !is_going(one)).cloned().collect();
        if left.is_empty() {
            return;
        }
        if let Some(id) = self.unfinished(&to, &left) {
            return self.send_again(id);
        }
        if let Some(Wait::Away) = self.send(to, Cargo::Files(left), Post::default()) {
            self.parcel.went(&all, Fate::Parked);
        }
    }

    /// The transfer that ended before all of these had arrived there.
    fn unfinished(&self, to: &Fingerprint, chosen: &[Chosen]) -> Option<u64> {
        let trips = self.trips.iter().rev();
        let mut trips = trips.filter(|trip| trip.peer.fingerprint == *to);
        let trip = trips.find(|trip| {
            let is_over = !self.outbox.has(trip.id);
            is_over && trip.items().eq(chosen.iter().filter_map(|one| one.item))
        })?;
        let transfer = self.transfers.iter().find(|one| one.id == trip.id)?;
        (!transfer.is_whole()).then_some(trip.id)
    }

    /// What is on its way or waits to be, with the devices that it goes to.
    fn going(&self) -> HashMap<&Path, Vec<&Fingerprint>> {
        let mut going: HashMap<_, Vec<_>> = HashMap::new();
        for trip in &self.trips {
            if let Cargo::Files(chosen) = &trip.cargo
                && self.outbox.has(trip.id)
            {
                for one in chosen {
                    let devices = going.entry(one.path.as_path()).or_default();
                    devices.push(&trip.peer.fingerprint);
                }
            }
        }
        going
    }

    /// The parcel for the window, which says of each item where it goes already.
    pub(super) fn shown_parcel(&self) -> Parcel {
        let mut parcel = self.parcel.shown();
        if parcel.items.is_empty() {
            return parcel;
        }
        let going = self.going();
        for item in &mut parcel.items {
            let above = item.path.ancestors().filter_map(|path| going.get(path));
            item.going_to = above.flatten().copied().cloned().collect();
        }
        parcel
    }

    pub(super) fn send_text(&mut self, to: Fingerprint, text: String) {
        self.send(to, Cargo::Text(text.into()), Post::default());
    }

    pub(super) fn post(&mut self, to: Fingerprint, mut post: Post) {
        let paths = parcel::distinct(std::mem::take(&mut post.paths)).into_iter();
        let chosen = paths.map(|path| Chosen {
            item: None,
            path,
            without: post.without.clone(),
        });
        self.send(to, Cargo::Files(chosen.collect()), post);
    }

    /// Puts a parcel in the outbox, which it leaves at once when nothing is in
    /// the way. Gives why it may wait. The paths of `how` are not looked at.
    fn send(&mut self, to: Fingerprint, cargo: Cargo, how: Post) -> Option<Wait> {
        let peer = self.peer(&to)?;
        let devices = self.devices();
        let is_here = devices.iter().any(|one| one.fingerprint == to && one.here);
        // A stranger that left may never come back, so it is tried now or not
        // at all.
        let is_known = matches!(self.standing(&to, &peer.name), Standing::Known(_));
        let wait = if is_known && (how.later || !is_here) {
            Wait::Away
        } else {
            Wait::Turn
        };
        let id = self.new_id();
        let now = SystemTime::now();
        let title = match &cargo {
            Cargo::Text(text) => text.chars().take(200).collect(),
            // Until it is listed.
            Cargo::Files(chosen) => rest::first_name(chosen),
        };
        self.transfers.push(Transfer {
            ticket: how.ticket,
            title,
            text: match &cargo {
                Cargo::Text(text) => Some(text.clone()),
                Cargo::Files(_) => None,
            },
            ..Transfer::to(id, peer.clone(), wait)
        });
        self.trips.push(Trip {
            id,
            peer,
            cargo,
            since: now,
            files: Vec::new(),
            settled: Settled::default(),
            leave: if how.with_secrets {
                Leave::All
            } else {
                Leave::default()
            },
            secrets: Vec::new(),
            open: None,
            is_unsure: false,
            pin: None,
            had: 0,
            running: None,
        });
        self.outbox.add(id, to, wait, now, now);
        self.keep_on_shelf(id, Shelf::begin);
        if wait == Wait::Away {
            self.list_waiting(id);
        }
        Some(wait)
    }

    /// Takes in what the last run left.
    pub(super) fn read_shelf(&mut self, which: &TakeUp) {
        self.read_unclosed();
        let left = self.shelf.read(which);
        for why in left.failures {
            self.tell(Event::Trouble(why));
        }
        let chosen = left.found.iter().flat_map(|found| &found.waybill.chosen);
        let needed: Vec<&PathBuf> = chosen.map(|one| &one.path).collect();
        pasted::sweep(&self.places.pasted(), &needed, SystemTime::now());
        self.next_id = left.last_id + 1;
        let now = SystemTime::now();
        for found in left.found {
            let mut transfer = rest::waiting(&found);
            let Found {
                id,
                waybill,
                settled,
            } = found;
            let peer = waybill.to;
            let wait = transfer.wait().unwrap_or(Wait::Away);
            self.outbox
                .add(id, peer.fingerprint.clone(), wait, waybill.since, now);
            transfer.kept_until = self.outbox.kept_until(id);
            let trip = Trip {
                id,
                peer,
                cargo: Cargo::Files(waybill.chosen),
                since: waybill.since,
                had: settled.done.len(),
                files: waybill.files,
                settled,
                leave: waybill.leave,
                secrets: Vec::new(),
                open: waybill.open,
                is_unsure: false,
                pin: None,
                running: None,
            };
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
            let _ = notes.send(Note::Listed {
                id,
                files: manifest.files,
                secrets: manifest.secrets,
            });
        });
    }

    pub(super) fn listed(&mut self, id: u64, files: Vec<Listed>, secrets: Vec<String>) {
        // Taken back meanwhile, or it left and was listed then.
        let is_waiting = self.outbox.wait(id).is_some();
        let mut trips = self.trips.iter_mut();
        let trip = trips.find(|trip| trip.id == id && trip.files.is_empty());
        let Some(trip) = trip.filter(|_| is_waiting) else {
            return;
        };
        trip.files = files;
        // While the user is here, and not on the day when the device is back.
        let secrets = trip.leave.missing(secrets);
        if !secrets.is_empty() {
            self.outbox.hold(id, SystemTime::now());
            self.found_secrets(id, secrets);
            // Time changes nothing for it, so no step will say it.
            if let Some(transfer) = self.transfer(id) {
                transfer.phase = Phase::Waiting(Wait::Secrets);
            }
        }
        let Some(trip) = self.trip(id) else {
            return;
        };
        let (count, weight) = (trip.files.len() as u64, trip.weigh());
        let title = trip.files.first().map(|file| file.sent_as.clone());
        if let Some(transfer) = self.transfer(id) {
            transfer.files.total = count;
            transfer.bytes = weight;
            transfer.title = title.unwrap_or_default();
        }
        self.put_on_shelf(id);
    }

    /// The user has to be asked about these before the parcel leaves.
    fn found_secrets(&mut self, id: u64, secrets: Vec<String>) {
        let mut shown = Secrets::default();
        for name in &secrets {
            shown.add(name);
        }
        if let Some(transfer) = self.transfer(id) {
            transfer.secrets = shown;
        }
        if let Some(trip) = self.trips.iter_mut().find(|trip| trip.id == id) {
            trip.secrets = secrets;
        }
    }

    /// The user has read their names, and sends them.
    pub(super) fn let_secrets_go(&mut self, id: u64) {
        if self.outbox.wait(id) != Some(Wait::Secrets) {
            return;
        }
        let Some(trip) = self.trips.iter_mut().find(|trip| trip.id == id) else {
            return;
        };
        trip.leave.give(std::mem::take(&mut trip.secrets));
        if let Some(transfer) = self.transfer(id) {
            transfer.secrets = Secrets::default();
        }
        self.outbox.hurry(id, SystemTime::now());
        self.put_on_shelf(id);
    }

    fn trip(&self, id: u64) -> Option<&Trip> {
        self.trips.iter().find(|trip| trip.id == id)
    }

    fn put_on_shelf(&mut self, id: u64) {
        self.keep_on_shelf(id, Shelf::write);
    }

    fn keep_on_shelf(&mut self, id: u64, write: fn(&Shelf, u64, &Waybill) -> Result<(), Failure>) {
        let Some(mut waybill) = self.trip(id).and_then(Trip::waybill) else {
            return;
        };
        if let Some(transfer) = self.transfer(id) {
            waybill.renewed = transfer.renewed.clone();
        }
        let is_first = !self.shelf.has(id);
        let written = write(&self.shelf, id, &waybill);
        if let Some(transfer) = self.transfer(id) {
            match &written {
                Ok(()) => transfer.unkept = None,
                Err(why) if is_first => transfer.unkept = Some(why.clone()),
                // What was written before is still there.
                Err(_) => {}
            }
        }
        self.report(written);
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
        self.say_goodbyes();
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
        let waiting = self.trips.iter().filter(|trip| trip.running.is_none());
        let heard = waiting.filter(|trip| answered(&trip.peer.fingerprint) > Some(trip.since));
        let heard: Vec<u64> = heard.map(|trip| trip.id).collect();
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
                transfer.was_heard |= heard.contains(&id);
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
        let to = self.trips[at].peer.fingerprint.clone();
        let addresses = self.addresses_of(&to);
        let own = self.trips[at].open.iter();
        let open = own.chain(self.unclosed_at(&to)).cloned().collect();
        let trip = &mut self.trips[at];
        trip.had = trip.settled.done.len();
        let stop = Stop::default();
        let progress = Arc::new(Progress::from(trip.weigh().done));
        let (pins, typed_pins) = mpsc::unbounded_channel();
        trip.running = Some(Running {
            stop: stop.clone(),
            stopped: None,
            pins,
            progress: progress.clone(),
            speed: Speed::default(),
            address: None,
        });
        let errand = Errand {
            going: Default::default(),
            id,
            identity: self.identity.clone(),
            me,
            to,
            addresses,
            cargo: trip.cargo.clone(),
            files: trip.files.clone(),
            settled: trip.settled.clone(),
            leave: trip.leave.clone(),
            open,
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
        self.keep_on_shelf(id, Shelf::begin);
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
        let Some(trip) = self.trips.iter_mut().find(|trip| trip.id == id) else {
            return;
        };
        if let Some(running) = &mut trip.running {
            // A parcel that is cut when Tetrapod is closed goes on another day.
            if why != Failure::Closed {
                running.stopped.get_or_insert(why.clone());
            }
            running.stop.now(why);
        } else if self.outbox.wait(id).is_some() {
            self.outbox.remove(id);
            self.over(id, Err(why));
        }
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
            News::Secrets(secrets) => self.found_secrets(id, secrets),
            News::Declined(places) => {
                // Those whose answer was lost are there already.
                let (done, declined) = places
                    .into_iter()
                    .partition(|place| trip.settled.unsure.contains(place));
                let settled = Settled {
                    done,
                    declined,
                    ..Settled::default()
                };
                trip.settled.done.extend(&settled.done);
                trip.settled.declined.extend(&settled.declined);
                let weight = trip.weigh();
                let progress = trip
                    .running
                    .as_ref()
                    .map(|running| running.progress.clone());
                if let Some(progress) = progress {
                    let files = settled
                        .done
                        .iter()
                        .filter_map(|place| trip.files.get(*place));
                    progress.add(files.map(|file| file.bytes).sum());
                }
                if let Some(transfer) = self.transfer(id) {
                    transfer.bytes.total = weight.total;
                    transfer.files.done += settled.done.len() as u64;
                }
                self.mark(id, &settled);
            }
            News::Unsure(places) => {
                let settled = Settled {
                    unsure: places,
                    ..Settled::default()
                };
                trip.settled.unsure.extend(&settled.unsure);
                self.mark(id, &settled);
            }
            News::Tried { address, answered } => {
                let peer = &trip.peer.fingerprint;
                self.radar.tried(peer, address.clone(), answered);
                if let Some(running) = trip.running.as_mut().filter(|_| answered) {
                    running.address = Some(address);
                }
                if let Some(transfer) = self.transfer(id) {
                    transfer.was_heard |= answered;
                }
            }
            News::Told => {
                let addresses = self.own_addresses();
                let trip = &mut self.trips[at];
                trip.open.take_if(|open| open.from == addresses);
            }
            News::Open(mut open) => {
                let has_begun = open.is_some();
                if let Some(open) = &mut open {
                    open.from = self.own_addresses();
                }
                let trip = &mut self.trips[at];
                trip.open = open;
                if has_begun {
                    // Before the first mark, which is a place in this list.
                    self.put_on_shelf(id);
                    self.welcomed(at);
                } else {
                    let device = trip.peer.fingerprint.clone();
                    self.all_closed_at(&device);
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
        let id = self.trips[at].id;
        let was_asking = self.trip_phase(id) == Some(&Phase::Asking);
        let trip = &mut self.trips[at];
        let Some(running) = trip.running.take() else {
            return;
        };
        // What arrived has arrived. Anything else ends as the user wants.
        let result = match (result, running.stopped) {
            (Err(_), Some(why)) => Err(why),
            (result, _) => result,
        };
        trip.is_unsure = match &result {
            Err(Failure::Cut | Failure::NoAnswer) => was_asking && running.address.is_some(),
            Err(Failure::Busy | Failure::Blocked | Failure::Unreachable | Failure::SomeoneElse) => {
                trip.is_unsure
            }
            _ => false,
        };
        let is_unsure = trip.is_unsure;
        let peer = trip.peer.clone();
        let is_text_read = matches!(trip.cargo, Cargo::Text(_)) && result.is_ok();
        let has_moved = trip.settled.done.len() > trip.had;
        if matches!(result, Err(Failure::WrongPin)) {
            trip.pin = None;
        }
        let is_open = trip.open.is_some();
        let has_old = self.unclosed_at(&peer.fingerprint).next().is_some();
        let standing = self.standing(&peer.fingerprint, &peer.name);
        let end = End {
            result: &result,
            is_known: matches!(standing, Standing::Known(_)),
            has_begun: has_moved || is_open || running.progress.bytes() > 0,
            has_moved,
            is_open_there: is_open || has_old || is_unsure,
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
            if let Some(Cargo::Files(went)) = self.trip(id).map(|trip| trip.cargo.clone()) {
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
        // The device that stopped it waits for nothing.
        let was_stopped_there = result == Err(Failure::CancelledByPeer);
        if let Some(trip) = self.trips.iter_mut().find(|trip| trip.id == id)
            && let Some(open) = trip.open.take()
            && !was_stopped_there
        {
            let to = trip.peer.fingerprint.clone();
            self.leave_unclosed(to, open);
        }
        if let Some(transfer) = self.transfer(id) {
            transfer.kept_until = None;
            transfer.unkept = None;
            transfer.secrets = Secrets::default();
        }
        self.finish(id, result);
        let is_whole = self.transfer(id).is_some_and(|sent| sent.is_whole());
        if let Some(Cargo::Files(went)) = self.trip(id).map(|trip| trip.cargo.clone()) {
            if is_whole {
                self.parcel.went(&went, Fate::Sent);
            } else if !self.goes_elsewhere(&went) {
                self.parcel.came_back(&went);
            }
        }
    }

    /// Whether another device gets a part of these.
    fn goes_elsewhere(&self, went: &[Chosen]) -> bool {
        let mut going = self.trips.iter().filter(|trip| self.outbox.has(trip.id));
        going.any(|trip| {
            let mut items = trip.items();
            items.any(|item| went.iter().any(|one| one.item == Some(item)))
        })
    }

    /// What a transfer was made of here, and what was left out of it.
    pub(super) fn chosen_for(&self, id: u64) -> (Vec<PathBuf>, Vec<Bulk>) {
        match self.trip(id).map(|trip| &trip.cargo) {
            Some(Cargo::Files(chosen)) => {
                let paths = chosen.iter().map(|one| one.path.clone()).collect();
                let without = chosen.first().map(|one| one.without.clone());
                (paths, without.unwrap_or_default())
            }
            _ => Default::default(),
        }
    }

    fn trip_phase(&self, id: u64) -> Option<&Phase> {
        let transfer = self.transfers.iter().find(|one| one.id == id);
        transfer.map(|transfer| &transfer.phase)
    }
}
