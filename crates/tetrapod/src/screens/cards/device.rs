//! One device: who it is, what it may do, and what can be sent to it. And the
//! list of all of them, for windows without room for the radar.

use super::{Desk, Sheet};
use crate::app::{CARD, Message, Panel, Spot};
use crate::engine::state::{Device, Phase, Standing, Transfer};
use crate::engine::{Accept, Fingerprint};
use crate::i18n::{t, t_with};
use crate::screens::devices::{caption, color, portrait, progress, seen};
use crate::ui::Look;
use crate::ui::controls::{line, link, one_line, outline, pill, tick, title, words};
use crate::ui::shapes::Portrait;
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::canvas::{self, Frame, Geometry};
use iced::widget::{Canvas, Column, column, row};
use iced::{Element, Length, Rectangle, Renderer, Theme, mouse};

pub fn view<'a>(desk: &Desk<'a>, fingerprint: &Fingerprint) -> Sheet<'a> {
    let look = &desk.look;
    let app = desk.app;
    let Some(device) = app.device(fingerprint) else {
        let content = desk
            .column()
            .push(desk.head(t("device_gone"), Message::ClosePanel))
            .push(desk.below(t("device_gone_desc")));
        return Sheet {
            content,
            warns: false,
        };
    };

    let mut content = desk
        .column()
        .push(desk.head(&device.name, Message::ClosePanel))
        .push(desk.below(about(desk, device)));
    if let Some(transfer) = app.trip_with(fingerprint) {
        content = content.push(running(desk, transfer));
        return Sheet {
            content,
            warns: false,
        };
    }

    let id = &device.fingerprint;
    if device.standing == Standing::Impostor {
        content = content.push(desk.error(t("impostor_desc")));
    } else if device.standing == Standing::Unknown {
        content = content.push(desk.below(t("unknown_desc")));
    } else if !device.here {
        content = content.push(desk.below(t("away_desc")));
    }
    content =
        content
            .push(desk.below(t("whole_code")))
            .push(words(look, id.groups(), 11.0, look.text));

    if let Standing::Known(accept) = &device.standing {
        let always = *accept == Accept::Always;
        let next = if always { Accept::Ask } else { Accept::Always };
        content = content.push(tick(
            look,
            t("always_accept"),
            always,
            Message::Accept(id.clone(), next),
        ));
    }

    let files = (app.has_files()).then(|| {
        let count = wording::files(app.state.parcel.files());
        let label = t_with("send_files", &[("files", &count)]);
        pill(look, &label, Some(Message::Send(id.clone()))).id(CARD)
    });
    let write = Message::Open(Panel::Write(Some(id.clone())));
    let (text, quiet_text) = if files.is_some() {
        (None, Some(link(look, t("write_title"), write)))
    } else {
        let text = outline(look, t("write_title"), Some(write)).id(CARD);
        (Some(text), None)
    };
    let manage = match device.standing {
        Standing::Known(_) => {
            let is_asked = app.about_to_forget.as_ref() == Some(id);
            let label = if is_asked { "forget_sure" } else { "forget" };
            Some(link(look, t(label), Message::Forget(id.clone())))
        }
        // The user says that it is the same one, reinstalled.
        Standing::Impostor => Some(link(
            look,
            t("impostor_accept"),
            Message::Accept(id.clone(), Accept::Ask),
        )),
        Standing::Unknown => None,
    };
    Sheet {
        warns: device.standing == Standing::Impostor,
        content: content
            .push(desk.actions(files.into_iter().chain(text)))
            .push(
                row![]
                    .push(quiet_text)
                    .push(manage)
                    .spacing(look.px(14.0))
                    .wrap(),
            ),
    }
}

/// Who it is, on one or two lines.
fn about(desk: &Desk<'_>, device: &Device) -> String {
    let code = device.fingerprint.code();
    let standing = match device.standing {
        Standing::Known(_) => t_with("known_device", &[("code", code)]),
        Standing::Unknown => t_with("unknown_device", &[("code", code)]),
        Standing::Impostor => t_with("caption_impostor", &[("code", code)]),
    };
    let place = if device.here {
        device.addresses.first().cloned().unwrap_or_default()
    } else {
        seen(desk.app, device)
    };
    let parts = [standing, device.model.clone(), place];
    let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(", ")
}

/// A transfer that runs, with the way to stop it.
fn running<'a>(desk: &Desk<'a>, transfer: &'a Transfer) -> Element<'a, Message> {
    let look = &desk.look;
    let (now, tone) = progress(transfer).unwrap_or_default();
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
        words(look, now, 12.0, color(look, tone)),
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
        content,
        warns: false,
    }
}

pub fn list<'a>(desk: &Desk<'a>) -> Sheet<'a> {
    let look = desk.look;
    let app = desk.app;
    let room = desk.width - look.px(16.0 + 34.0 + 10.0 + 8.0);
    let devices = app.state.devices.iter().map(|device| {
        let (caption, tone) = caption(app, device);
        let words = column![
            title(&look, &device.name, 13.0, look.heading, room, 1),
            one_line(&look, &caption, 11.0, color(&look, tone), room),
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
        .push(desk.scrolled(Column::with_children(devices.chain(plain))))
        .push(desk.actions([
            outline(&look, t("search_again"), Some(Message::Search)).id(CARD),
            outline(&look, t("address"), Some(Message::Open(Panel::Address))),
        ]));
    Sheet {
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
