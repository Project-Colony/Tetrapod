//! The icon beside the clock and the notifications: what they say, and what a
//! click on them does.

use super::{Answer, App, Message, cards};
use crate::NAME;
use crate::desktop::{About, Choice, Face, Notice, Said};
use crate::engine::state::{Direction, Offer, Phase, Request, Standing, Transfer};
use crate::engine::{Door, Engine, Event};
use crate::i18n::{t, t_with};
use crate::screens::{self, preferences::door_label};
use crate::wording;
use iced::Task;

impl App {
    pub(super) fn desk_said(&mut self, said: Said) -> Task<Message> {
        match said {
            Said::Icon(is_seen) => {
                self.has_icon = is_seen;
                Task::none()
            }
            Said::NoButtons => {
                self.no_buttons = true;
                // The one that waits has not been seen by anyone.
                if self.state.request.is_some() && !self.focused {
                    self.come_forward()
                } else {
                    Task::none()
                }
            }
            Said::Open => self.come_forward(),
            // What it was about is on a card, which Preferences hides.
            Said::Chosen(_, Choice::Open) => {
                let closed = if self.page.open {
                    self.toggle_preferences()
                } else {
                    Task::none()
                };
                Task::batch([closed, self.come_forward()])
            }
            Said::OpenReceived => {
                self.show_folder(&self.received_folder());
                Task::none()
            }
            Said::Quit | Said::Chosen(_, Choice::Quit) => self.quit(),
            Said::Door(door) => {
                self.choose_door(door);
                Task::none()
            }
            Said::Moment(is_open) => self.update(Message::Moment(is_open)),
            // The notification has been read: no need to wait, as for a card
            // that comes under the hand.
            Said::Chosen(_, Choice::Accept(id)) => {
                // With what was chosen on the card, if it was open.
                if self.request_is(id) && !self.say_yes(id) {
                    return self.come_forward();
                }
                Task::none()
            }
            Said::Chosen(_, Choice::Refuse(id)) => {
                self.tell(|engine: &Engine| engine.refuse(id));
                Task::none()
            }
            Said::Chosen(_, Choice::Keep(id)) => self.update(Message::Keep(id)),
            Said::Chosen(_, Choice::Drop(id)) => self.update(Message::CancelTransfer(id)),
            Said::Chosen(About::Transfer(id), Choice::ShowFiles) if self.transfer(id).is_some() => {
                self.update(Message::ShowReceived(id))
            }
            // Its card was closed meanwhile.
            Said::Chosen(_, Choice::ShowFiles) => {
                self.show_folder(&self.received_folder());
                Task::none()
            }
            Said::Chosen(About::Transfer(id), Choice::Copy) => {
                self.update(Message::CopyReceived(id))
            }
            Said::Chosen(_, Choice::Copy) => Task::none(),
        }
    }

    /// What the icon says now. Costs nothing when it is the same.
    pub(super) fn wear_face(&self) {
        let door = self.prefs.transfers.door;
        self.desk.wear(Face {
            color: colony_ui::effective_accent(),
            state: screens::header::summary(self),
            open: t_with("tray_open", &[("name", NAME)]),
            open_received: t("tray_open_received").to_string(),
            doors: [Door::Everyone, Door::Known, Door::Nobody]
                .map(|door| door_label(door).to_string()),
            door,
            moment: match self.open_for() {
                Some(left) => {
                    let left = wording::lasting(left);
                    t_with("door_close_now", &[("time", &left)])
                }
                None => t("door_moment").to_string(),
            },
            is_open: self.open_for().is_some(),
            quit: t("quit").to_string(),
        });
    }

    /// Tells an event outside of the window, when the user is not in front of
    /// it.
    pub(super) fn announce(&mut self, event: &Event) -> Task<Message> {
        // A device that is accepted without a question is always told.
        let always = matches!(event, Event::AcceptedAlone { .. });
        if self.is_in_front() && !always {
            return Task::none();
        }
        if let Event::Asked(request) = event {
            if self.no_buttons {
                return self.come_forward();
            }
            self.desk.show(asked(request));
            return Task::none();
        }
        if let Some(notice) = notice(event) {
            self.desk.show(notice);
        }
        Task::none()
    }

