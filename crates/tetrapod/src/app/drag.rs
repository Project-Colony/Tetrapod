//! What is dragged over the window, as a machine without a window: from what the
//! compositor says to one thing that landed at one place.

use super::{App, LONGEST_DRAFT, Message, OnPress, Panel, Spot};
use crate::desktop::given::{Given, Why};
use crate::engine::{Engine, Fingerprint, Post};
use crate::i18n::t;
use crate::screens::devices::{self, Under};
use crate::wording;
use iced::widget::text_editor;
use iced::{Point, Task};
use std::path::PathBuf;

/// What the compositor says about a drag. Each has a number of its own.
#[derive(Debug, Clone, PartialEq)]
pub enum Dragged {
    /// Whether something can be dropped on the window at all.
    Able(bool),
    /// It came over the window, nobody knows where.
    Over(u64),
    At(u64, Point),
    /// It left. After a drop, this is said too.
    Away(u64),
    Dropped(u64),
    /// What it is made of, before the drop or after it.
    Holds(u64, Given),
}

/// The drag that is over the window, and the dropped ones whose content is not
/// there yet.
#[derive(Debug, Default)]
pub struct Drags {
    over: Option<Over>,
    fallen: Vec<Over>,
}

#[derive(Debug)]
struct Over {
    number: u64,
    /// `None` until it moves. Hyprland says first that it is in the middle of
    /// the window, wherever it is.
    at: Option<Point>,
    holds: Option<Given>,
}

/// Something that was dropped, and where.
#[derive(Debug, PartialEq)]
pub struct Landed {
    pub at: Option<Point>,
    pub given: Given,
}

impl Drags {
    /// Whether something is held over the window.
    pub fn is_over(&self) -> bool {
        self.over.is_some()
    }

    /// Where it is held.
    pub fn at(&self) -> Option<Point> {
        self.over.as_ref()?.at
    }

    /// Whether what is held is a text, once that is known.
    pub fn is_text(&self) -> bool {
        let holds = self.over.as_ref().and_then(|over| over.holds.as_ref());
        matches!(holds, Some(Given::Text(_)))
    }

    pub fn hear(&mut self, dragged: Dragged) -> Option<Landed> {
        match dragged {
            Dragged::Able(true) => {}
            // The window is gone, and what was over it.
            Dragged::Able(false) => self.over = None,
            Dragged::Over(number) => {
                self.over = Some(Over {
                    number,
                    at: None,
                    holds: None,
                });
            }
            Dragged::At(number, at) => {
                if let Some(over) = self.held(number) {
                    over.at = Some(at);
                }
            }
            Dragged::Away(number) => {
                self.over.take_if(|over| over.number == number);
            }
            Dragged::Dropped(number) => {
                let over = self.over.take_if(|over| over.number == number)?;
                match over.holds {
                    Some(given) => return Some(Landed { at: over.at, given }),
                    None => self.fallen.push(over),
                }
            }
            Dragged::Holds(number, given) => {
                if let Some(over) = self.held(number) {
                    over.holds = Some(given);
                    return None;
                }
                let mut fallen = self.fallen.iter();
                let at = fallen.position(|over| over.number == number)?;
                let at = self.fallen.remove(at).at;
                return Some(Landed { at, given });
            }
        }
        None
    }

    fn held(&mut self, number: u64) -> Option<&mut Over> {
        self.over.as_mut().filter(|over| over.number == number)
    }
}

/// Where files can be dropped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DropsOn {
    /// Nothing tells of a drop.
    #[default]
    Nothing,
    /// The window hears of files, and not of the place: X11, Windows and macOS.
    Window,
    Devices,
}

fn post(paths: Vec<PathBuf>) -> Post {
    Post {
        paths,
        ..Post::default()
    }
}

impl App {
    /// Files or a text are held over the window.
    pub fn is_dragging(&self) -> bool {
        self.dragging || self.drags.is_over()
    }

    /// What is under them.
    pub fn held_over(&self) -> Option<Under> {
        self.drags.at().map(|at| devices::under(self, at))
    }

    /// Whether what is held is a text.
    pub fn holds_text(&self) -> bool {
        self.drags.is_text()
    }

    pub(super) fn dragged(&mut self, dragged: Dragged) -> Task<Message> {
        match dragged {
            Dragged::Able(true) => self.drops_on = DropsOn::Devices,
            // X11 has no such thing, and tells of files in its own way.
            Dragged::Able(false) if self.drops_on == DropsOn::Devices => {
                self.drops_on = DropsOn::Nothing;
            }
            _ => {}
        }
        let Some(Landed { at, given }) = self.drags.hear(dragged) else {
            return Task::none();
        };
        let under = at.map_or(Under::Nothing, |at| devices::under(self, at));
        match given {
            Given::Files { paths, left } => {
                let landed = self.drop_files(paths, under);
                Task::batch([landed, self.tell_left(left)])
            }
            // Dragged, it is a text that was selected, more than a file.
            Given::Text(text) | Given::Path { text, .. } => self.drop_text(text, under),
            Given::Nothing(why) => self.nothing_given(why),
        }
    }

    /// A known device gets them at once, or when it is back. Any other one is
    /// asked about first, and elsewhere they join the parcel.
    fn drop_files(&mut self, paths: Vec<PathBuf>, under: Under) -> Task<Message> {
        let Under::Spot(spot) = under else {
            let count = paths.len() as u64;
            self.add(paths);
            // The radar is out of sight.
            return if self.page.open {
                self.say(wording::added(count))
            } else {
                Task::none()
            };
        };
        match spot {
            Spot::Device(device) if self.is_known(&device) => {
                self.tell(|engine| engine.post(device, post(paths)));
                Task::none()
            }
            Spot::Device(device) => {
                self.held = paths;
                self.open(Panel::Confirm(device))
            }
            // They can go nowhere from there. The card says why, and they wait in
            // the parcel.
            spot @ (Spot::Unencrypted(_) | Spot::Others(_)) => {
                self.add(paths);
                self.press(&spot)
            }
        }
    }

