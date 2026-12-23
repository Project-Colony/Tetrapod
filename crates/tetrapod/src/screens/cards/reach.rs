//! Help to reach the other devices: an address, the firewall, the certificate.

use super::{Desk, Sheet};
use crate::app::{ADDRESS, CARD, Knock, Message};
use crate::engine::state::Reception;
use crate::i18n::{t, t_with};
use crate::screens::header;
use crate::ui::controls::{field, outline, pill, plain, sample};
use crate::wording;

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
        content: content.spacing(look.px(7.0)),
        warns: false,
    }
}

pub fn firewall<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let content = desk
        .column()
        .spacing(look.px(7.0))
        .push(desk.head(t("firewall_title"), Message::ClosePanel));
    let content = if app.state.reached {
        content
            .push(desk.below(t("firewall_works")))
            .push(desk.actions([pill(look, t("close"), Some(Message::ClosePanel)).id(CARD)]))
    } else if let Some(help) = &app.state.firewall {
        let commands = help.open.join("\n");
        content
            .push(desk.below(t("firewall_desc")))
            .push(sample(look, &help.open, 11.0))
            .push(desk.below(t("firewall_after")))
            .push(desk.actions([
                pill(look, t("copy"), Some(Message::Copy(commands))).id(CARD),
                plain(look, t("firewall_undo"), Some(header::network())),
            ]))
    } else {
        content.push(desk.below(t("firewall_none")))
    };
    Sheet {
        content,
        warns: false,
    }
}

pub fn guide<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = &desk.look;
    let content = desk
        .column()
        .spacing(look.px(7.0))
        .push(desk.head(t(header::nobody(desk.app)), Message::ClosePanel))
        .push(header::guide(desk.app, look, desk.width));
    Sheet {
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
        warns: false,
        content,
    }
}
