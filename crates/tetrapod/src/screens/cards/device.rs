//! One device: who it is, what it may do, and what can be sent to it. And the
//! list of all of them, for windows without room for every plate.

use super::{Desk, Sheet, exchanges, request::impostor_warning, trust, waiting};
use crate::app::{CARD, Message, Panel, Spot, Trust};
use crate::engine::state::{Device, Fate, Phase, Standing, Transfer};
use crate::engine::{Accept, Fingerprint, USUAL_PORT};
use crate::i18n::{t, t_with};
use crate::screens::plates::{caption, color, portrait, progress};
use crate::ui::Look;
use crate::ui::controls::{line, link, one_line, outline, pill, title, words};
use crate::ui::deck::MID;
use crate::ui::look::PANEL_TEXT;
use crate::ui::press::Press;
use crate::ui::shapes::Portrait;
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::canvas::{self, Frame, Geometry};
use iced::widget::{Canvas, Column, column, row};
use iced::{Element, Length, Padding, Rectangle, Renderer, Theme, mouse};
use std::time::SystemTime;

/// It left, and nothing about it is kept.
pub fn gone<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let content = desk
        .column()
        .push(desk.head(t("device_gone"), Message::ClosePanel))
        .push(desk.below(t("device_gone_desc")));
    Sheet {
        foot: None,
        last: None,
        content,
        warns: false,
    }
}

