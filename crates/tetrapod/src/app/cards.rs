//! The card in the corner. Several things can want it; one is shown, and the
//! edge of the next one is seen behind.

use super::App;
use crate::engine::state::{Device, Direction, Peer, Phase, Request, Transfer};
use crate::engine::{Failure, Fingerprint};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// A card that the user opened.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Panel {
    /// What is ready to go.
    Parcel,
    Device(Fingerprint),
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

/// What a card is about.
#[derive(Debug, Clone, Copy)]
pub enum Card<'a> {
    Request(&'a Request),
    Pin { transfer: &'a Transfer, wrong: bool },
    Panel(&'a Panel),
    Letter(&'a Letter),
    Result(&'a Transfer),
}

impl Card<'_> {
    /// The same for the same card, whatever it says now.
    pub fn key(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        match self {
            Self::Request(request) => (0, request.id).hash(&mut hasher),
            Self::Pin { transfer, .. } => (1, transfer.id).hash(&mut hasher),
            Self::Panel(panel) => (2, panel).hash(&mut hasher),
            Self::Letter(letter) => (3, Arc::as_ptr(&letter.text).addr()).hash(&mut hasher),
            Self::Result(transfer) => (4, transfer.id).hash(&mut hasher),
        }
        hasher.finish()
    }
}

/// Whether the end of a transfer is told on a card. What was sent well is told
/// under its device, and what the user stopped is not told at all.
pub fn has_result(transfer: &Transfer) -> bool {
    match &transfer.phase {
        Phase::Done => transfer.direction == Direction::Receiving || !transfer.is_whole(),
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
                Phase::Pin { wrong } => Some(Card::Pin { transfer, wrong }),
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

    /// The transfer that runs with a device.
    pub fn trip_with(&self, fingerprint: &Fingerprint) -> Option<&Transfer> {
        let mut transfers = self.state.transfers.iter();
        transfers.find(|one| one.peer.fingerprint == *fingerprint && !one.is_over())
    }

    /// The one that runs, or the last one that ended and is still told.
    pub fn last_trip(&self, fingerprint: &Fingerprint) -> Option<&Transfer> {
        self.trip_with(fingerprint).or_else(|| {
            let mut transfers = self.state.transfers.iter().rev();
            transfers.find(|one| one.peer.fingerprint == *fingerprint)
        })
    }
}
