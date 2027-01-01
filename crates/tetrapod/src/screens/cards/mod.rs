//! What each card says, one file per family of cards. `super::panel` puts the
//! first one in the side panel of the window.

pub mod arrived;
mod confirm;
mod device;
mod exchanges;
mod parcel;
mod reach;
mod request;
pub mod trust;
pub mod waiting;
mod write;

#[cfg(test)]
pub use confirm::TAKE_AS_KNOWN;
pub use device::forget_label;
#[cfg(test)]
pub use parcel::item_control;
pub use reach::{no_rules, undo_desc};
pub use request::{impostor_warning, is_warned};

use crate::app::{App, CARD, Card, Message, Panel};
use crate::engine::state::{Direction, Transfer};
use crate::i18n::{t, t_with};
use crate::ui::Look;
use crate::ui::controls::{self, bold, cross, plain, scroll, words};
use crate::ui::deck::{HEAD, TITLE};
use crate::ui::fit::{fit, measure};
use crate::ui::look::PANEL_TEXT;
use crate::ui::plate::MARGIN;
use crate::ui::press::Press;
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::{Column, Row, column, container, row, text};
use iced::{Element, Length, Padding};

/// The cross that closes a card, for the keyboard.
pub const CLOSE: &str = "close";

/// What a card shows, and how it wants to be shown.
pub struct Sheet<'a> {
    pub content: Column<'a, Message>,
    /// Buttons that stay in sight while the content scrolls, and their height.
    pub foot: Option<(Element<'a, Message>, f32)>,
    /// A line under those buttons, as the time left of a request.
    pub last: Option<Element<'a, Message>>,
    /// What it says is a warning.
    pub warns: bool,
}

impl<'a> Sheet<'a> {
    fn new(content: Column<'a, Message>, warns: bool) -> Self {
        Self {
            content,
            foot: None,
            last: None,
            warns,
        }
    }
}

/// What the builders of cards need.
#[derive(Clone, Copy)]
pub struct Desk<'a> {
    app: &'a App,
    /// The colours and the sizes of the panel.
    look: Look,
    /// The room for the words.
    width: f32,
    /// The most a list can take.
    list: f32,
}

impl<'a> Desk<'a> {
    /// `look` is the one of the panel, `width` its room for words, `list` the
    /// most that a list can take of its height.
    pub fn new(app: &'a App, look: Look, width: f32, list: f32) -> Self {
        Self {
            app,
            look,
            width,
            list,
        }
    }

    /// What `card` says. Results are told by the journey, the waiting parcels
    /// by their own view: they have no sheet.
    pub fn sheet(&self, card: Card<'a>) -> Option<Sheet<'a>> {
        Some(match card {
            Card::Request(request) => request::view(self, request),
            Card::Pin(transfer) => write::pin(self, transfer),
            Card::Outdated(transfer) => waiting::outdated(self, transfer),
            Card::Secrets(transfer) => confirm::secrets(self, transfer),
            Card::Letter(letter) => arrived::letter(self, letter),
            Card::Missed(missed) => request::missed(self, missed),
            Card::Result(_) | Card::Panel(Panel::Waiting) => return None,
            Card::Panel(panel) => match panel {
                Panel::Parcel => parcel::view(self),
                Panel::Device(fingerprint) => device::view(self, fingerprint),
                Panel::Confirm(fingerprint) => confirm::stranger(self, fingerprint),
                Panel::Compare(fingerprint) => confirm::compare(self, fingerprint),
                Panel::Unencrypted(address) => device::unencrypted(self, address),
                Panel::Others => device::list(self),
                Panel::Write(to) => write::text(self, to.as_ref()),
                Panel::Address => reach::address(self),
                Panel::Firewall => reach::firewall(self),
                Panel::Guide => reach::guide(self),
                Panel::Report => reach::report(self),
                Panel::Identity => reach::identity(self),
                Panel::Quit => quit(self),
                Panel::Waiting => return None,
            },
        })
    }
}

impl<'a> Desk<'a> {
    /// The small line at the top of a card.
    fn above(&self, text: impl Into<String>) -> Element<'a, Message> {
        words(&self.look, text, 12.0, self.look.muted).into()
    }

