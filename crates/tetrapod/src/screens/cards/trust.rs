//! How a device comes in and what becomes of its folders, chosen among a few.

use super::Desk;
use crate::app::{Message, Trust};
use crate::engine::Accept;
use crate::i18n::t;
use crate::ui::Look;
use crate::ui::controls::{choice, words};
use iced::Element;
use iced::widget::{Row, column};
use std::time::SystemTime;

/// The choice that says what is left of a trust.
pub(super) fn now(desk: &Desk<'_>, accept: Accept) -> Trust {
    Trust::of(accept, desk.app.now.unwrap_or(SystemTime::UNIX_EPOCH))
}

pub fn choices<'a>(
    look: &Look,
    chosen: Trust,
    message: impl Fn(Trust) -> Message,
) -> Element<'a, Message> {
    let choices = Trust::ALL.map(|trust| {
        let label = t(match trust {
            Trust::Ask => "trust_ask",
            Trust::Day => "trust_day",
            Trust::Month => "trust_month",
            Trust::Always => "trust_always",
        });
        choice(look, label, trust == chosen, message(trust)).into()
    });
    Row::with_children(choices)
        .spacing(look.px(4.0))
        .wrap()
        .vertical_spacing(look.px(4.0))
        .into()
}

/// What becomes of a folder that a device sends again.
pub fn habit<'a>(
    look: &Look,
    completes: bool,
    message: impl Fn(bool) -> Message,
) -> Element<'a, Message> {
    let choices = [("habit_new", false), ("habit_complete", true)];
    let choices =
        choices.map(|(key, value)| choice(look, t(key), completes == value, message(value)).into());
    column![
        words(look, t("habit_title"), 12.0, look.muted),
        Row::with_children(choices)
            .spacing(look.px(4.0))
            .wrap()
            .vertical_spacing(look.px(4.0)),
    ]
    .spacing(look.px(3.0))
    .into()
}
