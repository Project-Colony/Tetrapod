//! Receiving, seen from the engine: the request that waits for an answer, and
//! the transfers that were accepted.

use super::{Hub, Note};
use crate::engine::address::Address;
use crate::engine::admit::{self, Admission, Asked, Found, Limits};
use crate::engine::begun::{Begun, Rest};
use crate::engine::diary::Diary;
use crate::engine::failure::Failure;
use crate::engine::fingerprint::Fingerprint;
use crate::engine::journal::Step;
use crate::engine::landing::{Landing, Old};
use crate::engine::link::Link;
use crate::engine::offer::{self, Expected, Line, Look, Ways};
use crate::engine::progress::{Progress, Speed};
use crate::engine::quiet::Who;
use crate::engine::receive::{self, Way};
use crate::engine::state::{
    Count, Direction, Event, Here, Kind, Offer, Peer, Phase, Request, Standing, Transfer, Wait,
};
use crate::engine::stop::Stop;
use crate::engine::{Door, Yes, clean};
use localsend::http::dto_v2::RegisterDtoV2;
use localsend::http::server::PeerIp;
use localsend::http::server::common::save::FileUploadTarget;
use localsend::http::server::v2::{PrepareUploadDecisionV2, ServerEventV2, SessionEndReasonV2};
use localsend::model::discovery::ProtocolType;
use localsend::model::transfer::FileDto;
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::oneshot;

/// How long a sender has to hear that its transfer is stopped.
const GOODBYE: Duration = Duration::from_secs(1);

/// How long the user has to send again what is to be taken whole.
const AGAIN: Duration = Duration::from_secs(600);

/// A request that has no answer yet.
pub(super) struct Pending {
    id: u64,
    from: Peer,
    /// The name of the transfer for the core.
    session: String,
    address: Address,
    ip: IpAddr,
    what: What,
    answer: oneshot::Sender<PrepareUploadDecisionV2>,
    asked: Instant,
    /// The same for the user, and when it ends.
    since: SystemTime,
    until: SystemTime,
    is_guest: bool,
    /// Everything is taken, what is here already too.
    is_again: bool,
    /// What the user sees. `None` until the files were looked at.
    shown: Option<Request>,
    /// They are looked at again, for the folder that the user has just chosen.
    is_moving: bool,
    /// The answer, when it came meanwhile.
    yes: Option<Yes>,
}

enum What {
    Text(Arc<str>),
    Files {
        files: Arc<HashMap<String, Expected>>,
        /// `None` until it is done.
        look: Option<Look>,
    },
}

impl Pending {
    pub(super) fn shown(&self) -> Option<Request> {
        self.shown.clone()
    }

    fn show(&mut self, standing: Standing, offer: Offer) -> &mut Request {
        // Another folder does not change why it is asked.
        let because = self.shown.as_ref().and_then(|shown| shown.because);
        self.shown.insert(Request {
            id: self.id,
            from: self.from.clone(),
            standing,
            offer,
            since: self.since,
            until: self.until,
            is_guest: self.is_guest,
            because,
            problem: None,
        })
    }

    fn who(&self, is_known: bool) -> Vec<Who> {
        who(&self.from.fingerprint, self.ip, is_known)
    }
}

/// A transfer on its way in.
pub(super) struct Receiving {
    pub(super) id: u64,
    session: String,
    peer: Peer,
    address: Address,
    /// One for each folder that the files go to.
    landings: Vec<Arc<Landing>>,
    /// The files that were accepted, and which landing each one goes to.
    files: HashMap<String, (Expected, usize)>,
    /// `None` for a device of which nothing is kept.
    diary: Option<Arc<Diary>>,
    /// Nobody was asked.
    alone: bool,
    /// The files being written now.
    writing: usize,
    arrived: HashSet<String>,
    /// Those that failed so far: the sender can try some again.
    failed: HashMap<String, Failure>,
    /// Set once no other file can come.
    over: Option<Result<(), Failure>>,
    stop: Stop,
    pub(super) progress: Arc<Progress>,
    pub(super) speed: Speed,
}

