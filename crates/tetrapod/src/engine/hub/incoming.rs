//! Receiving, seen from the engine: the request that waits for an answer, and
//! the transfers that were accepted.

use super::{Hub, Note};
use crate::engine::address::Address;
use crate::engine::clean;
use crate::engine::failure::Failure;
use crate::engine::fingerprint::Fingerprint;
use crate::engine::journal::Step;
use crate::engine::known::Accept;
use crate::engine::landing::{self, Landing};
use crate::engine::link::Link;
use crate::engine::progress::{Progress, Speed};
use crate::engine::receive::{self, Admission, Asked, Expected};
use crate::engine::state::{
    Count, Direction, Event, Kind, Offer, Peer, Phase, Request, Standing, Transfer,
};
use crate::engine::stop::Stop;
use localsend::http::dto_v2::RegisterDtoV2;
use localsend::http::server::PeerIp;
use localsend::http::server::common::save::FileUploadTarget;
use localsend::http::server::v2::{PrepareUploadDecisionV2, ServerEventV2, SessionEndReasonV2};
use localsend::model::discovery::ProtocolType;
use localsend::model::transfer::FileDto;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::oneshot;

/// How long a sender has to hear that its transfer is stopped.
const GOODBYE: Duration = Duration::from_secs(1);

/// A request nobody has answered yet.
pub(super) struct Pending {
    shown: Request,
    /// The name of the transfer for the core.
    session: String,
    address: Address,
    files: HashMap<String, Expected>,
    answer: oneshot::Sender<PrepareUploadDecisionV2>,
    asked: Instant,
}

impl Pending {
    pub(super) fn shown(&self) -> Request {
        self.shown.clone()
    }
}

/// A transfer on its way in.
pub(super) struct Receiving {
    pub(super) id: u64,
    session: String,
    peer: Peer,
    address: Address,
    landing: Arc<Landing>,
    files: HashMap<String, Expected>,
    /// The files being written now.
    writing: usize,
    /// Those that failed so far: the sender can try some again.
    failed: HashMap<String, Failure>,
    /// Set once no other file can come.
    over: Option<Result<(), Failure>>,
    stop: Stop,
    pub(super) progress: Arc<Progress>,
    pub(super) speed: Speed,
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
                    self.tell(Event::Withdrawn(pending.shown.from));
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
        let message = receive::message(&files).map(Arc::<str>::from);
        let folder = self.folder();
        let free = landing::free(&folder);
        let bytes = receive::total(&files);
        let asked = match message {
            Some(_) => Asked::Message,
            None => Asked::Files {
                count: files.len(),
                bytes,
                free,
            },
        };
        let admission = receive::admit(self.settings.door, self.settings.limit, &standing, &asked);
        if let Admission::Refuse(why) = admission {
            tracing::info!("refused a request of {:?}: {why:?}", from.fingerprint);
            let _ = answer.send(PrepareUploadDecisionV2::Decline);
            if let Some(why) = why {
                self.journal.note(Step::TurnedAway(why.clone()));
                self.tell(Event::TurnedAway { peer: from, why });
            }
            return;
        }

