//! The keyboard. Tab goes through everything that can be pressed, Enter and
//! Space press it; the rest is here. A text field keeps the keys it uses.

use super::{App, Message, Panel, Spot};
use crate::screens;
use crate::ui::focus;
use iced::Task;
use iced::keyboard::key::{Code, Physical};
use iced::keyboard::{Event, Key, key::Named};

const DIGITS: [Code; 9] = [
    Code::Digit1,
    Code::Digit2,
    Code::Digit3,
    Code::Digit4,
    Code::Digit5,
    Code::Digit6,
    Code::Digit7,
    Code::Digit8,
    Code::Digit9,
];

impl App {
    pub(super) fn key(&mut self, event: Event) -> Task<Message> {
        if let Event::ModifiersChanged(modifiers) = event {
            self.shift = modifiers.shift();
        }
        let Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            repeat,
            ..
        } = event
        else {
            return Task::none();
        };
        if key == Key::Named(Named::Tab) && !modifiers.command() && !modifiers.alt() {
            return focus::step(!modifiers.shift());
        }
        if repeat {
            return Task::none();
        }
        // The letter, not its place: these are named after a letter.
        let letter = key.to_latin(physical_key).map(|it| it.to_ascii_lowercase());
        if modifiers.command() {
            let message = match (letter, modifiers.shift()) {
                (Some(','), _) => Message::TogglePreferences,
                (Some('o'), false) => Message::PickFiles,
                (Some('o'), true) => Message::PickFolders,
                (Some('v'), _) => Message::Paste,
                (Some('z'), _) => match self.notice.as_ref().and_then(|one| one.undo.clone()) {
                    Some(undo) => Message::TakeBack(undo),
                    None => return Task::none(),
                },
                (Some('t'), _) => Message::Open(Panel::Write(None)),
                (Some('l'), _) => Message::Open(Panel::Others),
                (Some('n'), _) => Message::Open(Panel::Address),
                (Some('w'), _) => Message::Leave,
                (Some('q'), _) => Message::Quit,
                _ => return Task::none(),
            };
            return self.act(message);
        }
        if modifiers.alt() {
            // Not to a card that is out of sight.
            let in_front = self.request_in_front();
            let request = self.state.request.as_ref();
            let Some(request) = request.filter(|request| in_front == Some(request.id)) else {
                return Task::none();
            };
            let id = request.id;
            return match letter {
                Some('a') if !screens::cards::is_warned(request) => self.act(Message::Yes(id)),
                Some('r') => self.act(Message::No(id)),
                _ => Task::none(),
            };
        }
        match key {
            Key::Named(Named::Escape) => self.back(),
            Key::Named(Named::F5) => self.act(Message::Search),
            Key::Named(_) | Key::Unidentified => Task::none(),
            Key::Character(_) => self.go_to_device(physical_key),
        }
    }

    /// Escape closes one thing at a time. It never answers a request.
    fn back(&mut self) -> Task<Message> {
        if self.notice.is_some() {
            return self.act(Message::DismissNotice);
        }
        if self.page.open {
            return self.act(Message::TogglePreferences);
        }
        if self.panel.is_some() {
            return self.act(Message::ClosePanel);
        }
        if !self.picked.is_empty() {
            self.picked.clear();
            return Task::none();
        }
        if self.state.request.is_some() {
            return Task::none();
        }
        if self.letters.front().is_some() {
            return self.act(Message::CloseLetter);
        }
        if !self.missed.is_empty() {
            return self.act(Message::CloseMissed);
        }
        let mut transfers = self.state.transfers.iter();
        match transfers.find(|one| super::cards::has_result(one)) {
            Some(result) => self.act(Message::Dismiss(result.id)),
            None => Task::none(),
        }
    }

    /// A digit puts the keyboard on a device, without sending anything. By
    /// place: a French keyboard needs Shift for its digits.
    fn go_to_device(&self, physical: Physical) -> Task<Message> {
        match self.reached_by(physical) {
            Some(spot) => focus::on(control(&spot)),
            None => Task::none(),
        }
    }

    /// The device of a digit, in the order of the plates.
    pub(super) fn reached_by(&self, physical: Physical) -> Option<Spot> {
        let digit = DIGITS
            .iter()
            .position(|digit| Physical::Code(*digit) == physical)?;
        if self.page.open {
            return None;
        }
        let look = crate::ui::Look::current(self.size);
        screens::plates::layout(self, &look)
            .spots
            .get(digit)
            .cloned()
    }
}

/// The name of a device for the keyboard.
pub fn control(spot: &Spot) -> String {
    match spot {
        Spot::Device(fingerprint) => format!("device-{}", fingerprint.as_str()),
        Spot::Unencrypted(address) => format!("plain-{address}"),
        Spot::Others(_) => "others".to_string(),
    }
}