impl Receiving {
    /// Nothing more is written about this device.
    pub(super) fn forget(&self, device: &Fingerprint) {
        if self.peer.fingerprint == *device
            && let Some(diary) = &self.diary
        {
            diary.close();
        }
    }
}

/// How a transfer is remembered when it is a stranger that insists.
pub(super) fn who(device: &Fingerprint, ip: IpAddr, is_known: bool) -> Vec<Who> {
    let device = Who::Device(device.clone());
    if is_known {
        vec![device]
    } else {
        vec![device, Who::Address(ip)]
    }
}

impl Hub {
    fn is_me(&self, fingerprint: &str) -> bool {
        let own = self.identity.fingerprint.as_str();
        own.eq_ignore_ascii_case(fingerprint)
    }

    pub(super) async fn server_said(&mut self, event: ServerEventV2) {
        match event {
            // This computer asked at one of its own addresses.
            ServerEventV2::Register { info, .. } if self.is_me(&info.fingerprint) => {}
            ServerEventV2::Register { ip, info } => {
                self.was_reached(ip.ip);
                self.radar.reached_us(ip, &info).await;
            }
            ServerEventV2::PrepareUpload {
                session_id,
                ip,
                info,
                sender_fingerprint,
                files,
                decision_tx,
            } => {
                let proven = sender_fingerprint.as_deref().and_then(Fingerprint::parse);
                match proven {
                    // The sender may have left while this waited in the queue.
                    Some(from) if !decision_tx.is_closed() && !self.is_me(from.as_str()) => {
                        self.was_reached(ip.ip);
                        self.radar.reached_us(ip, &info).await;
                        self.asked(from, session_id, ip, &info, files, decision_tx);
                    }
                    _ => {
                        let _ = decision_tx.send(PrepareUploadDecisionV2::Decline);
                    }
                }
            }
            ServerEventV2::PrepareUploadAborted { session_id } => {
                if let Some(pending) = self.request.take_if(|one| one.session == session_id) {
                    self.left(pending.from, pending.ip, pending.shown.is_some());
                }
            }
            ServerEventV2::FileUpload {
                session_id,
                file_id,
                file: _,
                target_tx,
            } => self.write(&session_id, file_id, target_tx),
            ServerEventV2::SessionEnd { session_id, reason } => {
                let ended = match reason {
                    SessionEndReasonV2::Finished => Ok(()),
                    SessionEndReasonV2::Cancelled => Err(Failure::CancelledByPeer),
                };
                if let Some(at) = self
                    .receiving
                    .iter()
                    .position(|receiving| receiving.session == session_id)
                {
                    let receiving = &mut self.receiving[at];
                    if let Err(why) = &ended {
                        receiving.stop.now(why.clone());
                    }
                    receiving.over.get_or_insert(ended);
                    self.finish_receiving(at);
                }
            }
            ServerEventV2::CancelReceived { ip, session_id } => {
                self.stopped_by_peer(&ip.to_string(), &session_id);
            }
            ServerEventV2::ListenerFailed { error } => {
                tracing::error!("the port was closed by the system: {error}");
                self.later(Duration::from_secs(1), Note::Reopen);
            }
        }
    }

