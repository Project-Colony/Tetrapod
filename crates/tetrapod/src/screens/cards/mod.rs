//! The card in the corner of the radar, one file per family of cards.

mod arrived;
mod device;
mod parcel;
mod reach;
mod request;
mod write;

pub use request::is_warned;

use crate::app::{App, CARD, Card, Message, Panel};
use crate::i18n::{t, t_with};
use crate::ui::arrive::Arrive;
use crate::ui::controls::{self, Sign, bold, plain, scroll, sign, title, words};
use crate::ui::press::Press;
use crate::ui::{Look, Plan};
use iced::alignment::Vertical;
use iced::widget::{Column, Row, column, container, opaque, row, space};
use iced::{Element, Length, Padding, border};

/// The margin inside a card, in the size of the text.
const SIDE: f32 = 20.0;

/// What a card shows, and how it wants to be shown.
struct Sheet<'a> {
    content: Column<'a, Message>,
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
}

pub fn view<'a>(app: &'a App, look: &Look, plan: &Plan) -> Option<Element<'a, Message>> {
    let cards = app.cards();
    let first = *cards.first()?;
    let is_wide = match first {
        Card::Request(_) => app.answer.details || is_long(app),
        Card::Panel(Panel::Quit) | Card::Pin { .. } | Card::Result(_) => false,
        Card::Panel(_) | Card::Letter(_) => true,
    };
    let width = plan.card_width(is_wide);
    let (right, bottom) = plan.card_margins();
    let desk = Desk {
        app,
        look: look.over(look.body),
        width: width - 2.0 * look.px(SIDE),
        // A device above the card stays in sight.
        list: (app.size.height * 0.21).max(look.px(60.0)),
    };
    let sheet = match first {
        Card::Request(request) => request::view(&desk, request),
        Card::Pin { transfer, wrong } => write::pin(&desk, transfer, wrong),
        Card::Letter(letter) => arrived::letter(&desk, letter),
        Card::Result(transfer) => arrived::result(&desk, transfer),
        Card::Panel(panel) => match panel {
            Panel::Parcel => parcel::view(&desk),
            Panel::Device(fingerprint) => device::view(&desk, fingerprint),
            Panel::Unencrypted(address) => device::unencrypted(&desk, address),
            Panel::Others => device::list(&desk),
            Panel::Write(to) => write::text(&desk, to.as_ref()),
            Panel::Address => reach::address(&desk),
            Panel::Firewall => reach::firewall(&desk),
            Panel::Guide => reach::guide(&desk),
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
    let most = app.size.height - 2.0 * bottom.min(24.0);
    // The whole card scrolls in a window too low for it.
    let content = scroll(&desk.look, container(sheet.content).padding(padding))
        .width(width)
        .height(Length::Shrink);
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
    Some(
        container(Arrive::new(first.key(), opaque(stacked)))
            .padding(Padding::ZERO.right(right).bottom(bottom))
            .align_right(Length::Fill)
            .align_bottom(Length::Fill)
            .into(),
    )
}

/// The question does not fit on the small card of the design.
fn is_long(app: &App) -> bool {
    app.state
        .request
        .as_ref()
        .is_some_and(|request| is_warned(request) || request.problem.is_some())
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

    fn error(&self, text: impl Into<String>) -> Element<'a, Message> {
        words(&self.look, text, 12.0, self.look.error).into()
    }

    /// A title with a cross at its end.
    fn head(&self, text: &str, close: Message) -> Element<'a, Message> {
        self.title_with(text, sign(&self.look, Sign::Cross, close))
    }

    /// A title with a sign at its end.
    fn title_with(&self, text: &str, sign: Press<'a, Message>) -> Element<'a, Message> {
        let room = self.width - self.look.px(24.0 + 8.0);
        let title = container(self.title(text, room)).width(Length::Fill);
        row![title, sign].spacing(self.look.px(8.0)).into()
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

    /// Lines with the spacing of the design.
    fn column(&self) -> Column<'a, Message> {
        Column::new().spacing(self.look.px(4.0)).width(self.width)
    }

    /// A list that scrolls when it is long.
    fn scrolled(&self, list: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        container(scroll(&self.look, list))
            .max_height(self.list)
            .into()
    }

    /// Commands or a text of another program, to read and to copy.
    fn sample(&self, text: String) -> Element<'a, Message> {
        let look = self.look;
        let text = words(&look, text, 11.0, look.heading).width(Length::Fill);
        let most = self.app.size.height * 0.3;
        container(container(scroll(&look, text)).max_height(most))
            .padding(look.px(9.0))
            .width(Length::Fill)
            .style(move |_theme| container::Style {
                background: Some(controls::field_fill(&look).into()),
                border: border::rounded(8),
                ..container::Style::default()
            })
            .into()
    }
}

fn quit<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = &desk.look;
    let content = desk
        .column()
        .push(bold(look, t("quit_title"), 18.0, look.heading))
        .push(desk.below(t("quit_desc")))
        .push(desk.actions([
            controls::pill(look, t("quit_now"), Some(Message::QuitNow)),
            // Enter alone stops nothing.
            plain(look, t("quit_continue"), Some(Message::ClosePanel)).id(CARD),
        ]));
    Sheet {
        content,
        warns: false,
    }
}

/// "84 Mo, vers Téléchargements".
fn size_into(bytes: u64, folder: &std::path::Path) -> String {
    let size = crate::wording::size(bytes);
    let folder = crate::wording::folder_name(folder);
    t_with("size_into", &[("size", &size), ("folder", &folder)])
}
