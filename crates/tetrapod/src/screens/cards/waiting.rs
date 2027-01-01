//! The parcels that wait for a device: why, and what the user can do.

use super::{Desk, Sheet};
use crate::app::{CARD, Message};
use crate::engine::state::{Transfer, Wait};
use crate::i18n::{t, t_with};
use crate::ui::controls::{cross, one_line, outline, pill, plain, title};
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::{Column, container, row};
use iced::{Element, Length};

/// The parcels shown one by one. The others are counted.
const MOST: usize = 20;

/// The first of them with all that is known of it, then the others.
pub fn list<'a>(desk: &Desk<'a>, waiting: &[&'a Transfer]) -> Option<Element<'a, Message>> {
    let look = &desk.look;
    let (first, others) = waiting.split_first()?;
    let id = first.id;
    // Its turn comes when another one is over.
    let hurry = (!matches!(first.wait(), Some(Wait::Turn | Wait::Secrets)))
        .then(|| pill(look, t("try_now"), Some(Message::Hurry(id))).id(CARD));
    let cancel = Message::CancelTransfer(id);
    // Alone, it has an outline, which stands under the words as they do.
    let button = if hurry.is_some() { plain } else { outline };
    let cancel = button(look, t("cancel"), Some(cancel));
    let room = desk.width - look.px(24.0 + 6.0);
    let lines = others.iter().take(MOST).map(|parcel| {
        let words = one_line(look, &sized(parcel), 12.0, look.text, room);
        row![
            container(words).width(Length::Fill),
            cross(look, Message::CancelTransfer(parcel.id)),
        ]
        .spacing(look.px(6.0))
        .align_y(Vertical::Center)
        .into()
    });
    let rest = others.len().saturating_sub(MOST) as u64;
    let rest = (rest > 0).then(|| desk.below(wording::others(rest)));
    let others = (!others.is_empty()).then(|| {
        let lines = Column::with_children(lines).push(rest);
        Column::new()
            .push(desk.below(t("then_these")))
            .push(desk.scrolled(lines))
    });
    let column = Column::new()
        .push(title(
            look,
            &sized(first),
            13.0,
            look.heading,
            desk.width,
            2,
        ))
        .push(desk.below(why(first)))
        .push(first.wait().and_then(|wait| after(desk, first, wait)))
        .push(unkept(desk, first))
        .push(desk.actions(hurry.into_iter().chain([cancel])))
        .push(others)
        .spacing(look.px(4.0));
    Some(column.into())
}

/// How long a parcel that waits for its device is still kept.
pub fn kept(app: &crate::app::App, parcel: &Transfer) -> Option<String> {
    if parcel.wait() != Some(Wait::Away) || parcel.text.is_some() || parcel.unkept.is_some() {
        return None;
    }
    let left = parcel.kept_until?.duration_since(app.now?).ok()?;
    Some(wording::kept_for(left))
}

/// "Vacances, 64 Mo".
pub fn sized(parcel: &Transfer) -> String {
    let what = wording::what(parcel);
    if parcel.text.is_some() || parcel.bytes.total == 0 {
        return what;
    }
    let size = wording::size(parcel.bytes.total);
    t_with("parcel_total", &[("files", &what), ("size", &size)])
}

/// Why it waits, and what makes it leave.
fn why(parcel: &Transfer) -> String {
    let name = ("name", parcel.peer.name.as_str());
    let Some(wait) = parcel.wait() else {
        return String::new();
    };
    let key = match wait {
        Wait::Turn => "wait_turn_desc",
        Wait::Busy => "wait_busy_desc",
        Wait::Stuck => "wait_stuck_desc",
        Wait::Blocked => "wait_blocked_desc",
        Wait::Outdated => "wait_outdated_desc",
        Wait::Secrets => "wait_secrets_desc",
        Wait::Away | Wait::Cut if parcel.part_done() > 0.0 => {
            let percent = wording::percent(parcel.part_done());
            let done = wording::arrived(parcel.files.done, parcel.files.total);
            let vars = [name, ("percent", &percent), ("done", &done)];
            return t_with("wait_cut_desc", &vars);
        }
        Wait::Away | Wait::Cut => "wait_away_desc",
    };
    t_with(key, &[name])
}

/// How long it is kept, and how to have no question the next time.
fn after<'a>(desk: &Desk<'a>, parcel: &Transfer, wait: Wait) -> Option<Element<'a, Message>> {
    if wait == Wait::Cut && parcel.text.is_none() {
        let name = [("name", desk.app.state.me.name.as_str())];
        return Some(desk.below(t_with("guide_favourite", &name)));
    }
    if wait != Wait::Away {
        return None;
    }
    if parcel.text.is_some() {
        return Some(desk.below(t("wait_text")));
    }
    kept(desk.app, parcel).map(|kept| desk.below(kept))
}

/// The files are not on the disk, where they should be.
fn unkept<'a>(desk: &Desk<'a>, parcel: &Transfer) -> Option<Element<'a, Message>> {
    let why = wording::explain(parcel.unkept.as_ref()?);
    Some(desk.error(t_with("wait_unkept", &[("why", &why)])))
}

/// A parcel has waited for a week: does it still have to go?
pub fn outdated<'a>(desk: &Desk<'a>, parcel: &'a Transfer) -> Sheet<'a> {
    let look = &desk.look;
    let name = [("name", parcel.peer.name.as_str())];
    let content = desk
        .column()
        .push(desk.above(t_with("outdated", &name)))
        .push(desk.title(&sized(parcel), desk.width))
        .push(desk.below(t("wait_outdated_desc")))
        .push(desk.actions([
            pill(look, t("keep"), Some(Message::Keep(parcel.id))).id(CARD),
            outline(
                look,
                t("no_longer_send"),
                Some(Message::CancelTransfer(parcel.id)),
            ),
        ]));
    Sheet {
        foot: None,
        last: None,
        content,
        warns: false,
    }
}
