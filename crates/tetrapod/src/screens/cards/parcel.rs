//! What is ready to go. Its items are around the centre of the radar; the card
//! has the total, what deserves a look before it leaves, and the list for those
//! who prefer one or have a small window.

use super::{Desk, Sheet};
use crate::app::{App, CARD, DropsOn, Message, Panel};
use crate::engine::bulk::Weight;
use crate::engine::state::{Fate, Item};
use crate::i18n::{t, t_with};
use crate::screens::devices;
use crate::ui::Plan;
use crate::ui::controls::{cross, link, one_line, outline, tick, words};
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::{Column, Row, column, container, row};
use iced::{Element, Length, Padding};

const MOST_LINES: usize = 200;

/// Whether the card has the list of the items: when the user asked for it, or the
/// radar has no room for them.
pub fn has_list(app: &App, plan: &Plan) -> bool {
    app.is_listed || devices::petals(app, plan).is_none()
}

pub fn view<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let parcel = &app.state.parcel;
    let has_petals = devices::petals(app, &desk.plan).is_some();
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
        let is_listed = has_list(app, &desk.plan);
        // The list says it beside each folder.
        let left_out = parcel.items.iter().map(|item| item.left_out.len() as u64);
        let left_out: u64 = left_out.sum();
        let left_out = (!is_listed && left_out > 0)
            .then(|| words(look, wording::left_out(left_out), 12.0, look.warning));
        let toggle = has_petals.then(|| {
            let key = if app.is_listed {
                "list_hide"
            } else {
                "list_show"
            };
            link(look, t(key), Message::ToggleList)
        });
        content = content
            .push(desk.below(total))
            .push(left_out)
            .push(secrets(desk))
            .extend(parcel.bulk().iter().map(|weight| bulk(desk, weight)))
            .push(is_listed.then(|| list(desk)))
            .push(
                row![]
                    .push(toggle)
                    .push(link(look, t("parcel_clear"), Message::EmptyParcel))
                    .spacing(look.px(14.0))
                    .wrap()
                    .vertical_spacing(0.0),
            );
    }
    // The four arms do the same, in sight as long as the parcel is open there.
    let add = (!has_petals).then(|| ways_to_add(desk));
    let no_drop = (app.drops_on == DropsOn::Nothing).then(|| desk.below(t("no_drop")));
    Sheet {
        foot: None,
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
        cross(look, Message::RemoveItem(item.id)),
    ]
    .spacing(look.px(6.0))
    .padding(Padding::from([look.px(3.0), 0.0]))
    .align_y(Vertical::Center)
    .into()
}
