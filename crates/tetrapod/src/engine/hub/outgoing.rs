//! Sending, seen from the engine: one [`Errand`] per device, and what it says.

use super::Hub;
use crate::engine::address::Address;
use crate::engine::failure::Failure;
use crate::engine::fingerprint::Fingerprint;
use crate::engine::link::Link;
use crate::engine::progress::{Progress, Speed};
use crate::engine::send::{Cargo, Errand, News};
use crate::engine::state::{Count, Direction, Peer, Phase, Standing, Transfer};
use crate::engine::stop::Stop;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::SystemTime;
use tokio::sync::mpsc;

/// A transfer on its way out.
pub(super) struct Sending {
    pub(super) id: u64,
    peer: Peer,
    stop: Stop,
    pins: mpsc::UnboundedSender<String>,
    pub(super) progress: Arc<Progress>,
    pub(super) speed: Speed,
    /// The address of the device and the name it gave to the transfer: with
    /// both, it can stop it.
    session: Option<(String, String)>,
    /// Where it answered.
    address: Option<Address>,
}

impl Hub {
    pub(super) fn send_parcel(&mut self, to: Fingerprint) {
        self.send(to, Cargo::Files(self.parcel.chosen()));
    }

    pub(super) fn send_text(&mut self, to: Fingerprint, text: String) {
        self.send(to, Cargo::Text(text.into()));
    }

    pub(super) fn send_again(&mut self, id: u64) {
        let over = self.transfer(id).filter(|transfer| transfer.is_over());
        if let Some(to) = over.map(|transfer| transfer.peer.fingerprint.clone())
            && let Some(cargo) = self.cargoes.get(&id).cloned()
        {
            self.dismiss(id);
            self.send(to, cargo);
        }
    }

    fn send(&mut self, to: Fingerprint, cargo: Cargo) {
        let Some(peer) = self.peer(&to) else {
            return;
        };
        let id = self.new_id();
        let stop = Stop::default();
        let progress = Arc::new(Progress::new());
        let (pins, typed_pins) = mpsc::unbounded_channel();
        self.transfers.push(Transfer {
            id,
            direction: Direction::Sending,
            peer: peer.clone(),
            title: String::new(),
            text: match &cargo {
                Cargo::Text(text) => Some(text.clone()),
                Cargo::Files(_) => None,
            },
            files: Count::default(),
            bytes: Count::default(),
            speed: None,
            silent: None,
            phase: Phase::Preparing,
            failures: Vec::new(),
            folder: None,
            received: Vec::new(),
        });
        self.sending.push(Sending {
            id,
            peer,
            stop: stop.clone(),
            pins,
            progress: progress.clone(),
            speed: Speed::default(),
            session: None,
            address: None,
        });
        self.cargoes.insert(id, cargo.clone());
        let errand = Errand {
            id,
            identity: self.identity.clone(),
            me: self.introduction(),
            addresses: self.addresses_of(&to),
            to,
            cargo,
            pins: typed_pins,
            progress,
            stop,
            notes: self.notes.clone(),
            patience: self.patience,
        };
        tokio::spawn(errand.run());
    }

    pub(super) fn pin(&mut self, id: u64, pin: String) {
        if let Some(sending) = self.sending.iter().find(|sending| sending.id == id) {
            let _ = sending.pins.send(pin);
        }
    }

    pub(super) fn stop_sending(&mut self, id: u64, why: Failure) {
        if let Some(sending) = self.sending.iter().find(|sending| sending.id == id) {
            sending.stop.now(why);
        }
    }

    /// The device stops a transfer, by the name it gave to it. Only from the
    /// address the files go to: anyone can send this.
    pub(super) fn stopped_by_peer(&mut self, host: &str, session: &str) {
        // A host name says nothing about the address; the name of the transfer
        // alone, random and told to nobody else, has to do.
        let comes_from = |known: &str| known == host || known.parse::<IpAddr>().is_err();
        let asked = self.sending.iter().find(|sending| {
            let known = sending.session.as_ref();
            known.is_some_and(|(host, name)| name == session && comes_from(host))
        });
        if let Some(sending) = asked {
            sending.stop.now(Failure::CancelledByPeer);
        }
    }

    pub(super) fn sending_news(&mut self, id: u64, news: News) {
        let Some(at) = self.sending.iter().position(|sending| sending.id == id) else {
            return;
        };
        match news {
            News::Phase(phase) => {
                if let Some(transfer) = self.transfer(id) {
                    transfer.phase = phase;
                }
            }
            News::Load {
                title,
                files,
                bytes,
            } => {
                if let Some(transfer) = self.transfer(id) {
                    transfer.title = title;
                    transfer.files.total = files;
                    transfer.bytes.total = bytes;
                }
            }
            News::Taken(bytes) => {
                if let Some(transfer) = self.transfer(id) {
                    transfer.bytes.total = bytes;
                }
            }
            News::Tried { address, answered } => {
                let peer = &self.sending[at].peer.fingerprint;
                self.radar.tried(peer, address.clone(), answered);
                if answered {
                    self.sending[at].address = Some(address);
                }
            }
            News::Session { host, session } => {
                self.sending[at].session = Some((host, session));
            }
            News::FileSent => {
                if let Some(transfer) = self.transfer(id) {
                    transfer.files.done += 1;
                }
            }
            News::FileFailed { name, why } => self.failed(id, name, why),
            News::Over(result) => {
                let sending = self.sending.remove(at);
                if let Some(transfer) = self.transfer(id) {
                    transfer.bytes.done = sending.progress.bytes();
                }
                // The user chose it and it said yes. One that has the name of
                // another keeps its warning until it is chosen for good.
                let standing = self.standing(&sending.peer.fingerprint, &sending.peer.name);
                if result.is_ok() && standing == Standing::Unknown {
                    let link = sending.address.map(|address| Link {
                        answered: Some(SystemTime::now()),
                        ..Link::to(address)
                    });
                    self.remember(&sending.peer, None, link);
                }
                self.finish(id, result);
                let is_whole = self.transfer(id).is_some_and(|sent| sent.is_whole());
                if let (true, Some(Cargo::Files(went))) = (is_whole, self.cargoes.get(&id)) {
                    self.parcel.arrived(went);
                }
            }
        }
    }
}