    /// The name of what the card is about, in the thin letters of the design:
    /// large on one line, smaller on two when it is long.
    fn title(&self, text: &str, width: f32) -> Element<'a, Message> {
        let look = &self.look;
        let font = look.light(false);
        let large = look.px(HEAD / PANEL_TEXT).round();
        let fits = measure(text, font, large, f32::INFINITY).width <= width;
        let size = if fits {
            large
        } else {
            look.px(TITLE / PANEL_TEXT).round()
        };
        let shown = fit(text, font, size, width, 2);
        iced::widget::text(shown)
            .size(size)
            .font(font)
            .color(look.heading)
            .wrapping(text::Wrapping::WordOrGlyph)
            .into()
    }

    fn below(&self, text: impl Into<String>) -> Element<'a, Message> {
        words(&self.look, text, 12.0, self.look.muted).into()
    }

    /// With a sign: some themes have an accent close to the colour of errors.
    fn error(&self, text: impl Into<String>) -> Element<'a, Message> {
        let color = self.look.error;
        let sign = iced::widget::text(WARNING)
            .size(self.look.px(11.0).round())
            .font(colony_ui::fonts::glyph_font())
            .color(color);
        let sign = container(sign).padding(Padding::ZERO.top(self.look.px(1.5)));
        row![
            sign,
            words(&self.look, text, 12.0, color).width(Length::Fill)
        ]
        .spacing(self.look.px(8.0))
        .into()
    }

    /// A title with a cross at its end.
    fn head(&self, text: &str, close: Message) -> Element<'a, Message> {
        let room = self.width - self.look.px(24.0 + 8.0);
        let title = container(self.title(text, room)).width(Length::Fill);
        row![title, cross(&self.look, close).id(CLOSE)]
            .spacing(self.look.px(8.0))
            .into()
    }

    /// The actions at the bottom of a card.
    fn actions(
        &self,
        actions: impl IntoIterator<Item = Press<'a, Message>>,
    ) -> Element<'a, Message> {
        let actions = actions.into_iter().map(Element::from);
        let row = Row::with_children(actions)
            .spacing(self.look.px(12.0))
            .align_y(Vertical::Center)
            .wrap()
            .vertical_spacing(self.look.px(6.0));
        container(row)
            .padding(Padding::ZERO.top(self.look.px(7.0)))
            .into()
    }

    /// The same, to stay in sight: with their height, for the main button and
    /// then the others, which have these words on them. As in the design, the
    /// others come first and the main one takes the rest of the row.
    fn foot<const N: usize>(
        &self,
        labels: [&str; N],
        actions: [Press<'a, Message>; N],
    ) -> (Element<'a, Message>, f32) {
        self.foot_of(&labels, actions.into_iter().collect())
    }

    /// The same for buttons that the card counts itself.
    fn foot_of(
        &self,
        labels: &[&str],
        actions: Vec<Press<'a, Message>>,
    ) -> (Element<'a, Message>, f32) {
        let count = labels.len();
        let look = &self.look;
        let gap = look.px(12.0);
        // The buttons of "Demande", 56 points high.
        let height = look.px(56.0 / PANEL_TEXT) + 2.0 * MARGIN;
        let wide = labels.iter().enumerate().map(|(index, label)| {
            let font = if index == 0 {
                look.typo.bold
            } else {
                look.typo.medium
            };
            let size = look.px(12.0).round();
            measure(label, font, size, f32::INFINITY).width + 2.0 * (look.px(18.0) + MARGIN)
        });
        let all: f32 = wide.sum::<f32>() + gap * count.saturating_sub(1) as f32;
        let mut actions = actions.into_iter();
        let Some(main) = actions.next() else {
            return (column![].into(), 0.0);
        };
        if all <= self.width {
            let row = Row::with_children(actions.map(|button| button.height(height).into()))
                .push(main.width(Length::Fill).height(height))
                .spacing(gap)
                .align_y(Vertical::Center);
            return (row.into(), height);
        }
        // One under the other, the main one first.
        let buttons = std::iter::once(main)
            .chain(actions)
            .map(|button| button.width(Length::Fill).height(height).into());
        let column = Column::with_children(buttons).spacing(look.px(6.0));
        let height = count as f32 * height + count.saturating_sub(1) as f32 * look.px(6.0);
        (column.into(), height)
    }

    /// Words on a plate of metal with a lamp on its left edge, as the blocks of
    /// the fingerprint and of the comparison in the design.
    fn metal_block(
        &self,
        content: impl Into<Element<'a, Message>>,
        lamp: iced::Color,
    ) -> Element<'a, Message> {
        let look = &self.look;
        let bar = container(iced::widget::space().width(3.0).height(look.px(22.0))).style(
            move |_theme| container::Style {
                background: Some(lamp.into()),
                border: iced::border::rounded(1.5),
                ..container::Style::default()
            },
        );
        let inside = row![bar, content.into()].spacing(look.px(12.0));
        let [top, bottom, lit, _] = crate::ui::plate::metal(look);
        let (strong, heading) = (look.strong, look.heading);
        container(inside)
            .padding(Padding::from([look.px(14.0), look.px(16.0)]))
            .width(Length::Fill)
            .style(move |_theme| {
                let metal = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI * 0.9))
                    .add_stop(0.0, top)
                    .add_stop(1.0, bottom);
                let (edge, width) = if strong {
                    (heading, 1.5)
                } else {
                    (iced::Color { a: 0.22, ..lit }, 1.0)
                };
                container::Style {
                    background: Some(iced::Background::Gradient(metal.into())),
                    border: iced::border::rounded(20).color(edge).width(width),
                    shadow: iced::Shadow {
                        color: iced::Color::from_rgba(
                            0.0,
                            0.0,
                            0.0,
                            if strong { 0.0 } else { 0.45 },
                        ),
                        offset: iced::Vector::new(0.0, 8.0),
                        blur_radius: 20.0,
                    },
                    ..container::Style::default()
                }
            })
            .into()
    }

    /// Lines with the spacing of the design.
    fn column(&self) -> Column<'a, Message> {
        Column::new().spacing(self.look.px(4.0)).width(self.width)
    }

    /// A list that scrolls when it is long.
    fn scrolled(&self, list: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        self.scrolled_to(list, self.list)
    }

    /// The same for lines of one height, of which none is cut in two.
    fn lines(&self, list: impl Into<Element<'a, Message>>, line: f32) -> Element<'a, Message> {
        self.scrolled_to(list, (self.list / line).floor().max(1.0) * line)
    }

    fn scrolled_to(
        &self,
        list: impl Into<Element<'a, Message>>,
        most: f32,
    ) -> Element<'a, Message> {
        container(container(scroll(&self.look, list)).max_height(most))
            .padding(Padding::ZERO.bottom(self.look.px(4.0)))
            .into()
    }

    /// The height of a line of text of this size.
    fn line(&self, size: f32) -> f32 {
        self.look.px(size).round() * 1.3
    }
}

