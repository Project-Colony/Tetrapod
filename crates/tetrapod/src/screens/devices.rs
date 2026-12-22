//! The radar: this computer with its four arms, and the devices around it.

use crate::app::{App, Message, Panel, Spot, control};
use crate::engine::Failure;
use crate::engine::state::{Device, Direction, Kind, Phase, Standing, Transfer};
use crate::i18n::{t, t_with};
use crate::ui::controls::{bold, line, one_line, title, words};
use crate::ui::fit::measure;
use crate::ui::plan::{CENTRE, NAME_GAP};
use crate::ui::press::{Disc, Press};
use crate::ui::shapes::{self, Edge, Portrait, Ring};
use crate::ui::sky::{Sky, Travel, Trip};
use crate::ui::{Look, Plan};
use crate::wording;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{Text, column, container, pin, space};
use iced::{Color, Element, Length, Padding, Point, Vector};
use std::f32::consts::FRAC_1_SQRT_2;
use std::time::Duration;

/// The name of the centre for the keyboard.
const HERE: &str = "here";

/// Who is on the radar, with the number of the seat.
pub fn seated(app: &App) -> Vec<(usize, Spot)> {
    let look = Look::current(app.size);
    app.seated(Plan::new(app.size, &look).seats().len())
}

/// What lies under the devices.
pub fn sky(app: &App, look: &Look, plan: &Plan) -> Sky {
    let seats = plan.seats();
    let trips = app
        .seated(seats.len())
        .into_iter()
        .filter_map(|(seat, spot)| {
            let Spot::Device(fingerprint) = spot else {
                return None;
            };
            let transfer = app.last_trip(&fingerprint)?;
            let state = match &transfer.phase {
                Phase::Moving if transfer.silent.is_none() => Travel::Moving,
                Phase::Stopped(Failure::Cancelled) | Phase::Done => return None,
                Phase::Stopped(_) => Travel::Broken,
                _ => Travel::Waiting,
            };
            Some(Trip {
                device: seats[seat],
                inwards: transfer.direction == Direction::Receiving,
                state,
            })
        })
        .collect();
    Sky {
        look: *look,
        plan: *plan,
        searching: app.state.search != Default::default(),
        trips,
    }
}

/// Everything on the radar that can be pressed, in the order of the keyboard.
pub fn controls<'a>(app: &'a App, look: &Look, plan: &Plan) -> Vec<Element<'a, Message>> {
    let mut controls = vec![centre(app, look, plan)];
    controls.extend(arms(app, look, plan));
    let seats = plan.seats();
    for (seat, spot) in app.seated(seats.len()) {
        controls.extend(place(app, look, plan, seats[seat], &spot));
    }
    controls
}

fn centre<'a>(app: &App, look: &Look, plan: &Plan) -> Element<'a, Message> {
    let look = *look;
    let radius = plan.px(CENTRE);
    let count = app.state.parcel.files();
    let is_text = matches!(app.panel, Some(Panel::Write(_))) && app.has_draft();
    let full = if is_text {
        t("a_text").to_string()
    } else if app.state.parcel.items.is_empty() {
        t("nothing_ready").to_string()
    } else {
        wording::files(count)
    };
    let over = look.over(look.surface);
    let name = t("this_computer");
    let fits = |text: &str, size: f32, font, width: f32| {
        measure(text, font, look.px(size).round(), f32::MAX).width <= width
    };
    // The words are on two lines near the middle: the circle is a little
    // narrower there.
    let name = fits(name, 17.0, look.typo.bold, 1.8 * radius)
        .then(|| bold(&over, name, 17.0, over.heading));
    let detail: Option<Text<'a>> = if fits(&full, 12.0, look.typo.regular, 1.72 * radius) {
        Some(words(&over, full, 12.0, over.muted))
    } else if count > 0 && !is_text {
        let short = wording::number(count);
        fits(&short, 12.0, look.typo.regular, 1.6 * radius)
            .then(|| words(&over, short, 12.0, over.muted))
    } else {
        None
    };
    let content = column![name, detail]
        .spacing(look.px(4.0))
        .align_x(Horizontal::Center);
    // The outline is half outside of the circle.
    let half = radius + plan.px(4.0);
    let awake = app.dragging;
    let scale = plan.scale;
    let press = Press::new(content, move |frame, status| {
        shapes::centre(frame, &look, scale, status, awake);
    })
    .id(HERE)
    .disc(Disc {
        centre: Point::new(half, half),
        radius,
    })
    .on_press(Message::Open(Panel::Parcel))
    .width(2.0 * half)
    .height(2.0 * half);
    pin(press)
        .x(plan.centre.x - half)
        .y(plan.centre.y - half)
        .into()
}