pub fn view<'a>(desk: &Desk<'a>, fingerprint: &Fingerprint) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let Some(device) = app.device(fingerprint) else {
        return gone(desk);
    };
    if app.past.is_open {
        return exchanges::view(desk, device);
    }
    if app.trip_with(fingerprint).is_none()
        && let Some(sheet) = super::confirm::impostor(desk, device)
    {
        return sheet;
    }

    let mut content = desk
        .column()
        .push(desk.head(&device.name, Message::ClosePanel))
        .push(words(look, about(device), MID / PANEL_TEXT, look.heading));
    if let Some(transfer) = app.trip_with(fingerprint) {
        content = content.push(running(desk, transfer));
        return Sheet {
            foot: None,
            last: None,
            content,
            warns: false,
        };
    }

    let id = &device.fingerprint;
    match &device.standing {
        Standing::Impostor { known_as: None } => {
            content = content.push(desk.error(t("impostor_desc")));
        }
        Standing::Impostor { known_as } => {
            content = content.push(desk.error(impostor_warning(known_as.as_deref())));
        }
        Standing::Unknown => {
            content = content.push(desk.below(t("unknown_desc")));
        }
        Standing::Known(_) => {}
    }
    if device.is_silenced {
        content = content.push(
            row![
                words(look, t("silenced_now"), 12.0, look.warning),
                link(look, t("listen_again"), Message::ListenAgain(id.clone())),
            ]
            .spacing(look.px(8.0))
            .wrap()
            .vertical_spacing(0.0),
        );
    }
    let parcels = app.waiting_for(id);
    let is_waited = !parcels.is_empty();
    if let Some(waiting) = waiting::list(desk, &parcels) {
        content = content.push(waiting);
    } else if !device.here && matches!(device.standing, Standing::Known(_)) {
        content = content.push(desk.below(t("away_desc")));
    }
    // What waits comes first, and leaves no room for the rest.
    let is_whole = !is_waited || app.all_links;
    if is_whole {
        // The fingerprint on its plate, as "Carte d'un appareil".
        let name = [("name", device.name.as_str())];
        let print = column![
            words(look, t("fingerprint_title"), MID / PANEL_TEXT, look.heading),
            desk.below(t_with("fingerprint_sub", &name)),
            iced::widget::space().height(look.px(4.0)),
            fingerprint_grid(desk, id),
        ]
        .spacing(look.px(2.0));
        content = content
            .push(ways(desk, device))
            .push(desk.metal_block(print, look.lamp))
            .push(link(
                look,
                t("compare"),
                Message::Open(Panel::Compare(id.clone())),
            ));
    }

    if let Standing::Known(accept) = &device.standing
        && is_whole
    {
        content = content.push(coming_in(desk, device, *accept));
    }

    // What goes there already is not offered twice.
    let files = app.has_files_for(id).then(|| {
        let send = Some(Message::Send(id.clone()));
        let fate = app.state.parcel.fate;
        if !device.here {
            // A stranger that left is tried now or never.
            let is_known = matches!(device.standing, Standing::Known(_));
            let key = if is_known {
                "send_later"
            } else {
                "send_anyway"
            };
            let send = outline(look, t(key), send);
            return if is_waited { send } else { send.id(CARD) };
        }
        let is_doubtful = matches!(device.standing, Standing::Impostor { .. });
        let count = wording::files(app.state.parcel.files_for(id));
        let key = if fate == Fate::Sent {
            "send_files_again"
        } else {
            "send_files"
        };
        let label = t_with(key, &[("files", &count)]);
        let button = if is_doubtful || is_waited {
            outline
        } else {
            pill
        };
        let button = button(look, &label, send);
        if is_waited { button } else { button.id(CARD) }
    });
    let write = Message::Open(Panel::Write(Some(id.clone())));
    let (text, quiet_text) = if files.is_some() || is_waited {
        (None, Some(link(look, t("write_title"), write)))
    } else {
        let text = outline(look, t("write_title"), Some(write)).id(CARD);
        (Some(text), None)
    };
    // The labels of the buttons that stay in sight, for their width.
    let files_label = app.has_files_for(id).then(|| {
        if !device.here {
            let is_known = matches!(device.standing, Standing::Known(_));
            t(if is_known {
                "send_later"
            } else {
                "send_anyway"
            })
            .to_string()
        } else {
            let count = wording::files(app.state.parcel.files_for(id));
            let key = if app.state.parcel.fate == Fate::Sent {
                "send_files_again"
            } else {
                "send_files"
            };
            t_with(key, &[("files", &count)])
        }
    });
    // The user says that it is the same one, reinstalled, or that the new name
    // is right.
    let trust = match &device.standing {
        Standing::Impostor { known_as } => {
            let label = if known_as.is_none() {
                "impostor_accept"
            } else {
                "impostor_accept_renamed"
            };
            let accept = Message::Accept(id.clone(), Accept::Ask);
            Some(link(look, t(label), accept))
        }
        Standing::Unknown => {
            let accept = Message::Accept(id.clone(), Accept::Ask);
            Some(link(look, t("keep_known"), accept))
        }
        Standing::Known(_) => None,
    };
    let forget = (device.kept && is_whole).then(|| {
        let is_asked = app.about_to_forget.as_ref() == Some(id);
        link(
            look,
            forget_label(is_asked, parcels.len()),
            Message::Forget(id.clone()),
        )
    });
    // The way to send stays in sight under a long card.
    let labels: Vec<&str> = files_label
        .as_deref()
        .into_iter()
        .chain(text.as_ref().map(|_| t("write_title")))
        .collect();
    let buttons: Vec<Press<'a, Message>> = files.into_iter().chain(text).collect();
    let foot = (!buttons.is_empty()).then(|| desk.foot_of(&labels, buttons));
    Sheet {
        foot,
        last: None,
        warns: matches!(device.standing, Standing::Impostor { .. }),
        content: content.push(
            row![]
                .push((!is_whole).then(|| link(look, t("details"), Message::AllLinks)))
                .push(quiet_text)
                .push(exchanges::way(desk, device))
                .push(trust)
                .push(forget)
                .spacing(look.px(14.0))
                .wrap()
                .vertical_spacing(0.0),
        ),
    }
}

/// The whole fingerprint in groups of four, four a line, the first group marked:
/// the one that the plate shows.
fn fingerprint_grid<'a>(desk: &Desk<'a>, id: &Fingerprint) -> Element<'a, Message> {
    let look = &desk.look;
    let groups = id.groups();
    let groups: Vec<&str> = groups.split_whitespace().collect();
    let lines = groups.chunks(4).enumerate().map(|(line, chunk)| {
        let cells = chunk.iter().enumerate().map(|(index, group)| {
            let first = line == 0 && index == 0;
            let word = words(
                look,
                (*group).to_string(),
                12.0,
                if first { look.heading } else { look.text },
            );
            let word = if first {
                word.font(look.typo.bold)
            } else {
                word
            };
            iced::widget::container(word)
                .width(Length::FillPortion(1))
                .into()
        });
        iced::widget::Row::with_children(cells).into()
    });
    Column::with_children(lines).spacing(look.px(2.0)).into()
}