    fn asked(
        &mut self,
        fingerprint: Fingerprint,
        session: String,
        ip: PeerIp,
        info: &RegisterDtoV2,
        files: HashMap<String, FileDto>,
        answer: oneshot::Sender<PrepareUploadDecisionV2>,
    ) {
        let model = info.device_model.as_deref().unwrap_or_default();
        let kind = Kind::of(info.device_type.as_ref(), model);
        let from = Peer {
            name: match clean::name(&info.alias) {
                name if name.is_empty() => fingerprint.code().to_string(),
                name => name,
            },
            fingerprint,
            kind,
        };
        let standing = self.standing(&from.fingerprint, &from.name);
        let is_known = matches!(standing, Standing::Known(_));
        let message = offer::message(&files).map(Arc::<str>::from);
        let asked = match message {
            Some(_) => Asked::Message,
            None => Asked::Files {
                count: files.len(),
                bytes: offer::total(&files),
            },
        };
        let door = self.settings.door_at(SystemTime::now());
        let who = who(&from.fingerprint, ip.ip, is_known);
        let is_silenced = self.quiet.silence(&who, Instant::now()).is_some();
        if let Err(why) = admit::knock(door, &standing, is_silenced, asked) {
            return self.turn_away(from, why, answer);
        }

        let count = files.len();
        self.journal.note(Step::Asked { files: count });
        let again = self.again.remove(&from.fingerprint);
        let since = SystemTime::now();
        let mut pending = Pending {
            id: self.new_id(),
            from,
            session,
            address: Address {
                host: ip.to_string(),
                port: info.port,
            },
            ip: ip.ip,
            what: What::Files {
                files: Arc::default(),
                look: None,
            },
            answer,
            asked: Instant::now(),
            since,
            until: since + self.patience.user,
            is_guest: standing == Standing::Unknown && self.settings.door != Door::Everyone,
            is_again: again.is_some_and(|since| since.elapsed() < AGAIN),
            shown: None,
            is_moving: false,
            yes: None,
        };
        if let Some(text) = message {
            // All of it is here already. The answer lets other devices ask.
            if is_known {
                let nothing = PrepareUploadDecisionV2::Accept(HashSet::new());
                let _ = pending.answer.send(nothing);
                let from = pending.from;
                self.tell(Event::Text { from, text });
                return;
            }
            let shown = pending.show(standing, Offer::Text(text.clone())).clone();
            pending.what = What::Text(text);
            self.request = Some(pending);
            self.tell(Event::Asked(shown));
            return;
        }
        let expected = files.iter();
        let expected = expected.map(|(id, file)| (id.clone(), Expected::new(file)));
        pending.what = What::Files {
            files: Arc::new(expected.collect()),
            look: None,
        };
        self.look_into(&pending, None);
        self.request = Some(pending);
    }

    /// The sender gave up before the answer. One that nobody was asked about
    /// makes no noise. A stranger that does it again and again would bring the
    /// card back each time: it counts as a refusal.
    fn left(&mut self, from: Peer, ip: IpAddr, was_shown: bool) {
        if !was_shown {
            return;
        }
        self.tell(Event::Withdrawn(from.clone()));
        if !self.is_known(&from) {
            let who = who(&from.fingerprint, ip, false);
            self.refused(from, &who);
        }
    }

    /// Notes a refusal, and says when it begins a silence.
    fn refused(&mut self, peer: Peer, who: &[Who]) {
        if self.quiet.refused(who, Instant::now()) {
            self.tell(Event::Silenced(peer));
        }
    }

    /// Refuses a request nobody hears about, except with a reason.
    fn turn_away(
        &mut self,
        peer: Peer,
        why: Option<Failure>,
        answer: oneshot::Sender<PrepareUploadDecisionV2>,
    ) {
        tracing::info!("refused a request of {:?}: {why:?}", peer.fingerprint);
        let _ = answer.send(PrepareUploadDecisionV2::Decline);
        if let Some(why) = why {
            self.journal.note(Step::TurnedAway(why.clone()));
            self.tell(Event::TurnedAway { peer, why });
        }
    }

