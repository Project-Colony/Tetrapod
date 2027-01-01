//! Help to reach the other devices: an address, the firewall, the certificate.

use super::{Desk, Sheet};
use crate::app::{ADDRESS, App, CARD, Knock, Message};
use crate::engine::firewall::FirewallHelp;
use crate::engine::state::Reception;
use crate::i18n::{t, t_with};
use crate::screens::header;
use crate::ui::controls::{bold, field, outline, pill, plain, sample};
use crate::wording;
use iced::Element;

pub fn address<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let is_waiting = app.address_state == Knock::Waiting;
    let state = match &app.address_state {
        Knock::Idle => desk.below(t("address_desc")),
        Knock::Waiting => desk.below(t("address_waiting")),
        Knock::Failed(why) => desk.error(wording::explain(why)),
    };
    let mine = app.state.me.addresses.first();
    let mine = mine.map(|mine| desk.below(t_with("address_mine", &[("address", mine)])));
    let can_add = !is_waiting && !app.address.trim().is_empty();
    let content = desk
        .column()
        .push(desk.head(t("address_title"), Message::ClosePanel))
        .push(
            field(look, "192.168.1.24", &app.address, Message::Address)
                .id(ADDRESS)
                .on_submit(Message::AddAddress),
        )
        .push(state)
        .push(mine)
        .push(desk.actions([pill(
            look,
            t("address_add"),
            can_add.then_some(Message::AddAddress),
        )]));
    Sheet {
        foot: None,
        last: None,
        content: content.spacing(look.px(7.0)),
        warns: false,
    }
}

pub fn firewall<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let state = &app.state;
    let content = desk
        .column()
        .spacing(look.px(7.0))
        .push(desk.head(t("firewall_title"), Message::ClosePanel));
    let Some(help) = &state.firewall else {
        let said = if state.reached {
            works(desk)
        } else {
            desk.below(t(no_rules(app)))
        };
        return Sheet {
            foot: None,
            last: None,
            content: content.push(said),
            warns: false,
        };
    };

    let lines = if app.undo { &help.undo } else { &help.open };
    let toggle = |key| plain(look, t(key), Some(Message::Undo));
    let content = if app.undo {
        content
            .push(desk.below(t(undo_desc(help))))
            .push(desk.scrolled(sample(look, lines, 11.0)))
            .push(desk.actions([
                pill(look, t("copy"), Some(Message::Copy(lines.join("\n")))).id(CARD),
                toggle("back"),
            ]))
    } else if state.reached {
        content.push(works(desk)).push(desk.actions([
            pill(look, t("close"), Some(Message::ClosePanel)).id(CARD),
            toggle("firewall_undo"),
        ]))
    } else {
        let before = state.reached_before.map(|when| {
            let when = wording::since(app.now, when);
            desk.below(t_with("firewall_before", &[("when", &when)]))
        });
        content
            .push(desk.below(t("firewall_desc")))
            .push(desk.scrolled(sample(look, lines, 11.0)))
            .push(before.unwrap_or_else(|| desk.below(t("firewall_after"))))
            .push(desk.actions([
                pill(look, t("copy"), Some(Message::CopyRules)).id(CARD),
                toggle("firewall_undo"),
            ]))
    };
    Sheet {
        foot: None,
        last: None,
        content,
        warns: false,
    }
}

/// What the user waited for.
fn works<'a>(desk: &Desk<'a>) -> Element<'a, Message> {
    bold(&desk.look, t("firewall_works"), 14.0, desk.look.success).into()
}

/// Why there is no command to show.
pub fn no_rules(app: &App) -> &'static str {
    if app.state.me.addresses.is_empty() {
        "no_network"
    } else {
        "firewall_none"
    }
}

/// The rules of another port or another network are among those to undo.
pub fn undo_desc(help: &FirewallHelp) -> &'static str {
    if help.undo.len() > help.open.len() {
        "firewall_undo_older"
    } else {
        "firewall_undo_desc"
    }
}

/// The report, whole, before it is copied.
pub fn report<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = &desk.look;
    let report = desk.app.report.as_deref();
    let copy = report.map(|text| Message::Copy(text.to_string()));
    let shown = report.map(|text| desk.scrolled(sample(look, &[text.to_string()], 10.0)));
    let content = desk
        .column()
        .spacing(look.px(7.0))
        .push(desk.head(t("report_title"), Message::ClosePanel))
        .push(desk.below(t("report_desc")))
        .push(shown)
        .push(desk.actions([pill(look, t("report_copy"), copy).id(CARD)]));
    Sheet {
        foot: None,
        last: None,
        content,
        warns: false,
    }
}

pub fn guide<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = &desk.look;
    let content = desk
        .column()
        .spacing(look.px(7.0))
        .push(desk.head(&header::nobody(desk.app), Message::ClosePanel))
        .push(header::guide(desk.app, look, desk.width));
    Sheet {
        foot: None,
        last: None,
        content,
        warns: false,
    }
}

/// The certificate of this computer is damaged. Making another one is safe but
/// not harmless, so it is never done without a word.
pub fn identity<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = &desk.look;
    let content = desk
        .column()
        .spacing(look.px(7.0))
        .push(desk.head(t("identity_title"), Message::ClosePanel));
    let content = if let Reception::NoIdentity(why) = &desk.app.state.reception {
        content.push(desk.below(wording::explain(why))).push(
            desk.actions([
                outline(look, t("identity_renew"), Some(Message::RenewIdentity)).id(CARD),
            ]),
        )
    } else {
        content.push(desk.below(t("identity_fine")))
    };
    Sheet {
        foot: None,
        last: None,
        warns: false,
        content,
    }
}