/// How a known device comes in, and where its files go.
fn coming_in<'a>(desk: &Desk<'a>, device: &'a Device, accept: Accept) -> Element<'a, Message> {
    let look = &desk.look;
    let app = desk.app;
    let id = &device.fingerprint;
    let choose = |trust: Trust| {
        let accept = trust.accept(app.now.unwrap_or_else(SystemTime::now));
        Message::Accept(id.clone(), accept)
    };
    let left = wording::trusted_for(accept, app.now).map(|left| desk.below(left));
    let own = device.folder.as_ref();
    let folder = own.cloned().unwrap_or_else(|| app.received_folder());
    let folder = wording::folder_name(&folder);
    let usual = own.is_some().then(|| {
        let usual = Message::UsualFolder(id.clone());
        link(look, t("usual_folder_short"), usual)
    });
    let habit = |completes| Message::Habit(id.clone(), completes);
    column![]
        .push(desk.below(t("trust_title")))
        .push(trust::choices(look, trust::now(desk, accept), choose))
        .push(left)
        .push(trust::habit(look, device.completes, habit))
        .push(
            row![
                desk.below(t_with("own_folder", &[("folder", &folder)])),
                link(look, t("change"), Message::PickOwnFolder(id.clone())),
            ]
            .push(usual)
            .spacing(look.px(8.0))
            .align_y(Vertical::Center)
            .wrap()
            .vertical_spacing(0.0),
        )
        .spacing(look.px(3.0))
        .padding(Padding::ZERO.top(look.px(3.0)))
        .into()
}

/// What waits for a device goes with it, and that is said before.
pub fn forget_label(is_asked: bool, waiting: usize) -> String {
    match (is_asked, waiting) {
        (false, _) => t("forget").to_string(),
        (true, 0) => t("forget_sure").to_string(),
        (true, count) => wording::forget_waiting(count as u64),
    }
}

/// Who it is, on one or two lines.
fn about(device: &Device) -> String {
    let code = device.fingerprint.code();
    let standing = match device.standing {
        Standing::Known(_) => t_with("known_device", &[("code", code)]),
        Standing::Unknown => t_with("unknown_device", &[("code", code)]),
        Standing::Impostor { .. } => t_with("impostor_device", &[("code", code)]),
    };
    if device.model.is_empty() {
        standing
    } else {
        format!("{standing}, {}", device.model)
    }
}

/// How to get to it, address by address, in both directions: one of them can be
/// cut while the other works.
fn ways<'a>(desk: &Desk<'a>, device: &Device) -> Option<Element<'a, Message>> {
    let look = &desk.look;
    let app = desk.app;
    let shown = if app.all_links { usize::MAX } else { 1 };
    let more = device.links.len().saturating_sub(shown);
    let ways = device.links.iter().take(shown).map(|link| {
        let address = if link.address.port == USUAL_PORT {
            link.address.host.clone()
        } else {
            link.address.to_string()
        };
        let when = |date| wording::since(app.now, date);
        let to_it = match (link.answered, link.is_silent()) {
            (Some(date), false) => t_with("way_out", &[("when", &when(date))]),
            (Some(date), true) => t_with("way_out_silent", &[("when", &when(date))]),
            (None, true) => t("way_out_never").to_string(),
            (None, false) => t("way_out_untried").to_string(),
        };
        let to_us = match link.called {
            Some(date) => t_with("way_in", &[("when", &when(date))]),
            None => t("way_in_never").to_string(),
        };
        column![
            one_line(look, &address, 12.0, look.text, desk.width),
            desk.below(to_it),
            desk.below(to_us),
        ]
        .spacing(look.px(1.0))
        .into()
    });
    let more = (more > 0).then(|| link(look, wording::addresses(more as u64), Message::AllLinks));
    (!device.links.is_empty()).then(|| {
        Column::with_children(ways)
            .push(more)
            .spacing(look.px(5.0))
            .padding(Padding::ZERO.top(look.px(3.0)).bottom(look.px(3.0)))
            .into()
    })
}