/// The four arms, each a way to add something. Their names show as long as
/// there is nothing to send, then under the pointer.
fn arms<'a>(app: &App, look: &Look, plan: &Plan) -> impl Iterator<Item = Element<'a, Message>> {
    let look = *look;
    let plan = *plan;
    let is_empty = app.state.parcel.items.is_empty() && app.panel.is_none();
    let actions = [
        ("arm_files", -1.0, -1.0, Message::PickFiles),
        ("arm_folder", 1.0, -1.0, Message::PickFolders),
        ("arm_paste", -1.0, 1.0, Message::Paste),
        ("arm_text", 1.0, 1.0, Message::Open(Panel::Write(None))),
    ];
    actions.into_iter().map(move |(key, x, y, message)| {
        let name = t(key);
        let size = look.px(12.0).round();
        let words_width = measure(name, look.typo.regular, size, f32::MAX)
            .width
            .ceil()
            + 8.0;
        let radius = plan.px(21.0).max(11.0);
        let height = (2.0 * radius).max(look.px(20.0));
        let side = plan.px(80.0) * FRAC_1_SQRT_2;
        let middle = Point::new(plan.centre.x + x * side, plan.centre.y + y * side);
        let width = 2.0 * radius + words_width;
        let is_left = x < 0.0;
        let corner = Point::new(
            if is_left {
                middle.x + radius - width
            } else {
                middle.x - radius
            },
            middle.y - height / 2.0,
        );
        let hit = Point::new(middle.x - corner.x, height / 2.0);
        let centre = Point::ORIGIN + (plan.centre - corner);
        let outwards = Vector::new(x * FRAC_1_SQRT_2, y * FRAC_1_SQRT_2);
        let padding = if is_left {
            Padding::ZERO.right(2.0 * radius + 4.0)
        } else {
            Padding::ZERO.left(2.0 * radius + 4.0)
        };
        let label = words(
            &look,
            name,
            12.0,
            if is_empty { look.muted } else { look.text },
        )
        .wrapping(iced::widget::text::Wrapping::None);
        let press = Press::new(label, move |frame, status| {
            shapes::arm(frame, &look, plan.scale, centre, outwards, status);
        })
        .shy(!is_empty)
        .disc(Disc {
            centre: hit,
            radius,
        })
        .on_press(message)
        .align(
            if is_left {
                Horizontal::Right
            } else {
                Horizontal::Left
            },
            Vertical::Center,
        )
        .padding(padding)
        .width(width)
        .height(height);
        pin(press).x(corner.x).y(corner.y).into()
    })
}

/// How the last line under a device is written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Alarm,
}

/// A device, then its name.
fn place<'a>(
    app: &'a App,
    look: &Look,
    plan: &Plan,
    seat: Point,
    spot: &Spot,
) -> [Element<'a, Message>; 2] {
    let look = *look;
    let (portrait, name, caption, tone, panel) = match spot {
        Spot::Device(fingerprint) => {
            let Some(device) = app.device(fingerprint) else {
                return [space().into(), space().into()];
            };
            let (caption, tone) = caption(app, device);
            let panel = Panel::Device(fingerprint.clone());
            let portrait = portrait(app, device);
            (Some(portrait), device.name.clone(), caption, tone, panel)
        }
        Spot::Unencrypted(address) => {
            let mut devices = app.state.unencrypted.iter();
            let Some(device) = devices.find(|device| device.address == *address) else {
                return [space().into(), space().into()];
            };
            let portrait = Portrait {
                kind: device.kind,
                edge: Edge::Dashed,
                away: true,
                ring: None,
            };
            let caption = t("not_encrypted").to_string();
            let panel = Panel::Unencrypted(address.clone());
            (
                Some(portrait),
                device.name.clone(),
                caption,
                Tone::Plain,
                panel,
            )
        }
        Spot::Others(count) => (
            None,
            t("others").to_string(),
            wording::devices(*count as u64),
            Tone::Plain,
            Panel::Others,
        ),
    };

    let scale = plan.target(1.0);
    let reach = portrait.map_or(34.0, |portrait| portrait.reach()) * scale;
    // Room for the ring of the keyboard.
    let radius = reach + 7.0;
    let content: Element<'a, Message> = match (portrait, spot) {
        (None, Spot::Others(count)) => bold(
            &look,
            format!("+{count}"),
            15.0,
            look.over(look.body).heading,
        )
        .into(),
        _ => space().into(),
    };
    let circle = Press::new(content, move |frame, status| match portrait {
        Some(portrait) => portrait.draw(frame, &look, scale, status),
        None => shapes::crowd(frame, &look, scale, status),
    })
    .id(control(spot))
    .disc(Disc {
        centre: Point::new(radius, radius),
        radius: reach,
    })
    .on_press(Message::Press(spot.clone()))
    .width(2.0 * radius)
    .height(2.0 * radius);
    let circle = pin(circle).x(seat.x - radius).y(seat.y - radius);

    let width = plan.name_width();
    let side = look.px(2.0);
    let color = match tone {
        Tone::Plain => look.muted,
        Tone::Alarm => look.error,
    };
    let room = width - 2.0 * side;
    let words = column![
        title(&look, &name, 15.0, look.heading, room, 1),
        one_line(&look, &caption, 12.0, color, room),
    ]
    .spacing(look.px(2.0))
    .align_x(Horizontal::Center);
    let label = line(&look, words, Message::Open(panel))
        .width(Length::Shrink)
        .align(Horizontal::Center, Vertical::Center)
        .padding([look.px(2.0), side]);
    let has_ring = portrait.is_some_and(|portrait| portrait.ring.is_some());
    let gap = NAME_GAP + if has_ring { 2.5 } else { 0.0 };
    let label = pin(container(label).center_x(width))
        .x(seat.x - width / 2.0)
        .y(seat.y + reach + look.px(gap - 2.0));
    [circle.into(), label.into()]
}