    fn drop_text(&mut self, text: String, under: Under) -> Task<Message> {
        match under {
            Under::Spot(Spot::Device(device)) if self.is_known(&device) => {
                self.tell(|engine| engine.send_text(device, text));
                Task::none()
            }
            Under::Spot(Spot::Device(device)) => {
                self.write_down(text);
                self.open(Panel::Write(Some(device)))
            }
            _ => {
                self.write_down(text);
                self.open(Panel::Write(None))
            }
        }
    }

    /// Whether `text` can join what is written already. Says it when it cannot.
    pub(super) fn fits(&mut self, text: &str) -> bool {
        let fits = self.draft.text().len() + text.len() <= LONGEST_DRAFT;
        if !fits {
            self.fail(t("given_too_long").to_string());
        }
        fits
    }

    /// Puts a text after what is written already.
    pub(super) fn write_down(&mut self, text: String) {
        if !self.fits(&text) {
            return;
        }
        self.draft
            .perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
        if self.has_draft() {
            self.draft
                .perform(text_editor::Action::Edit(text_editor::Edit::Enter));
        }
        let text = text_editor::Edit::Paste(text.into());
        self.draft.perform(text_editor::Action::Edit(text));
    }

    /// Says how many of a list are not files of this computer.
    pub(super) fn tell_left(&mut self, left: usize) -> Task<Message> {
        if left > 0 {
            self.fail(wording::not_here(left as u64));
        }
        Task::none()
    }

    pub(super) fn nothing_given(&mut self, why: Why) -> Task<Message> {
        let key = match why {
            Why::Empty => return self.say(t("nothing_copied").to_string()),
            Why::Elsewhere => "given_elsewhere",
            Why::TooLong => "given_too_long",
            Why::TooSlow => "given_too_slow",
            Why::Unreadable => "given_unreadable",
        };
        self.fail(t(key).to_string());
        Task::none()
    }

    /// What a drop on a device would do.
    pub fn on_drop(&self, device: &Fingerprint) -> OnPress {
        if !self.is_known(device) {
            OnPress::Look
        } else if self.holds_text() {
            OnPress::SendText
        } else {
            OnPress::SendFiles
        }
    }

    /// The files of the card that asks go to its device.
    pub(super) fn send_held(&mut self, device: Fingerprint) {
        let paths = std::mem::take(&mut self.held);
        self.panel = None;
        if !paths.is_empty() {
            self.tell(|engine: &Engine| engine.post(device, post(paths)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Dragged::{At, Away, Dropped, Holds, Over};

    const HERE: Point = Point::new(846.0, 154.0);

    fn files() -> Given {
        Given::Files {
            paths: vec!["/a".into()],
            left: 0,
        }
    }

    /// What landed, one after the other.
    fn hear(all: Vec<Dragged>) -> (Vec<Landed>, Drags) {
        let mut drags = Drags::default();
        let landed = all.into_iter().filter_map(|one| drags.hear(one)).collect();
        (landed, drags)
    }

    fn landed(at: Option<Point>, given: Given) -> Landed {
        Landed { at, given }
    }

    #[test]
    fn a_drop_lands_where_the_hand_was() {
        let (all, drags) = hear(vec![Over(1), Holds(1, files()), At(1, HERE), Dropped(1)]);
        assert_eq!(all, [landed(Some(HERE), files())]);
        assert!(!drags.is_over());
        // The compositor says that it left, once it was dropped.
        let (all, _) = hear(vec![
            Over(1),
            At(1, HERE),
            Dropped(1),
            Away(1),
            Holds(1, files()),
        ]);
        assert_eq!(all, [landed(Some(HERE), files())]);
    }

    #[test]
    fn a_drop_without_a_move_has_no_place() {
        let (all, _) = hear(vec![Over(1), Holds(1, files()), Dropped(1)]);
        assert_eq!(all, [landed(None, files())]);
    }

    #[test]
    fn what_goes_away_does_not_land() {
        let (all, drags) = hear(vec![
            Over(1),
            At(1, HERE),
            Holds(1, files()),
            Away(1),
            Dropped(1),
            Holds(1, files()),
        ]);
        assert_eq!(all, []);
        assert!(!drags.is_over() && drags.at().is_none());
    }

    #[test]
    fn a_second_drag_does_not_take_what_the_first_one_held() {
        let text = Given::Text("two".to_string());
        // The first one was dropped, and its program is slow.
        let there = Point::new(1.0, 2.0);
        let (all, _) = hear(vec![
            Over(1),
            At(1, HERE),
            Dropped(1),
            Over(2),
            At(2, there),
            Holds(2, text.clone()),
            Holds(1, files()),
            Dropped(2),
        ]);
        assert_eq!(
            all,
            [
                landed(Some(HERE), files()),
                landed(Some(there), text.clone())
            ]
        );
        // The first one went on elsewhere, and is read too late.
        let (all, drags) = hear(vec![Over(1), At(1, HERE), Over(2), Holds(1, files())]);
        assert_eq!(all, []);
        assert!(drags.is_over() && drags.at().is_none(), "it has not moved");
    }

    #[test]
    fn a_window_that_closes_holds_nothing() {
        let (_, drags) = hear(vec![Over(1), At(1, HERE), Dragged::Able(false)]);
        assert!(!drags.is_over());
    }
}