    /// Compares the files of a request with what is here, on another thread.
    /// `chosen` is the folder that the user has picked for all of them.
    fn look_into(&self, pending: &Pending, chosen: Option<PathBuf>) {
        let What::Files { files, .. } = &pending.what else {
            return;
        };
        let device = &pending.from.fingerprint;
        let standing = self.standing(device, &pending.from.name);
        let known = self.known.trusted(device);
        let own = known.and_then(|known| known.folder.clone());
        let is_chosen = chosen.is_some();
        let made = self.made.lock().expect("no panic while it is held");
        let ways = Ways {
            device: device.clone(),
            folder: chosen.or(own).unwrap_or_else(|| self.folder()),
            rules: match is_chosen {
                true => Vec::new(),
                false => self.settings.rules.clone(),
            },
            lists: self.places.received(),
            made: made.of(device),
            completes: known.is_some_and(|known| known.completes),
            is_known: matches!(standing, Standing::Known(_)),
            is_chosen,
            is_again: pending.is_again,
        };
        let (request, files) = (pending.id, files.clone());
        let (computer, notes) = (self.computer.clone(), self.notes.clone());
        tokio::task::spawn_blocking(move || {
            let look = offer::look(&files, ways, &*computer);
            let _ = notes.send(Note::Looked { request, look });
        });
    }

    /// The files of a request were looked at: it is accepted, or the user is
    /// asked.
    pub(super) fn looked(&mut self, request: u64, look: Look) {
        let Some(mut pending) = self.request.take_if(|one| one.id == request) else {
            return;
        };
        let standing = self.standing(&pending.from.fingerprint, &pending.from.name);
        let found = Found {
            new: look.count(Here::New),
            already: look.count(Here::Already),
            bytes: look.bytes(Here::New),
            fits: look.problem(is_new).is_none(),
            goes_on: look.rest.as_ref().is_some_and(|cut| cut.was_asked),
        };
        let is_first = pending.shown.is_none();
        let offer = look.shown();
        let problem = look.problem(is_new);
        if let What::Files { look: before, .. } = &mut pending.what {
            *before = Some(look);
        }
        if !is_first {
            pending.show(standing, offer).problem = problem;
            pending.is_moving = false;
            let yes = pending.yes.take();
            self.request = Some(pending);
            if let Some(yes) = yes {
                self.accept(request, yes);
            }
            return;
        }
        let limits = Limits {
            parcel: self.settings.limit,
            day: self.settings.day_limit,
            taken: self
                .known
                .taken(&pending.from.fingerprint, SystemTime::now()),
        };
        match admit::admit(&standing, limits, found) {
            Admission::Refuse(why) => {
                return self.turn_away(pending.from, Some(why), pending.answer);
            }
            Admission::NothingNew => {
                let nothing = PrepareUploadDecisionV2::Accept(HashSet::new());
                let _ = pending.answer.send(nothing);
                let (peer, count) = (pending.from, found.already);
                self.tell(Event::NothingNew { peer, count });
                return;
            }
            Admission::Accept => match self.take(pending, &Yes::default(), !found.goes_on, true) {
                Ok(id) => {
                    if let Some(transfer) = id.and_then(|id| self.transfer(id)).cloned() {
                        let goes_on = found.goes_on;
                        self.tell(Event::AcceptedAlone { transfer, goes_on });
                    }
                    return;
                }
                // It could not be written: the user decides where it goes.
                Err((back, why)) => {
                    pending = *back;
                    pending.show(standing, offer).problem = Some(why);
                }
            },
            Admission::Ask(why) => {
                let shown = pending.show(standing, offer);
                shown.problem = problem;
                shown.because = why;
            }
        }
        if let Some(shown) = pending.shown() {
            self.tell(Event::Asked(shown));
        }
        self.request = Some(pending);
    }

    /// The user wants the files of a request in this folder.
    pub(super) fn put_request_in(&mut self, id: u64, folder: PathBuf) {
        if let Some(mut pending) = self.request.take_if(|pending| pending.id == id) {
            pending.is_moving = true;
            self.look_into(&pending, Some(folder));
            self.request = Some(pending);
        }
    }