pub fn portrait(app: &App, device: &Device) -> Portrait {
    let transfer = app.last_trip(&device.fingerprint);
    let ring = transfer.and_then(|transfer| match &transfer.phase {
        Phase::Stopped(Failure::Cancelled) => None,
        phase => Some(Ring {
            part: transfer.part_done(),
            broken: matches!(phase, Phase::Stopped(_)),
        }),
    });
    Portrait {
        kind: device.kind,
        edge: match device.standing {
            Standing::Known(_) => Edge::Full,
            Standing::Unknown => Edge::Dashed,
            Standing::Impostor => Edge::Alarm,
        },
        away: !device.here && ring.is_none(),
        ring,
    }
}

/// The line under the name of a device: what happens with it, else who it is.
pub fn caption(app: &App, device: &Device) -> (String, Tone) {
    let plain = |text: String| (text, Tone::Plain);
    if let Some(transfer) = app.last_trip(&device.fingerprint)
        && let Some(told) = progress(transfer)
    {
        return told;
    }
    let code = [("code", device.fingerprint.code())];
    match device.standing {
        Standing::Impostor => (t_with("caption_impostor", &code), Tone::Alarm),
        _ if !device.here => plain(seen(app, device)),
        Standing::Known(_) => plain(t("caption_known").to_string()),
        // A word for a feminine kind of device, in French.
        Standing::Unknown if device.kind == Kind::Tablet => {
            plain(t_with("caption_unknown_tablet", &code))
        }
        Standing::Unknown => plain(t_with("caption_unknown", &code)),
    }
}

pub fn seen(app: &App, device: &Device) -> String {
    let since = app.now.and_then(|now| {
        // Never seen by this version of the list.
        let is_dated = device.last_seen > std::time::UNIX_EPOCH;
        now.duration_since(device.last_seen)
            .ok()
            .filter(|_| is_dated)
    });
    match since {
        Some(since) => t_with("seen", &[("when", &wording::ago(since))]),
        None => t("caption_away").to_string(),
    }
}

/// How far a transfer is, in a few words. `None` when there is nothing left to
/// say about it.
pub fn progress(transfer: &Transfer) -> Option<(String, Tone)> {
    let percent = wording::percent(transfer.part_done());
    let text = match &transfer.phase {
        Phase::Preparing => t("caption_preparing").to_string(),
        Phase::Asking => t("caption_asking").to_string(),
        Phase::Pin { .. } => t("caption_pin").to_string(),
        Phase::Moving => match (transfer.silent, transfer.speed) {
            (Some(silent), _) => {
                let time = wording::lasting(silent.max(Duration::from_secs(1)));
                t_with("caption_silent", &[("time", &time)])
            }
            (None, Some(speed)) if speed > 0 => format!("{percent}, {}", wording::speed(speed)),
            _ => percent,
        },
        Phase::Done => {
            let key = match transfer.direction {
                Direction::Sending => "caption_sent",
                Direction::Receiving => "caption_received",
            };
            t(key).to_string()
        }
        Phase::Stopped(Failure::Cancelled) => return None,
        Phase::Stopped(Failure::Refused) => {
            return Some((t("caption_refused").to_string(), Tone::Alarm));
        }
        Phase::Stopped(_) => {
            return Some((t_with("caption_cut", &[("percent", &percent)]), Tone::Alarm));
        }
    };
    Some((text, Tone::Plain))
}

/// The colour of a caption on `look`.
pub fn color(look: &Look, tone: Tone) -> Color {
    match tone {
        Tone::Plain => look.muted,
        Tone::Alarm => look.error,
    }
}
