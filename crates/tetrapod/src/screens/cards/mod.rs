//! The card in the corner of the radar, one file per family of cards.

mod arrived;
mod confirm;
mod device;
mod exchanges;
mod parcel;
mod reach;
mod request;
pub mod trust;
mod waiting;
mod write;

pub use device::forget_label;
pub use reach::{no_rules, undo_desc};
pub use request::{impostor_warning, is_warned};

use crate::app::{App, CARD, Card, Message, Panel};
use crate::engine::state::{Direction, Transfer};
use crate::i18n::{t, t_with};
use crate::ui::arrive::Arrive;
use crate::ui::controls::{self, bold, cross, plain, scroll, title, words};
use crate::ui::fit::measure;
use crate::ui::press::Press;
use crate::ui::{Look, Plan};
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::{Column, Row, column, container, opaque, row, sensor, space};
use iced::{Element, Length, Padding, Point, Rectangle, border};

/// The margin inside a card, in the size of the text.
const SIDE: f32 = 20.0;

/// What a card shows, and how it wants to be shown.
struct Sheet<'a> {
    content: Column<'a, Message>,
    /// Buttons that stay in sight while the content scrolls, and their height.
    foot: Option<(Element<'a, Message>, f32)>,
    /// What it says is a warning.
    warns: bool,
}

/// What the builders of cards need.
#[derive(Clone, Copy)]
struct Desk<'a> {
    app: &'a App,
    /// The colours of the card.
    look: Look,
    /// The room for the words.
    width: f32,
    /// The most a list can take.
    list: f32,
    plan: Plan,
}

/// Whether the card has a list or a long text.
fn is_wide(app: &App, plan: &Plan, card: Card<'_>) -> bool {
    match card {
        Card::Request(request) => app.answer.details || request::is_long(request),
        Card::Result(transfer) => !transfer.failures.is_empty(),
        // Beside its items, which move away from no one.
        Card::Panel(Panel::Parcel) => parcel::has_list(app, plan),
        Card::Panel(Panel::Quit | Panel::Confirm(_))
        | Card::Pin(_)
        | Card::Outdated(_)
        | Card::Missed(_) => false,
        Card::Panel(_) | Card::Letter(_) | Card::Secrets(_) => true,
    }
}

/// Whether the card would cover devices.
pub fn needs_room(app: &App) -> bool {
    let has_devices = !app.state.devices.is_empty() || !app.state.unencrypted.is_empty();
    let cards = app.cards();
    let plan = Plan::new(app.size, &Look::current(app.size));
    let is_wide = |first: &Card<'_>| is_wide(app, &plan, *first);
    has_devices && cards.first().is_some_and(is_wide)
}

/// Where the card is, once it was drawn.
pub fn place(app: &App, plan: &Plan) -> Option<Rectangle> {
    app.cards().first()?;
    let size = app.card_size?;
    let (right, bottom) = plan.card_margins();
    let corner = Point::new(
        app.size.width - right - size.width,
        app.size.height - bottom - size.height,
    );
    Some(Rectangle::new(corner, size))
}