    pub(super) fn accept(&mut self, id: u64, yes: Yes) {
        // Not before the user has seen it.
        let is_it = |pending: &mut Pending| pending.id == id && pending.shown.is_some();
        let Some(mut pending) = self.request.take_if(is_it) else {
            return;
        };
        if pending.is_moving {
            pending.yes = Some(yes);
            self.request = Some(pending);
            return;
        }
        let peer = pending.from.clone();
        let standing = self.standing(&peer.fingerprint, &peer.name);
        let is_known = matches!(standing, Standing::Known(_));
        let who = pending.who(is_known);
        let link = Link {
            called: Some(SystemTime::now()),
            called_port: self.port(),
            ..Link::to(pending.address.clone())
        };
        // Reading a text says nothing about who wrote it, and the door was open
        // to a guest for a moment only.
        let is_passing = pending.is_guest || matches!(pending.what, What::Text(_));
        let keeps = match standing {
            Standing::Known(_) => true,
            Standing::Unknown => !is_passing || yes.trust.is_some(),
            Standing::Impostor { .. } => false,
        };
        match self.take(pending, &yes, false, keeps) {
            Ok(_) => {
                self.quiet.listen(&who);
                if keeps {
                    self.remember(&peer, yes.trust, Some(link));
                    if let Some(completes) = yes.habit {
                        let changed = self.known.complete(&peer.fingerprint, completes);
                        self.report(changed);
                    }
                }
            }
            Err((mut pending, why)) => {
                if let Some(shown) = &mut pending.shown {
                    shown.problem = Some(why);
                }
                self.request = Some(*pending);
            }
        }
    }

