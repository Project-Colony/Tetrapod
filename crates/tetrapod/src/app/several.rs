//! Sending to several devices: Shift with a click or with Enter picks them, then
//! a press on one of them sends to all.

use super::App;
use crate::engine::Fingerprint;
use crate::engine::state::Fate;

impl App {
    /// Only known devices, as for one click.
    pub(super) fn can_pick(&self, device: &Fingerprint) -> bool {
        self.is_known(device)
    }

    pub(super) fn pick(&mut self, device: Fingerprint) {
        match self.picked.iter().position(|one| *one == device) {
            Some(at) => {
                self.picked.remove(at);
            }
            None => self.picked.push(device),
        }
    }

    /// Those that left the row of devices, or whose certificate is now in doubt, are no
    /// longer picked.
    pub(super) fn forget_picked(&mut self) {
        let mut picked = std::mem::take(&mut self.picked);
        picked.retain(|device| self.can_pick(device));
        self.picked = picked;
    }

    /// There are files or a text to send.
    pub fn has_something(&self) -> bool {
        self.is_writing() || (self.has_files() && self.state.parcel.fate == Fate::Ready)
    }

    pub(super) fn send_to_all(&mut self) {
        if !self.has_something() {
            return;
        }
        let text = self.is_writing().then(|| self.draft.text());
        for device in std::mem::take(&mut self.picked) {
            match &text {
                Some(text) => self.tell(|engine| engine.send_text(device, text.clone())),
                None => self.tell(|engine| engine.send(device)),
            }
        }
        self.panel = None;
    }
}
