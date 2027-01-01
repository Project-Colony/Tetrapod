//! The card in the corner. Several things can want it; one is shown, and the
//! edge of the next one is seen behind.

use super::App;
use crate::engine::state::{Device, Direction, Peer, Phase, Request, Transfer, Wait};
use crate::engine::{Failure, Fingerprint};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::SystemTime;

/// A card that the user opened.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Panel {
    /// What is ready to go.
    Parcel,
    Device(Fingerprint),
    /// Files were dropped on a device that is not known: do they go?
    Confirm(Fingerprint),
    /// The signs to compare with another screen.
    Compare(Fingerprint),
    /// A device without encryption, by its address.
    Unencrypted(String),
    /// Every device, as a list.
    Others,
    /// A text to send, to a device or to the one that will be pressed.
    Write(Option<Fingerprint>),
    Address,
    Firewall,
    /// Why nothing is found, in a window without room beside the radar.
    Guide,
    /// What to send to someone who helps.
    Report,
    /// The certificate cannot be read.
    Identity,
    /// Quitting would stop a transfer.
    Quit,
    /// The parcels that wait for their device.
    Waiting,
}

/// A text that arrived. It lives in memory only.
#[derive(Debug, Clone)]
pub struct Letter {
    pub from: Peer,
    pub text: Arc<str>,
    pub copied: bool,
}

impl Letter {
    pub fn new(from: Peer, text: Arc<str>) -> Self {
        Self {
            from,
            text,
            copied: false,
        }
    }
}

/// A request that nobody answered in time.
#[derive(Debug, Clone)]
pub struct Missed {
    pub request: Request,
    pub when: Option<SystemTime>,
}

impl Missed {
    pub fn new(request: Request, when: Option<SystemTime>) -> Self {
        Self { request, when }
    }
}

/// What a card is about.
#[derive(Debug, Clone, Copy)]
pub enum Card<'a> {
    Request(&'a Request),
    Pin(&'a Transfer),
    /// A parcel has waited for a week.
    Outdated(&'a Transfer),
    /// There are keys or passwords in a parcel.
    Secrets(&'a Transfer),
    Panel(&'a Panel),
    Missed(&'a Missed),
    Letter(&'a Letter),
    Result(&'a Transfer),
}

impl Card<'_> {
    /// The same for the same card, whatever it says now.
    pub fn key(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        match self {
            Self::Request(request) => (0, request.id).hash(&mut hasher),
            Self::Pin(transfer) => (1, transfer.id).hash(&mut hasher),
            Self::Panel(panel) => (2, panel).hash(&mut hasher),
            Self::Letter(letter) => (3, Arc::as_ptr(&letter.text).addr()).hash(&mut hasher),
            Self::Result(transfer) => (4, transfer.id).hash(&mut hasher),
            Self::Outdated(transfer) => (5, transfer.id).hash(&mut hasher),
            Self::Missed(missed) => (6, missed.request.id).hash(&mut hasher),
            Self::Secrets(transfer) => (7, transfer.id).hash(&mut hasher),
        }
        hasher.finish()
    }
}

/// Whether the end of a transfer is told on a card. What was sent well is told
/// under its device, and what the user stopped is not told at all.
pub fn has_result(transfer: &Transfer) -> bool {
    match &transfer.phase {
        Phase::Done => {
            transfer.direction == Direction::Receiving
                || !transfer.is_whole()
                || !transfer.renewed.is_empty()
        }
        Phase::Stopped(why) => *why != Failure::Cancelled,
        _ => false,
    }
}

impl App {
    /// The cards, the one to show first.
    pub fn cards(&self) -> Vec<Card<'_>> {
        let transfers = &self.state.transfers;
        let request = self.state.request.iter().map(Card::Request);
        let pins = transfers
            .iter()
            .filter_map(|transfer| match transfer.phase {
                Phase::Pin { .. } => Some(Card::Pin(transfer)),
                Phase::Waiting(Wait::Outdated) => Some(Card::Outdated(transfer)),
                Phase::Waiting(Wait::Secrets) => Some(Card::Secrets(transfer)),
                _ => None,
            });
        let panel = self.panel.iter().map(Card::Panel);
        let (over, under) = if self.is_request_behind() {
            (Some(panel), None)
        } else {
            (None, Some(panel))
        };
        let letters = self.letters.iter().map(Card::Letter);
        let results = transfers.iter().filter(|one| has_result(one));
        over.into_iter()
            .flatten()
            .chain(request)
            .chain(pins)
            .chain(under.into_iter().flatten())
            .chain(letters)
            .chain(self.missed.iter().map(Card::Missed))
            .chain(results.map(Card::Result))
            .collect()
    }

    /// The user opened something else before answering.
    pub fn is_request_behind(&self) -> bool {
        self.request_behind && self.panel.is_some() && self.state.request.is_some()
    }

    pub fn device(&self, fingerprint: &Fingerprint) -> Option<&Device> {
        let mut devices = self.state.devices.iter();
        devices.find(|device| device.fingerprint == *fingerprint)
    }

    fn transfers_with(
        &self,
        fingerprint: &Fingerprint,
    ) -> impl DoubleEndedIterator<Item = &Transfer> {
        let transfers = self.state.transfers.iter();
        transfers.filter(move |one| one.peer.fingerprint == *fingerprint)
    }

    /// The transfer that runs with a device.
    pub fn trip_with(&self, fingerprint: &Fingerprint) -> Option<&Transfer> {
        self.transfers_with(fingerprint)
            .find(|one| one.is_running())
    }

    /// The parcels that wait for a device, the first to leave first.
    pub fn waiting_for(&self, fingerprint: &Fingerprint) -> Vec<&Transfer> {
        let transfers = self.transfers_with(fingerprint);
        transfers.filter(|one| one.wait().is_some()).collect()
    }

    /// The one that runs, else the one that waits, else the last one that ended
    /// and is still told.
    pub fn last_trip(&self, fingerprint: &Fingerprint) -> Option<&Transfer> {
        let running = self.trip_with(fingerprint);
        let first = running.or_else(|| self.waiting_for(fingerprint).first().copied());
        first.or_else(|| self.transfers_with(fingerprint).next_back())
    }
}
