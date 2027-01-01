//! The questions before files leave: to a device that is not known, and with keys
//! or passwords among them. And the comparison that tells who a device is.

use super::{Desk, Sheet, request::impostor_warning};
use crate::app::{CARD, Message, Panel};
use crate::engine::Fingerprint;
use crate::engine::fingerprint::compared;
use crate::engine::state::{Device, Standing, Transfer};
use crate::i18n::{t, t_with};
use crate::ui::controls::{bold, link, one_line, outline, pill, plain, words};
use crate::ui::deck::MID;
use crate::ui::look::PANEL_TEXT;
use crate::wording;
use iced::widget::{Column, column, container, row, space};
use iced::{Color, Element, Length, Padding};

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
        last: None,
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
        last: None,
        content,
        warns: true,
    }
}

/// The button that takes a device with the name of a known one as known.
pub const TAKE_AS_KNOWN: &str = "take-as-known";

/// A known name with another certificate, as "Nom connu, autre certificat":
/// the codes of the old one and of this one, what it means, and the two ways
/// out. `None` when the old one is not known here by its name.
pub fn impostor<'a>(desk: &Desk<'a>, device: &'a Device) -> Option<Sheet<'a>> {
    let look = &desk.look;
    let app = desk.app;
    let Standing::Impostor { known_as } = &device.standing else {
        return None;
    };
    let name = known_as.as_deref().unwrap_or(&device.name);
    let mut devices = app.state.devices.iter();
    let old = devices.find(|one| {
        one.fingerprint != device.fingerprint
            && one.name == name
            && matches!(one.standing, Standing::Known(_))
    })?;
    // The first three groups, which a person reads aloud.
    let code = |fingerprint: &Fingerprint| {
        let groups = fingerprint.groups();
        groups
            .split_whitespace()
            .take(3)
            .collect::<Vec<_>>()
            .join(" ")
    };
    let line = |label: &str, code: String, color| {
        row![
            container(words(look, label.to_string(), 12.0, look.muted)).width(look.px(84.0)),
            words(look, code, 13.0, color).font(look.typo.medium),
        ]
        .align_y(iced::alignment::Vertical::Center)
    };
    // What that device shows of itself.
    let other = [("name", device.name.as_str())];
    let block = column![
        words(look, t("is_it_them"), MID / PANEL_TEXT, look.heading),
        words(look, t_with("compare_with", &other), 12.0, look.muted),
        space().height(look.px(6.0)),
        line(t("before_word"), code(&old.fingerprint), look.heading),
        line(t("now_word"), code(&device.fingerprint), look.error),
    ]
    .spacing(look.px(4.0));
    // On a plate of metal, with a red lamp on its left edge.
    let lamp = container(space().width(3.0).height(look.px(22.0))).style({
        let red = look.error;
        move |_theme| container::Style {
            background: Some(red.into()),
            border: iced::border::rounded(1.5),
            ..container::Style::default()
        }
    });
    let block = row![lamp, block].spacing(look.px(12.0));
    let [top, bottom, lit, _] = crate::ui::plate::metal(look);
    let strong = look.strong;
    let heading = look.heading;
    let block = container(block)
        .padding(Padding::from([look.px(14.0), look.px(16.0)]))
        .width(Length::Fill)
        .style(move |_theme| {
            let metal = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI * 0.9))
                .add_stop(0.0, top)
                .add_stop(1.0, bottom);
            let (edge, width) = if strong {
                (heading, 1.5)
            } else {
                (Color { a: 0.22, ..lit }, 1.0)
            };
            container::Style {
                background: Some(iced::Background::Gradient(metal.into())),
                border: iced::border::rounded(20).color(edge).width(width),
                shadow: iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, if strong { 0.0 } else { 0.45 }),
                    offset: iced::Vector::new(0.0, 8.0),
                    blur_radius: 20.0,
                },
                ..container::Style::default()
            }
        });
    let compare = Message::Open(Panel::Compare(device.fingerprint.clone()));
    let content = desk
        .column()
        .push(desk.title(&device.name, desk.width))
        .push(words(
            look,
            t("impostor_sub"),
            MID / PANEL_TEXT,
            look.heading,
        ))
        .push(space().height(look.px(10.0)))
        .push(block)
        .push(space().height(look.px(6.0)))
        .push(words(look, t("impostor_explain"), 12.0, look.text))
        .push(link(look, t("compare"), compare));
    // Neither is the obvious answer: two plain buttons, one under the other.
    let is_asked = app.about_to_forget.as_ref() == Some(&old.fingerprint);
    let waiting = app.waiting_for(&old.fingerprint).len();
    let forget = if is_asked {
        super::device::forget_label(true, waiting)
    } else {
        t_with("forget_old", &[("name", &old.name)])
    };
    let take = Message::Accept(device.fingerprint.clone(), crate::engine::Accept::Ask);
    let buttons = [
        plain(
            look,
            &forget,
            Some(Message::Forget(old.fingerprint.clone())),
        )
        .width(Length::Fill)
        .id(CARD),
        plain(look, t("take_as_known"), Some(take))
            .width(Length::Fill)
            .id(TAKE_AS_KNOWN),
    ];
    let height = look.px(44.0 / PANEL_TEXT) + 2.0 * crate::ui::plate::MARGIN;
    let foot = Column::with_children(buttons.map(Element::from)).spacing(look.px(6.0));
    let mut sheet = Sheet::new(content.spacing(look.px(5.0)), true);
    sheet.foot = Some((foot.into(), 2.0 * height + look.px(6.0)));
    Some(sheet)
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
        last: None,
        content,
        warns: false,
    }
}
