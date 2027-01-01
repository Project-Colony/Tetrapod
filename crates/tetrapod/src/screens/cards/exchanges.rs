//! The last exchanges with a device, on its card. One that is pressed shows what
//! can be done with its files.

use super::{Desk, Sheet};
use crate::app::{Act, CARD, Message, Panel};
use crate::engine::memory::{Exchange, Outcome};
use crate::engine::state::{Device, Direction};
use crate::i18n::{t, t_with};
use crate::ui::controls::{line, link, one_line, outline, words};
use crate::ui::look::mix;
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::{Column, column, container, row, space};
use iced::{Element, Length, Padding};

pub fn view<'a>(desk: &Desk<'a>, device: &'a Device) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let id = &device.fingerprint;
    let back = Message::Open(Panel::Device(id.clone()));
    let lines = device
        .exchanges
        .iter()
        .map(|one| exchange(desk, device, one));
    let has_any = !device.exchanges.is_empty();
    let list = has_any.then(|| {
        // As `line` draws the two of each.
        let height = desk.line(13.0) + desk.line(11.0) + 2.0 * look.px(6.0);
        desk.lines(Column::with_children(lines), height)
    });
    let nothing = (!has_any).then(|| {
        let key = if app.prefs.transfers.remembers {
            "exchanges_none"
        } else {
            "exchanges_off"
        };
        desk.below(t(key))
    });
    let clear = has_any.then(|| {
        let clear = Message::ClearExchanges(id.clone());
        link(look, t("exchanges_clear"), clear)
    });
    let content = desk
        .column()
        .push(desk.head(&device.name, Message::ClosePanel))
        .push(desk.below(t("exchanges_title")))
        .push(list)
        .push(nothing)
        .push(
            row![outline(look, t("back"), Some(back)).id(CARD)]
                .push(clear)
                .spacing(look.px(14.0))
                .align_y(Vertical::Center),
        )
        .spacing(look.px(6.0));
    Sheet {
        foot: None,
        last: None,
        content,
        warns: false,
    }
}

fn exchange<'a>(desk: &Desk<'a>, device: &'a Device, one: &'a Exchange) -> Element<'a, Message> {
    let look = &desk.look;
    let app = desk.app;
    let side = look.px(8.0);
    let sign = look.px(14.0);
    let room = desk.width - 2.0 * side - sign - look.px(8.0) - look.px(8.0);
    let is_sent = one.direction == Direction::Sending;
    let color = match one.outcome {
        Outcome::Whole | Outcome::NotNeeded | Outcome::Cancelled => look.muted,
        Outcome::Partly => look.warning,
        Outcome::Refused | Outcome::CancelledThere | Outcome::Failed => look.error,
    };
    let when = wording::since(app.now, one.when);
    let detail = format!("{}, {when}", wording::outcome(one));
    let arrow = words(
        look,
        if is_sent { "\u{2192}" } else { "\u{2190}" },
        13.0,
        look.muted,
    );
    let text = row![
        container(arrow).width(sign),
        column![
            one_line(look, &wording::exchanged(one), 13.0, look.heading, room),
            one_line(look, &detail, 11.0, color, room),
        ],
    ]
    .spacing(look.px(8.0));
    let is_open = app.past.chosen == Some(one.id);
    let choose = Message::ChooseExchange(device.fingerprint.clone(), one.id);
    let line = line(look, text, choose);
    if !is_open {
        return line.into();
    }
    let actions: Element<'a, Message> = match app.past.is_there {
        None => space().height(look.px(24.0)).into(),
        Some(false) => desk.below(t("exchange_gone")),
        Some(true) => {
            let act = |key, act| link(look, t(key), Message::Exchange(act));
            // What was cut here would leave without the rest.
            let again = (is_sent && !one.is_cut_short).then(|| act("send_again", Act::Send));
            row![]
                .push(again)
                .push(act("show_folder", Act::Show))
                .push(act("copy", Act::Copy))
                .spacing(look.px(12.0))
                .wrap()
                .vertical_spacing(0.0)
                .into()
        }
    };
    let fill = mix(look.ground, look.accent, 0.07);
    let actions = container(actions).padding(
        Padding::ZERO
            .left(side + sign + look.px(8.0))
            .bottom(look.px(4.0)),
    );
    container(column![line, actions])
        .width(Length::Fill)
        .style(move |_theme| container::Style {
            background: Some(fill.into()),
            border: iced::border::rounded(8),
            ..container::Style::default()
        })
        .into()
}

/// The way to them, with their number.
pub fn way<'a>(desk: &Desk<'a>, device: &Device) -> Option<Element<'a, Message>> {
    let count = device.exchanges.len() as u64;
    let open = Message::OpenExchanges(device.fingerprint.clone());
    let label = t_with("exchanges_open", &[("count", &wording::number(count))]);
    (count > 0).then(|| link(&desk.look, label, open).into())
}