    /// Says yes. Gives the transfer that begins, if any, or the request back
    /// with what is in the way. `keeps` when the device is a known one from now
    /// on.
    fn take(
        &mut self,
        mut pending: Pending,
        yes: &Yes,
        alone: bool,
        keeps: bool,
    ) -> Result<Option<u64>, (Box<Pending>, Failure)> {
        let look = match &mut pending.what {
            What::Text(text) => {
                // Nothing has to travel: it is all in the request.
                let text = text.clone();
                let nothing = PrepareUploadDecisionV2::Accept(HashSet::new());
                if pending.answer.send(nothing).is_ok() {
                    let from = pending.from;
                    self.tell(Event::Text { from, text });
                }
                return Ok(None);
            }
            What::Files { look, .. } => look.as_mut().expect("shown once it was looked at"),
        };
        look.measure(&*self.computer);
        let chosen: Option<HashSet<&str>> = yes.files.as_ref().map(|files| {
            let lines = files.iter().filter_map(|at| look.lines.get(*at));
            lines.map(|line| line.id.as_str()).collect()
        });
        let takes = |line: &Line| match &chosen {
            _ if line.here == Here::Refused => false,
            Some(chosen) => chosen.contains(line.id.as_str()),
            None => line.here == Here::New,
        };
        let old: Vec<Old> = if yes.completes.unwrap_or(look.completes) {
            look.old.iter().map(|(old, _)| old.clone()).collect()
        } else {
            Vec::new()
        };
        let accepted = look.lines.iter().filter(|line| takes(line));
        let begun = Begun {
            session: pending.session.clone(),
            when: SystemTime::now(),
            folder: look.folder.clone(),
            folders: old.clone(),
            alone,
            rest: accepted.map(|line| Rest::of(&line.file)).collect(),
        };
        let diary = keeps.then(|| {
            Arc::new(Diary::new(
                pending.from.fingerprint.clone(),
                self.places.received(),
                self.made.clone(),
                begun,
                look.rest.as_ref().map(|cut| cut.session.clone()),
            ))
        });
        let opened = match look.problem(takes) {
            Some(why) => Err(why),
            None => {
                let folders = look.folders(takes);
                self.open_landings(&folders, &look.folder, &pending.session, &old, &diary)
            }
        };
        let landings = match opened {
            Ok(landings) => landings,
            Err(why) => return Err((Box::new(pending), why)),
        };

        let place = |line: &Line| {
            let folder = line.elsewhere.as_deref().unwrap_or(&look.folder);
            let mut places = landings.iter();
            places.position(|landing| landing.folder() == folder)
        };
        let files: HashMap<String, (Expected, usize)> = look
            .lines
            .iter()
            .filter(|line| takes(line))
            .filter_map(|line| Some((line.id.clone(), (line.file.clone(), place(line)?))))
            .collect();
        let title = look.lines.iter().find(|line| takes(line));
        let title = title.map(|line| line.file.name()).unwrap_or_default();
        let left = |here| {
            let left = look.lines.iter().filter(|line| line.here == here);
            left.filter(|line| !takes(line)).count() as u64
        };
        let (known, refused) = (left(Here::Already), left(Here::Refused));
        // All of it can go where the rules say.
        let main = landings.iter().find(|one| one.folder() == look.folder);
        let main = main.or(landings.first()).map(|one| one.folder().into());
        let all = files.keys().cloned().collect();
        if pending
            .answer
            .send(PrepareUploadDecisionV2::Accept(all))
            .is_err()
        {
            // The sender has just left; the core says so too.
            for landing in landings {
                landing.close();
            }
            self.left(pending.from, pending.ip, pending.shown.is_some());
            return Ok(None);
        }
        if files.is_empty() {
            return Ok(None);
        }
        let id = pending.id;
        let count = |total| Count { done: 0, total };
        self.transfers.push(Transfer {
            direction: Direction::Receiving,
            title,
            files: count(files.len() as u64),
            bytes: count(files.values().map(|(file, _)| file.bytes).sum()),
            phase: Phase::Moving,
            known,
            refused,
            folder: main,
            was_heard: true,
            // The wait is replaced above.
            ..Transfer::to(id, pending.from.clone(), Wait::Turn)
        });
        if let Some(diary) = diary.clone() {
            tokio::task::spawn_blocking(move || {
                diary.open();
            });
        }
        self.receiving.push(Receiving {
            id,
            session: pending.session,
            peer: pending.from,
            address: pending.address,
            landings,
            files,
            diary,
            alone,
            writing: 0,
            arrived: HashSet::new(),
            failed: HashMap::new(),
            over: None,
            stop: Stop::default(),
            progress: Arc::new(Progress::new()),
            speed: Speed::default(),
        });
        Ok(Some(id))
    }

    /// Prepares every folder that the files go to, or none of them.
    fn open_landings(
        &self,
        folders: &[PathBuf],
        main: &PathBuf,
        session: &str,
        old: &[Old],
        diary: &Option<Arc<Diary>>,
    ) -> Result<Vec<Arc<Landing>>, Failure> {
        let mark: String = session.chars().take(8).collect();
        let mut landings = Vec::new();
        for folder in folders {
            let old = if folder == main { old } else { &[] };
            let list = self.places.unfinished();
            match Landing::open(folder, &mark, &list, old, diary.clone()) {
                Ok(landing) => landings.push(Arc::new(landing)),
                Err(why) => {
                    for landing in landings {
                        landing.close();
                    }
                    return Err(why);
                }
            }
        }
        Ok(landings)
    }

    /// The user says no.
    pub(super) fn refuse(&mut self, id: u64) {
        if let Some(pending) = self.request.take_if(|pending| pending.id == id) {
            let is_known = self.is_known(&pending.from);
            let who = pending.who(is_known);
            let _ = pending.answer.send(PrepareUploadDecisionV2::Decline);
            self.refused(pending.from, &who);
        }
    }

    fn is_known(&self, peer: &Peer) -> bool {
        let standing = self.standing(&peer.fingerprint, &peer.name);
        matches!(standing, Standing::Known(_))
    }