        let count = files.len();
        self.journal.note(Step::Asked { files: count });
        let expected: HashMap<String, Expected> = files
            .iter()
            .map(|(id, file)| (id.clone(), Expected::new(file)))
            .collect();
        let offer = match message {
            Some(text) => Offer::Text(text),
            None => Offer::Files {
                files: receive::offered(&expected).into(),
                bytes: bytes.unwrap_or(u64::MAX),
                folder,
                free,
            },
        };
        let shown = Request {
            id: self.new_id(),
            from,
            standing,
            offer,
            since: SystemTime::now(),
            problem: None,
        };
        let pending = Pending {
            shown: shown.clone(),
            session,
            address: Address {
                host: ip.to_string(),
                port: info.port,
            },
            files: expected,
            answer,
            asked: Instant::now(),
        };
        if admission == Admission::Accept {
            let alone = self.take(pending, None);
            match alone {
                Ok(Some(id)) => {
                    if let Some(begun) = self.transfer(id).cloned() {
                        self.tell(Event::AcceptedAlone(begun));
                    }
                    return;
                }
                Ok(None) => return,
                // It could not be written: the user decides where it goes.
                Err(pending) => self.request = Some(*pending),
            }
        } else {
            self.request = Some(pending);
        }
        if let Some(pending) = &self.request {
            self.tell(Event::Asked(pending.shown()));
        }
    }

    pub(super) async fn accept(&mut self, id: u64, always: bool, folder: Option<PathBuf>) {
        let Some(pending) = self.request.take_if(|pending| pending.shown.id == id) else {
            return;
        };
        let peer = pending.shown.from.clone();
        let address = pending.address.clone();
        let is_impostor = matches!(pending.shown.standing, Standing::Impostor { .. });
        match self.take(pending, folder) {
            Ok(_) if is_impostor => {}
            Ok(_) => {
                let link = Link {
                    called: Some(SystemTime::now()),
                    called_port: self.port(),
                    ..Link::to(address)
                };
                self.remember(&peer, always.then_some(Accept::Always), Some(link));
            }
            Err(pending) => self.request = Some(*pending),
        }
    }

    /// Says yes. Gives the transfer that begins, if any, or the request back
    /// with what is in the way.
    fn take(
        &mut self,
        mut pending: Pending,
        folder: Option<PathBuf>,
    ) -> Result<Option<u64>, Box<Pending>> {
        let (count, bytes, title) = match &mut pending.shown.offer {
            Offer::Text(text) => {
                // Nothing has to travel: it is all in the request.
                let nothing = PrepareUploadDecisionV2::Accept(HashSet::new());
                if pending.answer.send(nothing).is_ok() {
                    self.tell(Event::Text {
                        from: pending.shown.from,
                        text: text.clone(),
                    });
                }
                return Ok(None);
            }
            Offer::Files {
                files,
                bytes,
                folder: into,
                free,
            } => {
                if let Some(folder) = folder {
                    *into = folder;
                }
                *free = landing::free(into);
                let title = files.first().map(|file| file.name.clone());
                (files.len() as u64, *bytes, title.unwrap_or_default())
            }
        };
        let Offer::Files { folder, free, .. } = &pending.shown.offer else {
            unreachable!("a text was handled above");
        };
        let landing = if landing::has_room(bytes, *free) {
            let mark = pending.session.chars().take(8).collect::<String>();
            Landing::open(folder, &mark, &self.places.unfinished())
        } else {
            Err(Failure::NoRoom {
                needed: bytes,
                free: free.unwrap_or(0),
            })
        };
        let landing = match landing {
            Ok(landing) => landing,
            Err(why) => {
                pending.shown.problem = Some(why);
                return Err(Box::new(pending));
            }
        };

        let all = pending.files.keys().cloned().collect();
        if pending
            .answer
            .send(PrepareUploadDecisionV2::Accept(all))
            .is_err()
        {
            // The sender has just left; the core says so too.
            landing.close();
            self.tell(Event::Withdrawn(pending.shown.from));
            return Ok(None);
        }
        let id = pending.shown.id;
        self.transfers.push(Transfer {
            id,
            direction: Direction::Receiving,
            peer: pending.shown.from.clone(),
            title,
            files: Count {
                done: 0,
                total: count,
            },
            bytes: Count {
                done: 0,
                total: bytes,
            },
            text: None,
            speed: None,
            silent: None,
            phase: Phase::Moving,
            failures: Vec::new(),
            folder: Some(landing.folder().into()),
            received: Vec::new(),
            renewed: Vec::new(),
            kept_until: None,
            ticket: None,
            was_heard: true,
            unkept: None,
        });
        self.receiving.push(Receiving {
            id,
            session: pending.session,
            peer: pending.shown.from,
            address: pending.address,
            landing: Arc::new(landing),
            files: pending.files,
            writing: 0,
            failed: HashMap::new(),
            over: None,
            stop: Stop::default(),
            progress: Arc::new(Progress::new()),
            speed: Speed::default(),
        });
        Ok(Some(id))
    }

    pub(super) fn refuse(&mut self, id: u64) {
        if let Some(pending) = self.request.take_if(|pending| pending.shown.id == id) {
            let _ = pending.answer.send(PrepareUploadDecisionV2::Decline);
        }
    }

    /// Refuses a request that nobody answers. While it waits, no other device
    /// can ask.
    pub(super) fn expire_request(&mut self) {
        let patience = self.patience.user;
        if let Some(pending) = self
            .request
            .take_if(|pending| pending.asked.elapsed() > patience)
        {
            let _ = pending.answer.send(PrepareUploadDecisionV2::Decline);
            self.tell(Event::Missed(pending.shown.from));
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
        let Some(expected) = receiving.files.get(&file).cloned() else {
            return;
        };
        receiving.writing += 1;
        receiving.progress.touch();
        let (transfer, notes) = (receiving.id, self.notes.clone());
        tokio::spawn(receive::take(
            expected,
            receiving.landing.clone(),
            receiving.progress.clone(),
            receiving.stop.clone(),
            target,
            move |result| {
                let _ = notes.send(Note::Arrived {
                    transfer,
                    file,
                    result,
                });
            },
        ));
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
                if let Some(transfer) = self.transfer(id) {
                    transfer.files.done += 1;
                }
            }
            Err(why) => {
                receiving.failed.insert(file.to_string(), why.clone());
                // Nor will there be room for the next one.
                if let Failure::NoRoom { free, .. } = why {
                    let total: u64 = receiving.files.values().map(|file| file.bytes).sum();
                    let needed = total.saturating_sub(receiving.progress.bytes());
                    self.stop_receiving(id, Failure::NoRoom { needed, free });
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
        let received = receiving.landing.close();
        // After a stop, each file that was on its way has the same reason.
        let result = receiving.over.take().expect("checked above");
        if result.is_ok() {
            let mut failed: Vec<(String, Failure)> = receiving
                .failed
                .into_iter()
                .filter_map(|(id, why)| Some((receiving.files.get(&id)?.name(), why)))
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
}