/// A transfer that runs, with the way to stop it.
fn running<'a>(desk: &Desk<'a>, transfer: &'a Transfer) -> Element<'a, Message> {
    let look = &desk.look;
    let now = progress(transfer).unwrap_or_default();
    let done = wording::size(transfer.bytes.done);
    let total = wording::size(transfer.bytes.total);
    let is_moving = transfer.phase == Phase::Moving;
    let bytes = is_moving.then(|| {
        let mut text = t_with("bytes_of", &[("done", &done), ("total", &total)]);
        if let Some(left) = transfer.time_left() {
            let left = wording::lasting(left);
            text = format!("{text}, {}", t_with("time_left", &[("time", &left)]));
        }
        desk.below(text)
    });
    let what = wording::what(transfer);
    column![
        title(look, &what, 13.0, look.heading, desk.width, 2),
        words(look, now.text, 12.0, color(look, now.tone)),
    ]
    .push(bytes)
    .push(
        desk.actions([pill(
            look,
            t("cancel"),
            Some(Message::CancelTransfer(transfer.id)),
        )
        .id(CARD)]),
    )
    .spacing(look.px(4.0))
    .into()
}

/// A device with encryption switched off.
pub fn unencrypted<'a>(desk: &Desk<'a>, address: &str) -> Sheet<'a> {
    let mut devices = desk.app.state.unencrypted.iter();
    let name = devices
        .find(|device| device.address == *address)
        .map_or(address, |device| device.name.as_str());
    let content = desk
        .column()
        .spacing(desk.look.px(7.0))
        .push(desk.head(name, Message::ClosePanel))
        .push(desk.below(t("not_encrypted_desc")))
        .push(
            desk.actions([outline(&desk.look, t("search_again"), Some(Message::Search)).id(CARD)]),
        );
    Sheet {
        foot: None,
        last: None,
        content,
        warns: false,
    }
}

pub fn list<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = desk.look;
    let app = desk.app;
    let room = desk.width - look.px(16.0 + 34.0 + 10.0 + 8.0);
    let devices = app.state.devices.iter().map(|device| {
        let caption = caption(app, device);
        let color = color(&look, caption.tone);
        let words = column![
            title(&look, &device.name, 13.0, look.heading, room, 1),
            one_line(&look, caption.fit(&look, 11.0, room), 11.0, color, room),
        ];
        let picture = Picture {
            look,
            portrait: Portrait {
                // The words beside it tell the progress.
                ring: None,
                ..portrait(app, device)
            },
        };
        let content = row![picture.view(), words]
            .spacing(look.px(10.0))
            .align_y(Vertical::Center);
        let spot = Spot::Device(device.fingerprint.clone());
        line(&look, content, Message::Press(spot)).into()
    });
    let plain = app.state.unencrypted.iter().map(|device| {
        let words = column![
            title(&look, &device.name, 13.0, look.heading, room, 1),
            one_line(&look, t("not_encrypted"), 11.0, look.muted, room),
        ];
        let spot = Spot::Unencrypted(device.address.clone());
        line(&look, words, Message::Press(spot)).into()
    });
    let is_empty = app.state.devices.is_empty() && app.state.unencrypted.is_empty();
    let content = desk
        .column()
        .spacing(look.px(7.0))
        .push(desk.head(t("devices_title"), Message::ClosePanel))
        .push(is_empty.then(|| desk.below(t("nobody_found"))))
        // The picture, with the margins of `line`.
        .push(desk.lines(
            Column::with_children(devices.chain(plain)),
            look.px(34.0) + 2.0 * look.px(6.0),
        ))
        .push(desk.actions([
            outline(&look, t("search_again"), Some(Message::Search)).id(CARD),
            outline(&look, t("address"), Some(Message::Open(Panel::Address))),
        ]));
    Sheet {
        foot: None,
        last: None,
        content,
        warns: false,
    }
}

/// A small device in front of its name.
struct Picture {
    look: Look,
    portrait: Portrait,
}

impl Picture {
    fn view(self) -> Canvas<Self, Message> {
        let side = self.look.px(34.0);
        Canvas::new(self).width(side).height(Length::Fixed(side))
    }
}

impl canvas::Program<Message> for Picture {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let scale = bounds.width / 2.0 / (self.portrait.radius() + 2.0);
        self.portrait
            .draw(&mut frame, &self.look, scale, Default::default());
        vec![frame.into_geometry()]
    }
}
