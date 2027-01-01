//! The cards with a field: a text to send, the PIN of another device.

use super::{Desk, Sheet, request::impostor_warning};
use crate::app::{DRAFT, Message, PIN, Panel, Spot, control};
use crate::engine::state::{Device, Phase, Standing, Transfer};
use crate::engine::{Fingerprint, LONGEST_MESSAGE};
use crate::i18n::{t, t_with};
use crate::ui::controls::words;
use crate::ui::controls::{choice, field, field_edge, field_fill, link, pill, plain};
use crate::ui::deck::{HEAD, MID};
use crate::ui::look::{PANEL_TEXT, mix};
use crate::wording;

use iced::Element;
use iced::border;
use iced::keyboard::{Key, key::Named};
use iced::widget::text_editor::{self, Binding, KeyPress};
use iced::widget::{Row, column, space};

pub fn text<'a>(desk: &Desk<'a>, to: Option<&Fingerprint>) -> Sheet<'a> {
    let look = desk.look;
    let app = desk.app;
    let to = to.cloned().or_else(|| app.only_device());
    let to = to.and_then(|to| app.device(&to));
    let editor = text_editor::TextEditor::new(&app.draft)
        .id(DRAFT)
        .placeholder(t("write_placeholder"))
        .on_action(Message::Write)
        .key_binding(|press: KeyPress| {
            let is_enter = press.key == Key::Named(Named::Enter);
            if is_enter && press.modifiers.command() {
                Some(Binding::Custom(Message::SendDraft(None)))
            } else {
                Binding::from_key_press(press)
            }
        })
        .size(look.px(13.0).round())
        .font(look.typo.regular)
        .padding(look.px(10.0))
        .min_height(look.px(64.0))
        .max_height(desk.list.max(look.px(80.0)))
        .style(move |_theme, status| {
            let (edge, width) = field_edge(
                &look,
                matches!(status, text_editor::Status::Focused { .. }),
                matches!(status, text_editor::Status::Hovered),
            );
            text_editor::Style {
                background: field_fill(&look).into(),
                border: border::rounded(8).color(edge).width(width),
                placeholder: look.muted,
                value: look.heading,
                selection: mix(look.ground, look.accent, 0.35),
            }
        });

    let is_long = app.draft.text().len() > LONGEST_MESSAGE;
    let help = if is_long {
        desk.below(t("write_long"))
    } else if to.is_some() {
        desk.below(t("write_keys"))
    } else {
        desk.below(t("write_choose"))
    };
    let doubt = to.and_then(|device| doubt(desk, device));
    // The plates are under the panel: the devices are here instead, and a press
    // on one does what a press on its plate does.
    let here: Vec<&Device> = app.state.devices.iter().filter(|one| one.here).collect();
    let choices = (here.len() > 1).then(|| {
        let chosen = to.map(|device| &device.fingerprint);
        let choices = here.iter().map(|device| {
            let spot = Spot::Device(device.fingerprint.clone());
            let is_chosen = chosen == Some(&device.fingerprint);
            choice(
                &look,
                &short(&device.name),
                is_chosen,
                Message::Press(spot.clone()),
            )
            .id(control(&spot))
            .into()
        });
        column![
            desk.below(t("write_to")),
            Row::with_children(choices)
                .spacing(look.px(4.0))
                .wrap()
                .vertical_spacing(look.px(4.0)),
        ]
        .spacing(look.px(3.0))
    });
    let send = to.filter(|_| choices.is_none()).map(|device| {
        let message = Message::SendDraft(Some(device.fingerprint.clone()));
        let label = t_with("send_to", &[("name", &short(&device.name))]);
        pill(&look, &label, app.has_draft().then_some(message))
    });
    let content = desk
        .column()
        .push(desk.head(t("write_title"), Message::ClosePanel))
        .push(editor)
        .push(help)
        .push(doubt)
        .push(choices)
        .push(send.map(|send| desk.actions([send])));
    Sheet {
        foot: None,
        last: None,
        content: content.spacing(look.px(7.0)),
        warns: to.is_some_and(|to| matches!(to.standing, Standing::Impostor { .. })),
    }
}

/// What to know about a device before a text goes to it.
fn doubt<'a>(desk: &Desk<'a>, device: &Device) -> Option<Element<'a, Message>> {
    let code = [("code", device.fingerprint.code())];
    let text = match &device.standing {
        Standing::Known(_) if device.here => return None,
        Standing::Known(_) => desk.below(t_with("write_away", &[("name", &device.name)])),
        Standing::Unknown => desk.below(t_with("unknown_device", &code)),
        Standing::Impostor { known_as } => desk.error(impostor_warning(known_as.as_deref())),
    };
    let who = Message::Open(Panel::Device(device.fingerprint.clone()));
    let who = link(&desk.look, t("see_device"), who);
    Some(iced::widget::column![text, who].into())
}

/// A name that leaves room for the rest of a button.
fn short(name: &str) -> String {
    const MOST: usize = 18;
    if name.chars().count() <= MOST {
        return name.to_string();
    }
    let start: String = name.chars().take(MOST - 1).collect();
    format!("{}…", start.trim_end())
}

pub fn pin<'a>(desk: &Desk<'a>, transfer: &'a Transfer) -> Sheet<'a> {
    let look = &desk.look;
    let wrong = match transfer.phase {
        Phase::Pin { wrong: true, left } => Some(wording::wrong_pin(left)),
        _ => None,
    };
    let pin = &desk.app.pin;
    let send = Message::SendPin(transfer.id);
    // The name of the device, what it asks, and the code in the large thin
    // letters of the design.
    let content = desk
        .column()
        .push(desk.title(&transfer.peer.name, desk.width))
        .push(words(look, t("pin_sub"), MID / PANEL_TEXT, look.heading))
        .push(space().height(look.px(16.0)))
        .push(
            field(look, t("pin_placeholder"), pin, Message::Pin)
                .id(PIN)
                .on_submit(send.clone())
                .size(look.px(HEAD / PANEL_TEXT).round())
                .font(look.light(false)),
        )
        .push(wrong.map(|wrong| desk.error(wrong)))
        .push(desk.below(t("pin_desc")));
    let can_send = (!pin.trim().is_empty()).then_some(send);
    let mut sheet = Sheet::new(content.spacing(look.px(7.0)), false);
    sheet.foot = Some(desk.foot(
        [t("pin_send"), t("cancel")],
        [
            pill(look, t("pin_send"), can_send),
            plain(
                look,
                t("cancel"),
                Some(Message::CancelTransfer(transfer.id)),
            ),
        ],
    ));
    sheet
}
