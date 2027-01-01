//! What is ready to go: the total, what deserves a look before it leaves, the
//! list of the items and the ways to add more. The headline opens it.

use super::{Desk, Sheet};
use crate::app::{CARD, DropsOn, Message, Panel};
use crate::engine::bulk::Weight;
use crate::engine::state::{Fate, Item};
use crate::i18n::{t, t_with};
use crate::ui::controls::{cross, link, one_line, outline, tick, words};
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::{Column, Row, column, container, row};
use iced::{Element, Length, Padding};

const MOST_LINES: usize = 200;

pub fn view<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let parcel = &app.state.parcel;
    let mut content = desk
        .column()
        .push(desk.head(t("parcel_title"), Message::ClosePanel));
    if parcel.items.is_empty() {
        content = content.push(desk.below(t("parcel_empty")));
    } else {
        let files = wording::files(parcel.files());
        let size = wording::size(parcel.bytes());
        let key = if parcel.is_counting() {
            "parcel_counting"
        } else {
            match parcel.fate {
                Fate::Sent => "parcel_sent",
                Fate::Parked => "parcel_parked",
                Fate::Ready => "parcel_total",
            }
        };
        let total = t_with(key, &[("files", &files), ("size", &size)]);
        // The list says beside each folder what it leaves out.
        content = content
            .push(desk.below(total))
            .push(secrets(desk))
            .extend(parcel.bulk().iter().map(|weight| bulk(desk, weight)))
            .push(list(desk))
            .push(link(look, t("parcel_clear"), Message::EmptyParcel));
    }
    let add = Some(ways_to_add(desk));
    let no_drop = (app.drops_on == DropsOn::Nothing).then(|| desk.below(t("no_drop")));
    Sheet {
        foot: None,
        last: None,
        content: content.push(add).push(no_drop),
        warns: false,
    }
}

/// Said here, and asked before they leave.
fn secrets<'a>(desk: &Desk<'a>) -> Option<Element<'a, Message>> {
    let look = &desk.look;
    let secrets = desk.app.state.parcel.secrets();
    (secrets.count > 0).then(|| {
        let names = wording::secrets(&secrets);
        let text = t_with("parcel_secrets", &[("files", &names)]);
        words(look, text, 12.0, look.warning).into()
    })
}

/// "Laisser target ici (11,8 Go)".
fn bulk<'a>(desk: &Desk<'a>, weight: &Weight) -> Element<'a, Message> {
    let is_left = desk.app.state.parcel.without.contains(&weight.bulk);
    let size = wording::size(weight.bytes);
    let vars = [("folder", weight.bulk.name()), ("size", &size)];
    let label = t_with("leave_out", &vars);
    let message = Message::LeaveOut(weight.bulk, !is_left);
    tick(&desk.look, &label, is_left, message).into()
}

fn list<'a>(desk: &Desk<'a>) -> Element<'a, Message> {
    let items = &desk.app.state.parcel.items;
    let lines = items.iter().take(MOST_LINES);
    let lines = Column::with_children(lines.map(|item| line(desk, item)));
    let others = items.len().saturating_sub(MOST_LINES) as u64;
    let others = (others > 0).then(|| desk.below(wording::others(others)));
    // As `line` below draws them.
    let height = desk.line(13.0) + desk.line(11.0) + 2.0 * desk.look.px(3.0);
    desk.lines(lines.push(others), height)
}

fn ways_to_add<'a>(desk: &Desk<'a>) -> Element<'a, Message> {
    let look = &desk.look;
    let add = [
        ("arm_files", Message::PickFiles),
        ("arm_folder", Message::PickFolders),
        ("arm_paste", Message::Paste),
        ("arm_text", Message::Open(Panel::Write(None))),
    ];
    let add = add.into_iter().enumerate().map(|(index, (key, message))| {
        // Narrow enough for the four of them on one line.
        let button = outline(look, t(key), Some(message)).padding([0.0, look.px(9.0)]);
        if index == 0 { button.id(CARD) } else { button }.into()
    });
    let add = Row::with_children(add)
        .spacing(look.px(6.0))
        .wrap()
        .vertical_spacing(look.px(8.0));
    container(add)
        .padding(Padding::ZERO.top(look.px(8.0)).bottom(look.px(6.0)))
        .into()
}

/// The button that takes an item out of the parcel, for the keyboard.
pub fn item_control(item: u64) -> String {
    format!("item-{item}")
}

fn line<'a>(desk: &Desk<'a>, item: &'a Item) -> Element<'a, Message> {
    let look = &desk.look;
    let room = desk.width - look.px(24.0 + 14.0);
    let size = wording::size(item.bytes);
    let detail = if item.counting {
        t("counting").to_string()
    } else if item.folder {
        let vars = [("files", &*wording::files(item.files)), ("size", &*size)];
        t_with("parcel_total", &vars)
    } else {
        size
    };
    let left_out = (!item.left_out.is_empty()).then(|| {
        let left_out = wording::left_out(item.left_out.len() as u64);
        words(look, left_out, 11.0, look.warning)
    });
    row![
        column![
            one_line(look, &item.name, 13.0, look.heading, room),
            words(look, detail, 11.0, look.muted),
        ]
        .push(left_out)
        .width(Length::Fill),
        cross(look, Message::RemoveItem(item.id)).id(item_control(item.id)),
    ]
    .spacing(look.px(6.0))
    .padding(Padding::from([look.px(3.0), 0.0]))
    .align_y(Vertical::Center)
    .into()
}