    /// Refuses a request that nobody answers. While it waits, no other device
    /// can ask.
    pub(super) fn expire_request(&mut self) {
        let patience = self.patience.user;
        let is_late = |pending: &mut Pending| pending.asked.elapsed() > patience;
        if let Some(pending) = self.request.take_if(is_late) {
            let who = pending.who(false);
            let _ = pending.answer.send(PrepareUploadDecisionV2::Decline);
            if let Some(shown) = pending.shown {
                self.tell(Event::Missed(shown));
            }
            // The user may only be away from a device that is known.
            if !self.is_known(&pending.from) {
                self.refused(pending.from, &who);
            }
        }
    }

    /// The names under which a device can be silenced: a stranger also has those
    /// of its addresses, where another one may have been refused.
    fn whos(&self, peer: &Peer) -> Vec<Who> {
        let mut whos = vec![Who::Device(peer.fingerprint.clone())];
        if !self.is_known(peer) {
            let links = self.links(&peer.fingerprint).into_iter();
            // Without the card that an address of IPv6 can end with.
            let ips = links.filter_map(|link| link.address.host.split('%').next()?.parse().ok());
            whos.extend(ips.map(Who::Address));
        }
        whos
    }

    pub(super) fn is_silenced(&self, peer: &Peer) -> bool {
        self.quiet
            .silence(&self.whos(peer), Instant::now())
            .is_some()
    }

    /// Hears a device again that was refused twice.
    pub(super) fn listen_again(&mut self, device: &Fingerprint) {
        if let Some(peer) = self.peer(device) {
            self.quiet.listen(&self.whos(&peer));
        }
    }

    /// Gives a file that arrives a place to go.
    fn write(&mut self, session: &str, file: String, target: oneshot::Sender<FileUploadTarget>) {
        // Dropping `target` refuses the file.
        let Some(receiving) = self
            .receiving
            .iter_mut()
            .find(|one| one.session == session && one.over.is_none())
        else {
            return;
        };
        let Some((expected, place)) = receiving.files.get(&file).cloned() else {
            return;
        };
        receiving.writing += 1;
        receiving.progress.touch();
        let way = Way {
            landing: receiving.landings[place].clone(),
            diary: receiving.diary.clone(),
            computer: self.computer.clone(),
            progress: receiving.progress.clone(),
            stop: receiving.stop.clone(),
        };
        let (transfer, notes) = (receiving.id, self.notes.clone());
        tokio::spawn(receive::take(expected, way, target, move |result| {
            let _ = notes.send(Note::Arrived {
                transfer,
                file,
                result,
            });
        }));
    }

    /// A file is written, or is not.
    pub(super) fn arrived(&mut self, id: u64, file: &str, result: Result<PathBuf, Failure>) {
        let Some(at) = self.receiving.iter().position(|one| one.id == id) else {
            return;
        };
        let receiving = &mut self.receiving[at];
        receiving.writing -= 1;
        match result {
            Ok(_) => {
                receiving.failed.remove(file);
                receiving.arrived.insert(file.to_string());
                if let Some(transfer) = self.transfer(id) {
                    transfer.files.done += 1;
                }
            }
            Err(why) => {
                receiving.failed.insert(file.to_string(), why.clone());
                // Nor will there be room for the next one.
                if let Failure::NoRoom { free, .. } = why {
                    let total: u64 = receiving.files.values().map(|(file, _)| file.bytes).sum();
                    let needed = total.saturating_sub(receiving.progress.bytes());
                    let why = Failure::NoRoom { needed, free };
                    // It was the last one, and the core has said already that
                    // the transfer is over.
                    if let Some(over) = &mut receiving.over {
                        if over.is_ok() {
                            *over = Err(why);
                        }
                    } else {
                        self.stop_receiving(id, why);
                    }
                }
            }
        }
        if let Some(at) = self.receiving.iter().position(|one| one.id == id) {
            self.finish_receiving(at);
        }
    }

