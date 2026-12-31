//! The transfers that are over here and that their device may still wait for,
//! because it was not there to hear it. It takes nothing else meanwhile, so it
//! is told as soon as it answers, and before anything new is offered to it.

use super::{Hub, Note};
use crate::engine::fingerprint::Fingerprint;
use crate::engine::send;
use crate::engine::shelf::{Open, Unclosed};
use std::net::Ipv4Addr;
use std::time::SystemTime;

/// The most that are remembered. A device that never comes back leaves its own.
const MOST: usize = 50;

pub(super) struct Goodbye {
    left: Unclosed,
    /// When it was last tried, or found on the disk.
    tried: SystemTime,
    is_running: bool,
    /// It answered, and may not have listened: this computer has another
    /// address. Only what it takes next can prove that it is closed.
    was_heard: bool,
}

impl Hub {
    pub(super) fn read_unclosed(&mut self) {
        let now = SystemTime::now();
        let left = self.shelf.read_unclosed().into_iter();
        self.unclosed = left
            .map(|left| Goodbye {
                left,
                tried: now,
                is_running: false,
                was_heard: false,
            })
            .collect();
    }

    /// Nobody will send the rest: the device must not wait for it.
    pub(super) fn leave_unclosed(&mut self, to: Fingerprint, open: Open) {
        if self.unclosed.len() >= MOST {
            self.unclosed.remove(0);
        }
        self.unclosed.push(Goodbye {
            left: Unclosed { to, open },
            tried: SystemTime::now(),
            is_running: false,
            was_heard: false,
        });
        self.write_unclosed();
        self.say_goodbye(self.unclosed.len() - 1);
    }

    /// Tells the devices that have answered since the last try.
    pub(super) fn say_goodbyes(&mut self) {
        for at in 0..self.unclosed.len() {
            let goodbye = &self.unclosed[at];
            let links = self.links(&goodbye.left.to);
            let answered = links.iter().filter_map(|link| link.answered).max();
            let is_over = goodbye.is_running || goodbye.was_heard;
            if !is_over && answered > Some(goodbye.tried) {
                self.say_goodbye(at);
            }
        }
    }

    fn say_goodbye(&mut self, at: usize) {
        let goodbye = &mut self.unclosed[at];
        goodbye.tried = SystemTime::now();
        goodbye.is_running = true;
        let Unclosed { to, open } = goodbye.left.clone();
        let (identity, notes) = (self.identity.clone(), self.notes.clone());
        self.goodbyes.spawn(async move {
            let was_heard = send::close_open(&identity, &to, &open).await;
            let session = open.session;
            let _ = notes.send(Note::Goodbye { session, was_heard });
        });
    }

    pub(super) fn goodbye_said(&mut self, session: &str, was_heard: bool) {
        let mut all = self.unclosed.iter();
        let Some(at) = all.position(|one| one.left.open.session == session) else {
            return;
        };
        let addresses = self.own_addresses();
        let goodbye = &mut self.unclosed[at];
        goodbye.is_running = false;
        goodbye.was_heard = was_heard;
        if was_heard && goodbye.left.open.from == addresses {
            self.unclosed.remove(at);
            self.write_unclosed();
        }
    }

    /// Where the devices see this computer now.
    pub(super) fn own_addresses(&self) -> Vec<Ipv4Addr> {
        let cards = self.computer.cards().into_iter();
        let mut addresses: Vec<_> = cards.map(|card| card.address).collect();
        addresses.sort_unstable();
        addresses
    }

    /// What `device` may still wait for.
    pub(super) fn unclosed_at(&self, device: &Fingerprint) -> impl Iterator<Item = &Open> {
        let all = self.unclosed.iter().map(|one| &one.left);
        all.filter(move |left| left.to == *device)
            .map(|left| &left.open)
    }

    /// It takes something new, so it waits for nothing old. Or it is forgotten.
    pub(super) fn all_closed_at(&mut self, device: &Fingerprint) {
        let count = self.unclosed.len();
        self.unclosed.retain(|one| one.left.to != *device);
        if self.unclosed.len() != count {
            self.write_unclosed();
        }
    }

    fn write_unclosed(&mut self) {
        let all: Vec<_> = self.unclosed.iter().map(|one| one.left.clone()).collect();
        let written = self.shelf.write_unclosed(&all);
        self.report(written);
    }
}
