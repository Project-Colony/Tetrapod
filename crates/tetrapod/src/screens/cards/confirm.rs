//! The questions before files leave: to a device that is not known, and with keys
//! or passwords among them. And the comparison that tells who a device is.

use super::{Desk, Sheet, request::impostor_warning};
use crate::app::{CARD, Message, Panel};
use crate::engine::Fingerprint;
use crate::engine::fingerprint::compared;
use crate::engine::state::{Standing, Transfer};
use crate::i18n::{t, t_with};
use crate::ui::controls::{bold, link, one_line, outline, pill, plain};
use crate::wording;
use iced::widget::{Column, column};

/// Files were dropped on a device that is not known.
pub fn stranger<'a>(desk: &Desk<'a>, fingerprint: &Fingerprint) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let Some(device) = app.device(fingerprint) else {
        return super::device::gone(desk);
    };
    let names = app.held.iter().map(|path| wording::file_name(path));
    let names = wording::some_of(&names.collect::<Vec<_>>());
    let doubt = match &device.standing {
        Standing::Impostor { known_as: None } => Some(t("impostor_desc").to_string()),
        Standing::Impostor { known_as } => Some(impostor_warning(known_as.as_deref())),
        _ => None,
    };
    let is_doubtful = doubt.is_some();
    let send = Some(Message::SendHeld(fingerprint.clone()));
    let no = Some(Message::ClosePanel);
    // The safe answer comes first when there is a doubt.
    let actions = if is_doubtful {
        [
            pill(look, t("do_not_send"), no).id(CARD),
            plain(look, t("send_all_the_same"), send),
        ]
    } else {
        [
            pill(look, t("send"), send).id(CARD),
            plain(look, t("cancel"), no),
        ]
    };
    let code = [("code", fingerprint.code())];
    let who = if is_doubtful {
        "impostor_device"
    } else {
        "unknown_device"
    };
    let content = desk
        .column()
        .push(desk.above(t_with("send_question", &[("name", &device.name)])))
        .push(desk.title(&names, desk.width))
        .push(desk.below(t_with(who, &code)))
        .push(match doubt {
            Some(doubt) => desk.error(doubt),
            None => desk.below(t("stranger_desc")),
        })
        .push(link(
            look,
            t("compare"),
            Message::Open(Panel::Compare(fingerprint.clone())),
        ))
        .push(desk.actions(actions));
    Sheet {
        foot: None,
        content,
        warns: is_doubtful,
    }
}

/// Keys and passwords do not leave before their names were read.
pub fn secrets<'a>(desk: &Desk<'a>, transfer: &'a Transfer) -> Sheet<'a> {
    let look = &desk.look;
    let secrets = &transfer.secrets;
    let names = secrets.names.iter();
    let lines = names.map(|name| one_line(look, name, 12.0, look.text, desk.width).into());
    let others = secrets.count.saturating_sub(secrets.names.len() as u64);
    let others = (others > 0).then(|| desk.below(wording::others(others)));
    let lines = Column::with_children(lines)
        .push(others)
        .spacing(look.px(2.0));
    let name = [("name", transfer.peer.name.as_str())];
    let content = desk
        .column()
        .push(desk.above(t_with("secrets_for", &name)))
        .push(desk.title(&wording::secrets_count(secrets.count), desk.width))
        .push(desk.scrolled(lines))
        .push(desk.below(t("secrets_desc")))
        .push(
            desk.actions([
                pill(
                    look,
                    t("do_not_send"),
                    Some(Message::CancelTransfer(transfer.id)),
                )
                .id(CARD),
                plain(
                    look,
                    t("send_all_the_same"),
                    Some(Message::LetSecretsGo(transfer.id)),
                ),
            ]),
        );
    Sheet {
        foot: None,
        content,
        warns: true,
    }
}

/// The signs that the other screen must show too.
pub fn compare<'a>(desk: &Desk<'a>, fingerprint: &Fingerprint) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let me = &app.state.me;
    let (Some(device), Some(own)) = (app.device(fingerprint), &me.fingerprint) else {
        return super::device::gone(desk);
    };
    let (start, end) = compared(own, fingerprint);
    let vars = [("name", device.name.as_str()), ("me", me.name.as_str())];
    let signs = |label, signs: String| {
        column![
            desk.below(t(label)),
            bold(look, signs, 17.0, look.heading).wrapping(iced::widget::text::Wrapping::Word),
        ]
        .spacing(look.px(1.0))
    };
    let answer = |is_same| Some(Message::Compared(fingerprint.clone(), is_same));
    // To the card it was opened from.
    let back = if app.held.is_empty() {
        Panel::Device(fingerprint.clone())
    } else {
        Panel::Confirm(fingerprint.clone())
    };
    let content = desk
        .column()
        .push(desk.head(&t_with("compare_title", &vars), Message::Open(back)))
        .push(desk.below(t_with("compare_how", &vars)))
        .push(signs("compare_start", start))
        .push(signs("compare_end", end))
        .push(desk.below(t_with("compare_tetrapod", &vars)))
        .push(desk.actions([
            pill(look, t("compare_same"), answer(true)).id(CARD),
            outline(look, t("compare_other"), answer(false)),
        ]))
        .spacing(look.px(7.0));
    Sheet {
        foot: None,
        content,
        warns: false,
    }
}