/// The sign in front of what went wrong.
const WARNING: &str = "\u{f071}";

fn quit<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = &desk.look;
    let transfers = &desk.app.state.transfers;
    let runs = |direction| {
        let mut running = transfers.iter().filter(|one| one.is_running());
        running.any(|one| one.direction == direction)
    };
    // The names, each once, and how many there are of these.
    let lost = |is_text: bool| {
        let lost = transfers.iter().filter(|one| one.ends_with_us());
        let lost: Vec<_> = lost.filter(|one| one.text.is_some() == is_text).collect();
        let mut names: Vec<String> = Vec::new();
        for one in &lost {
            if !names.contains(&one.peer.name) {
                names.push(one.peer.name.clone());
            }
        }
        (names, lost.len())
    };
    let ((texts, text_count), (files, file_count)) = (lost(true), lost(false));
    let title = if transfers.iter().any(Transfer::is_running) {
        "quit_title"
    } else if text_count == 1 && file_count == 0 {
        "quit_title_text"
    } else {
        "quit_title_waiting"
    };
    let coming = runs(Direction::Receiving).then(|| desk.below(t("quit_receiving")));
    let going = runs(Direction::Sending).then(|| desk.below(t("quit_sending")));
    let texts = (text_count > 0).then(|| desk.below(wording::lost_texts(&texts, text_count)));
    let files = (file_count > 0).then(|| {
        let names = [("names", &*wording::some_of(&files))];
        desk.below(t_with("quit_unkept", &names))
    });
    let content = desk
        .column()
        .push(bold(look, t(title), 18.0, look.heading))
        .push(coming)
        .push(going)
        .push(texts)
        .push(files)
        .push(desk.actions([
            // Enter alone stops nothing.
            controls::pill(look, t("quit_continue"), Some(Message::ClosePanel)).id(CARD),
            plain(look, t("quit_now"), Some(Message::QuitNow)),
        ]));
    Sheet::new(content, false)
}