    /// A request is gone: its notification tells what came of it, or goes too.
    pub(super) fn follow_request(&self, id: u64) {
        let begun = self.transfer(id).filter(|_| !self.is_in_front());
        if let Some(transfer) = begun {
            if !transfer.is_over() {
                self.desk.show(started(transfer, String::new()));
            }
            return;
        }
        // One that nobody answered is told in the same place.
        let is_missed = self.missed.iter().any(|missed| missed.request.id == id);
        if !is_missed || self.is_in_front() {
            self.desk.take_back(About::Transfer(id));
        }
    }

    /// A parcel has keys or passwords in it, and the card that asks about them is
    /// not seen.
    pub(super) fn announce_secrets(&self, transfer: &Transfer) {
        if self.is_in_front() {
            return;
        }
        let name = [("name", transfer.peer.name.as_str())];
        self.desk.show(Notice {
            about: About::Transfer(transfer.id),
            title: t_with("secrets_asked", &name),
            body: wording::secrets(&transfer.secrets),
            choices: Vec::new(),
            waits: false,
        });
    }

    /// The other device wants its PIN, and the card that asks for it is not
    /// seen.
    pub(super) fn announce_pin(&self) {
        let waits = |one: &&Transfer| matches!(one.phase, Phase::Pin { .. });
        if let Some(transfer) = self.state.transfers.iter().find(waits) {
            let name = [("name", transfer.peer.name.as_str())];
            self.desk.show(Notice {
                about: About::Transfer(transfer.id),
                title: t_with("pin_asked", &name),
                body: t("pin_asked_desc").to_string(),
                choices: Vec::new(),
                waits: false,
            });
        }
    }
}

/// The question, with its two buttons, unless something has to be read first.
fn asked(request: &Request) -> Notice {
    let name = request.from.name.as_str();
    let (title, mut body) = match &request.offer {
        Offer::Text(_) => (t_with("asks_text", &[("name", name)]), String::new()),
        Offer::Files {
            files, folder, old, ..
        } => {
            let answer = Answer::default();
            let taken = answer.taken(files);
            let (what, size) = wording::offer(&taken);
            let folder = wording::destination(&taken, folder, old, answer.completes(request));
            let vars = [("name", name), ("what", &what)];
            let vars_body = [("size", &*size), ("folder", &folder)];
            let body = [
                Some(t_with("size_into", &vars_body)),
                wording::already(files),
                wording::odd(files),
                wording::refused_files(files),
                request.because.map(wording::because),
            ];
            let body: Vec<String> = body.into_iter().flatten().collect();
            (t_with("asks_files", &vars), body.join("\n"))
        }
    };
    let is_warned = screens::cards::is_warned(request);
    let code = request.from.fingerprint.code();
    match &request.standing {
        Standing::Known(_) => {}
        Standing::Unknown => {
            let guest = if request.is_guest {
                t("guest_desc")
            } else {
                ""
            };
            let who = t_with("unknown_device", &[("code", code)]);
            body = format!("{who}\n{body}\n{guest}");
        }
        Standing::Impostor { known_as } => {
            body = screens::cards::impostor_warning(known_as.as_deref());
        }
    }
    let choices = if is_warned {
        Vec::new()
    } else {
        vec![
            (Choice::Accept(request.id), t("accept").to_string()),
            (Choice::Refuse(request.id), t("refuse").to_string()),
        ]
    };
    Notice {
        about: About::Transfer(request.id),
        title,
        body: body.trim().to_string(),
        choices,
        waits: true,
    }
}

