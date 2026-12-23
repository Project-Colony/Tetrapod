//! Keeping the computer awake while something travels: one lock for all the
//! transfers, from the first to the last.

use super::{Hub, Note};
use crate::engine::computer::Awake;
use crate::engine::state::Phase;

#[derive(Default)]
pub(super) enum Lock {
    #[default]
    None,
    /// Asked for. The answer can come once nothing travels any more.
    Asked,
    /// `None` where the computer cannot be asked.
    Held(#[expect(dead_code, reason = "held for what its end does")] Option<Awake>),
}

impl Hub {
    /// Takes the lock or lets go of it. Costs nothing when nothing changed.
    pub(super) fn mind_sleep(&mut self) {
        let travels = self.transfers.iter().any(|transfer| {
            // The user can take an hour to find a PIN.
            let is_paused = matches!(transfer.phase, Phase::Pin { .. });
            transfer.is_running() && !is_paused
        });
        match self.lock {
            Lock::None if travels => {
                self.lock = Lock::Asked;
                let (asked, notes) = (self.computer.stay_awake(), self.notes.clone());
                tokio::spawn(async move {
                    let _ = notes.send(Note::Awake(asked.await));
                });
            }
            Lock::Held(_) if !travels => self.lock = Lock::None,
            _ => {}
        }
    }

    pub(super) fn awake(&mut self, lock: Option<Awake>) {
        self.lock = Lock::Held(lock);
    }
}