pub fn view<'a>(app: &'a App, look: &Look, plan: &Plan) -> Option<Element<'a, Message>> {
    let cards = app.cards();
    let first = *cards.first()?;
    let is_wide = is_wide(app, plan, first);
    let width = plan.card_width(is_wide);
    let (right, bottom) = plan.card_margins();
    // A list takes what the rest of the card, the longest one, leaves in the
    // window.
    let rest = match first {
        Card::Result(transfer) if !transfer.renewed.is_empty() => 310.0,
        Card::Result(_) => 260.0,
        _ => 220.0,
    };
    let above = if plan.narrow {
        plan.name_height(look)
    } else {
        14.0
    };
    let most = app.size.height - bottom - above;
    let room = most - look.px(rest);
    let desk = Desk {
        app,
        look: look.over(look.body),
        width: width - 2.0 * look.px(SIDE),
        list: room.min(app.size.height * 0.45).max(look.px(60.0)),
        plan: *plan,
    };
    let sheet = match first {
        Card::Request(request) => request::view(&desk, request),
        Card::Pin(transfer) => write::pin(&desk, transfer),
        Card::Outdated(transfer) => waiting::outdated(&desk, transfer),
        Card::Secrets(transfer) => confirm::secrets(&desk, transfer),
        Card::Letter(letter) => arrived::letter(&desk, letter),
        Card::Missed(missed) => request::missed(&desk, missed),
        Card::Result(transfer) => arrived::result(&desk, transfer),
        Card::Panel(panel) => match panel {
            Panel::Parcel => parcel::view(&desk),
            Panel::Device(fingerprint) => device::view(&desk, fingerprint),
            Panel::Confirm(fingerprint) => confirm::stranger(&desk, fingerprint),
            Panel::Compare(fingerprint) => confirm::compare(&desk, fingerprint),
            Panel::Unencrypted(address) => device::unencrypted(&desk, address),
            Panel::Others => device::list(&desk),
            Panel::Write(to) => write::text(&desk, to.as_ref()),
            Panel::Address => reach::address(&desk),
            Panel::Firewall => reach::firewall(&desk),
            Panel::Guide => reach::guide(&desk),
            Panel::Report => reach::report(&desk),
            Panel::Identity => reach::identity(&desk),
            Panel::Quit => quit(&desk),
        },
    };

    let padding = Padding {
        top: look.px(19.0),
        right: look.px(SIDE),
        bottom: look.px(14.0),
        left: look.px(SIDE),
    };
    let (foot, below) = match sheet.foot {
        Some((foot, height)) => (Some(foot), height),
        None => (None, 0.0),
    };
    let above = match foot {
        Some(_) => padding.bottom(look.px(4.0)),
        None => padding,
    };
    // The whole card scrolls in a window too low for it.
    // Its mark begins under the round corner.
    let corner = look.px(10.0);
    let above = above.top(above.top - corner);
    let content = scroll(&desk.look, container(sheet.content).padding(above))
        .width(width)
        .height(Length::Shrink);
    let foot = foot.map(|foot| container(foot).padding(padding.top(0.0)));
    let room = (most - below - foot.as_ref().map_or(0.0, |_| padding.bottom)).max(0.0);
    let content = container(content)
        .padding(Padding::ZERO.top(corner))
        .max_height(room);
    let content = column![content].push(foot);
    let card = controls::card(look, content, sheet.warns)
        .width(width)
        .max_height(most);
    // The edge of the next card.
    let behind = (cards.len() > 1).then(|| {
        let fill = crate::ui::look::mix(look.ground, look.body, 0.55);
        let radius = look.px(12.0).min(18.0);
        container(space().height(look.px(8.0)))
            .width(width - look.px(32.0))
            .style(move |_theme| container::Style {
                background: Some(fill.into()),
                border: border::rounded(border::top(radius)),
                ..container::Style::default()
            })
    });
    let stacked = column![].push(behind).push(card).align_x(iced::Center);
    // Files can be held over it.
    let stacked = sensor(opaque(stacked))
        .on_show(Message::CardSize)
        .on_resize(Message::CardSize);
    Some(
        container(Arrive::new(first.key(), stacked))
            .padding(Padding::ZERO.right(right).bottom(bottom))
            .align_right(Length::Fill)
            .align_bottom(Length::Fill)
            .into(),
    )
}

impl<'a> Desk<'a> {
    /// The small line at the top of a card.
    fn above(&self, text: impl Into<String>) -> Element<'a, Message> {
        words(&self.look, text, 13.0, self.look.muted).into()
    }

    /// The name of what the card is about.
    fn title(&self, text: &str, width: f32) -> Element<'a, Message> {
        title(&self.look, text, 18.0, self.look.heading, width, 2).into()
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
        row![title, cross(&self.look, close)]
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

    /// The same, to stay in sight: with their height, for a pill and then plain
    /// buttons that have these words on them.
    fn foot<const N: usize>(
        &self,
        labels: [&str; N],
        actions: [Press<'a, Message>; N],
    ) -> (Element<'a, Message>, f32) {
        let look = &self.look;
        let gap = look.px(12.0);
        let mut rows = 1.0;
        let mut taken = 0.0;
        for (index, label) in labels.into_iter().enumerate() {
            // As `pill` and `plain` draw them.
            let (font, side) = match index {
                0 => (look.typo.bold, 19.0),
                _ => (look.typo.regular, 16.0),
            };
            let size = look.px(13.0).round();
            let words = measure(label, font, size, f32::INFINITY).width;
            let button = words + 2.0 * look.px(side);
            if taken > 0.0 && taken + gap + button > self.width {
                rows += 1.0;
                taken = 0.0;
            }
            taken += button + if taken > 0.0 { gap } else { 0.0 };
        }
        let height = look.px(7.0) + rows * look.px(32.0) + (rows - 1.0) * look.px(6.0);
        (self.actions(actions), height)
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
    Sheet {
        foot: None,
        content,
        warns: false,
    }
}