    /// Ends the transfers that have been silent for too long.
    pub(super) fn watch_receiving(&mut self) {
        let silent: Vec<u64> = self
            .receiving
            .iter()
            .filter(|one| one.over.is_none() && one.progress.silence() > self.patience.silence)
            .map(|one| one.id)
            .collect();
        for id in silent {
            self.stop_receiving(id, Failure::Silent);
        }
    }

    /// Ends a transfer from this side and tells the sender.
    pub(super) fn stop_receiving(&mut self, id: u64, why: Failure) {
        let Some(at) = self.receiving.iter().position(|one| one.id == id) else {
            return;
        };
        let receiving = &mut self.receiving[at];
        if receiving.over.is_some() {
            return;
        }
        receiving.over = Some(Err(why.clone()));
        receiving.progress.touch();

        let listener = self.listener.as_ref().map(|one| one.handle.clone());
        let identity = self.identity.clone();
        let session = receiving.session.clone();
        let address = receiving.address.clone();
        let sender = receiving.peer.fingerprint.clone();
        let stop = receiving.stop.clone();
        self.goodbyes.spawn(async move {
            // First here, so that another device can send.
            if let Some(listener) = listener {
                listener.cancel_v2_session(&session).await;
            }
            // Before its files are cut, which would look like an accident over
            // there. It does not have to be reachable.
            if let Ok(client) = identity.client(Some(&sender), Some(GOODBYE)) {
                let _ = client
                    .cancel(ProtocolType::Https, &address.host, address.port, &session)
                    .await;
            }
            stop.now(why);
        });
        self.finish_receiving(at);
    }

    /// Closes a transfer once nothing is being written any more.
    fn finish_receiving(&mut self, at: usize) {
        let receiving = &self.receiving[at];
        if receiving.over.is_none() || receiving.writing > 0 {
            return;
        }
        let mut receiving = self.receiving.remove(at);
        let id = receiving.id;
        // After a stop, each file that was on its way has the same reason.
        let result = receiving.over.take().expect("checked above");
        let received = self.put_away(&receiving, &result);
        if result.is_ok() {
            let mut failed: Vec<(String, Failure)> = receiving
                .failed
                .into_iter()
                .filter_map(|(id, why)| Some((receiving.files.get(&id)?.0.name(), why)))
                .collect();
            failed.sort_by(|a, b| a.0.cmp(&b.0));
            for (name, why) in failed {
                self.failed(id, name, why);
            }
        }
        if let Some(transfer) = self.transfer(id) {
            transfer.bytes.done = receiving.progress.bytes();
            transfer.received = received;
        }
        self.finish(id, result);
    }

    /// Closes the folders of a transfer, and writes down what the next one of
    /// this device needs. Gives what is on the disk.
    fn put_away(&mut self, receiving: &Receiving, result: &Result<(), Failure>) -> Vec<PathBuf> {
        let mut received = Vec::new();
        let mut folders = Vec::new();
        for landing in &receiving.landings {
            let landed = landing.close();
            received.extend(landed.received);
            folders.extend(landed.folders);
            let landing = landing.clone();
            tokio::task::spawn_blocking(move || landing.sync());
        }
        if let Some(diary) = &receiving.diary {
            let arrived = receiving.arrived.iter();
            let arrived = arrived.filter_map(|id| Some(Rest::of(&receiving.files.get(id)?.0)));
            // The user stopped it, or has something to decide first.
            let is_wanted = !matches!(result, Err(Failure::Cancelled | Failure::NoRoom { .. }));
            diary.end(&folders, &arrived.collect(), is_wanted);
        }
        if receiving.alone {
            let device = &receiving.peer.fingerprint;
            let bytes = receiving.progress.bytes();
            let counted = self.known.take(device, bytes, SystemTime::now());
            self.report(counted);
        }
        received
    }
}

fn is_new(line: &Line) -> bool {
    line.here == Here::New
}