fn notice(event: &Event) -> Option<Notice> {
    let plain = |about, title, body| Notice {
        about,
        title,
        body,
        choices: Vec::new(),
        waits: false,
    };
    match event {
        Event::AcceptedAlone { transfer, goes_on } => {
            let why = if *goes_on {
                "accepted_rest"
            } else {
                "accepted_alone"
            };
            Some(started(transfer, t(why).to_string()))
        }
        Event::Finished(transfer) => finished(transfer),
        Event::Outdated(transfer) => Some(Notice {
            choices: vec![
                (Choice::Keep(transfer.id), t("keep").to_string()),
                (Choice::Drop(transfer.id), t("no_longer_send").to_string()),
            ],
            waits: true,
            ..plain(
                About::Transfer(transfer.id),
                t_with("outdated", &[("name", &transfer.peer.name)]),
                format!("{}. {}", wording::what(transfer), t("wait_outdated_desc")),
            )
        }),
        // What it says is not shown: notifications are kept by the desktop, and
        // people send passwords.
        Event::Text { from, .. } => Some(plain(
            About::Text,
            t_with("text_from", &[("name", &from.name)]),
            t("text_from_desc").to_string(),
        )),
        Event::Missed(request) => Some(plain(
            About::Transfer(request.id),
            t_with("missed", &[("name", &request.from.name)]),
            format!("{}. {}", wording::asked(request), t("missed_desc")),
        )),
        Event::Silenced(peer) => Some(plain(
            About::Trouble,
            t_with("silenced_title", &[("name", &peer.name)]),
            t("silenced_desc").to_string(),
        )),
        Event::NothingNew { peer, count } => Some(plain(
            About::Trouble,
            wording::nothing_new(&peer.name, *count as u64),
            String::new(),
        )),
        Event::TurnedAway { peer, why } => Some(plain(
            About::Trouble,
            t_with("turned_away", &[("name", &peer.name)]),
            wording::explain(why),
        )),
        Event::Trouble(why) => Some(plain(
            About::Trouble,
            NAME.to_string(),
            wording::explain(why),
        )),
        Event::Asked(_)
        | Event::Withdrawn(_)
        | Event::NotAdded { .. }
        | Event::Added { .. }
        | Event::NotFound { .. }
        | Event::Report(_) => None,
    }
}

/// Files are on their way in.
fn started(transfer: &Transfer, why: String) -> Notice {
    let what = wording::what(transfer);
    let vars = [("name", transfer.peer.name.as_str()), ("what", &what)];
    let size = [("size", &*wording::size(transfer.bytes.total))];
    let left = wording::left_here(transfer);
    let body = format!("{}\n{why}\n{left}", t_with("receiving", &size));
    Notice {
        about: About::Transfer(transfer.id),
        title: t_with("asks_files", &vars),
        body: body.trim().to_string(),
        choices: Vec::new(),
        waits: false,
    }
}

fn finished(transfer: &Transfer) -> Option<Notice> {
    let name = transfer.peer.name.as_str();
    let what = wording::what(transfer);
    let vars = [("name", name), ("what", what.as_str())];
    let is_sending = transfer.direction == Direction::Sending;
    let (title, body) = match &transfer.phase {
        Phase::Stopped(why) if cards::has_result(transfer) => {
            let key = if is_sending {
                "not_sent"
            } else {
                "not_received"
            };
            (t_with(key, &vars), wording::explain(why))
        }
        Phase::Done if transfer.files.done == 0 && is_sending => (
            t_with("result_nothing", &vars),
            t("result_nothing_desc").to_string(),
        ),
        Phase::Done => {
            let key = if is_sending { "sent" } else { "received" };
            let mut body = wording::left_here(transfer);
            if !transfer.failures.is_empty() {
                let missing = wording::missing(transfer.failures.len() as u64);
                body = format!("{missing}\n{body}");
            }
            (t_with(key, &vars), body.trim().to_string())
        }
        _ => return None,
    };
    let has_files = !is_sending && !transfer.received.is_empty();
    Some(Notice {
        about: About::Transfer(transfer.id),
        title,
        body,
        choices: if has_files {
            vec![
                (Choice::ShowFiles, t("show_folder").to_string()),
                (Choice::Copy, t("copy").to_string()),
            ]
        } else {
            Vec::new()
        },
        waits: false,
    })
}
