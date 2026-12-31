//! The radar: this computer with its four arms, and the devices around it.

use crate::app::{App, Message, OnPress, Panel, Spot, control};
use crate::engine::state::{Device, Direction, Fate, Item, Kind, Phase, Standing, Transfer, Wait};
use crate::engine::{Failure, Fingerprint};
use crate::i18n::{t, t_with};
use crate::ui::controls::{bold, line, one_line, title, words};
use crate::ui::fit::measure;
use crate::ui::look::mix;
use crate::ui::plan::{CENTRE, NAME_GAP, PLUS, Petals};
use crate::ui::press::{Disc, Press};
use crate::ui::shapes::{self, Edge, Held, Portrait, Ring, RingState, SHEET};
use crate::ui::sky::{Sky, Travel, Trip};
use crate::ui::{Look, Plan};
use crate::wording;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, pin, space};
use iced::{Color, Element, Length, Padding, Point, Rectangle, Size, Vector};
use std::f32::consts::FRAC_1_SQRT_2;
use std::time::Duration;

/// The name of the centre for the keyboard.
const HERE: &str = "here";

/// The name of the circle that adds a device.
pub const ADD: &str = "add";

/// Who is on the radar, with the number of the seat.
pub fn seated(app: &App) -> Vec<(usize, Spot)> {
    let look = Look::current(app.size);
    app.seated(Plan::new(app.size, &look).seats().len())
}

/// What files are held over, or were dropped on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Under {
    Spot(Spot),
    /// The centre, a card, or nothing: they join the parcel.
    Nothing,
}

/// What is at `at`. A device with its name and all the room around it: files are
/// heavier than a pointer.
pub fn under(app: &App, at: Point) -> Under {
    let look = Look::current(app.size);
    let plan = super::plan(app, &look);
    if app.page.open || super::cards::place(app, &plan).is_some_and(|card| card.contains(at)) {
        return Under::Nothing;
    }
    let seats = plan.seats();
    let seated = app.seated(seats.len());
    let taken: Vec<Point> = seated.iter().map(|(seat, _)| seats[*seat]).collect();
    let found = seated.into_iter().find(|(seat, spot)| {
        // What waits for it is a part of it.
        let has_parcel = matches!(spot, Spot::Device(device) if waits(app, device));
        let parked = has_parcel.then(|| plan.parking(seats[*seat], &taken));
        let is_near = |parked: Point| parked.distance(at) <= plan.target(24.0);
        plan.taken(seats[*seat]).contains(at) || parked.is_some_and(is_near)
    });
    found.map_or(Under::Nothing, |(_, spot)| Under::Spot(spot))
}

/// Whether a parcel for this device is drawn on the middle ring.
fn waits(app: &App, device: &Fingerprint) -> bool {
    app.trip_with(device).is_none() && !app.waiting_for(device).is_empty()
}

/// The items drawn around the centre when the parcel is open.
const MOST_ITEMS: usize = 200;

/// Where these items go, in a window that has room for them.
pub fn petals(app: &App, plan: &Plan) -> Option<Petals> {
    let seats = plan.seats();
    let seated = app.seated(seats.len()).into_iter();
    let taken: Vec<Point> = seated.map(|(seat, _)| seats[seat]).collect();
    plan.petals(app.state.parcel.items.len().min(MOST_ITEMS), &taken)
        .filter(|petals| !petals.places.is_empty())
}

/// What lies under the devices.
pub fn sky(app: &App, look: &Look, plan: &Plan) -> Sky {
    Sky {
        look: *look,
        plan: *plan,
        // Without a network there is nothing to look at.
        searching: app.state.search != Default::default() && !app.state.me.addresses.is_empty(),
        trips: trips(app, plan),
    }
}

/// The roads between the centre and the devices.
fn trips(app: &App, plan: &Plan) -> Vec<Trip> {
    let seats = plan.seats();
    let seated = app.seated(seats.len());
    let taken: Vec<Point> = seated.iter().map(|(seat, _)| seats[*seat]).collect();
    seated
        .into_iter()
        .filter_map(|(seat, spot)| {
            let Spot::Device(fingerprint) = spot else {
                return None;
            };
            let transfer = app.last_trip(&fingerprint)?;
            let state = match &transfer.phase {
                Phase::Moving if transfer.silent.is_none() => Travel::Moving,
                Phase::Waiting(_) if transfer.part_done() > 0.0 => Travel::Cut,
                Phase::Waiting(_) => Travel::Parked,
                Phase::Stopped(Failure::Cancelled) | Phase::Done => return None,
                Phase::Stopped(_) => Travel::Broken,
                _ => Travel::Waiting,
            };
            Some(Trip {
                device: seats[seat],
                parked: plan.parking(seats[seat], &taken),
                inwards: transfer.direction == Direction::Receiving,
                state,
            })
        })
        .collect()
}

/// Everything on the radar that can be pressed, in the order of the keyboard.
pub fn controls<'a>(app: &'a App, look: &Look, plan: &Plan) -> Vec<Element<'a, Message>> {
    let mut controls = vec![centre(app, look, plan)];
    controls.extend(items(app, look, plan));
    controls.extend(arms(app, look, plan));
    let seats = plan.seats();
    let seated = app.seated(seats.len());
    let taken: Vec<Point> = seated.iter().map(|(seat, _)| seats[*seat]).collect();
    for (seat, spot) in seated {
        let at = plan.parking(seats[seat], &taken);
        controls.extend(parked(app, look, plan, at, &spot));
        controls.extend(place(app, look, plan, seats[seat], &spot));
    }
    controls.extend(add(app, look, plan));
    controls
}

/// The items of the open parcel. A press on one takes it out.
fn items<'a>(app: &'a App, look: &Look, plan: &Plan) -> Vec<Element<'a, Message>> {
    let there = plan.bloom();
    if there == 0.0 {
        return Vec::new();
    }
    let Some(petals) = petals(app, plan) else {
        return Vec::new();
    };
    let on_disc = look.over(look.disc);
    let side = petals.side();
    let scale = petals.scale;
    let items = app.state.parcel.items.iter().zip(&petals.places);
    let item = |(item, place): (&'a Item, &Point)| {
        // They come out of the centre.
        let at = plan.centre + (*place - plan.centre) * (0.6 + 0.4 * there);
        let look = *look;
        let is_folder = item.folder;
        let name = petals.name_width.map(|width| {
            let name = one_line(&on_disc, &item.name, 11.0, on_disc.text, width);
            container(name).center_x(width)
        });
        let width = petals.name_width.unwrap_or(side);
        let press = Press::new(column![].push(name), move |frame, status| {
            let at = Point::new(width / 2.0, side / 2.0);
            shapes::petal(frame, &look, at, scale, is_folder, there, status);
        })
        .id(petal(item.id))
        .on_press_maybe(app.is_open().then_some(Message::RemoveItem(item.id)))
        .on_point(
            Message::PointItem(item.id, true),
            Message::PointItem(item.id, false),
        )
        .padding(Padding::ZERO.top(side))
        .width(width);
        let press = match petals.name_width {
            Some(_) => press,
            None => press.height(side),
        };
        let x = at.x - width / 2.0;
        pin(press).x(x).y(at.y - side / 2.0).into()
    };
    items.map(item).collect()
}

/// The name of an item of the parcel for the keyboard.
pub fn petal(item: u64) -> String {
    format!("item-{item}")
}

/// What waits for a device, on the middle ring. A press on it says why.
fn parked<'a>(
    app: &App,
    look: &Look,
    plan: &Plan,
    at: Point,
    spot: &Spot,
) -> Option<Element<'a, Message>> {
    let Spot::Device(fingerprint) = spot else {
        return None;
    };
    // What travels to it is on the same road.
    if app.trip_with(fingerprint).is_some() {
        return None;
    }
    let count = app.waiting_for(fingerprint).len();
    let look = *look;
    let scale = plan.scale.max(0.6);
    let half = 25.0 * scale;
    let way = at - plan.centre;
    let turn = way.y.atan2(way.x);
    let press = Press::new(space(), move |frame, status| {
        shapes::parked(frame, &look, scale, turn, count, status);
    })
    .id(waiting(fingerprint))
    .disc(Disc {
        centre: Point::new(half, half),
        radius: 21.0 * scale,
    })
    .on_press(Message::Open(Panel::Device(fingerprint.clone())))
    .width(2.0 * half)
    .height(2.0 * half);
    (count > 0).then(|| pin(press).x(at.x - half).y(at.y - half).into())
}

/// The name of what waits for a device, for the keyboard.
pub fn waiting(fingerprint: &Fingerprint) -> String {
    format!("waiting-{}", fingerprint.as_str())
}

/// The way to a device that is not found, by its address. Its name shows while
/// the radar is empty, then under the pointer.
fn add<'a>(app: &App, look: &Look, plan: &Plan) -> Option<Element<'a, Message>> {
    let look = *look;
    let at = plan.plus()?;
    let radius = plan.target(PLUS);
    // Room for the ring of the keyboard.
    let half = radius + 6.0;
    let name = t("address");
    let size = look.px(12.0).round();
    let words_width = measure(name, look.typo.regular, size, f32::MAX)
        .width
        .ceil()
        + 8.0;
    let is_named = app.state.devices.is_empty() && app.state.unencrypted.is_empty();
    let width = 2.0 * half + words_width;
    // On the side where the window has room for it.
    let is_right = at.x + half + words_width <= plan.window.width;
    let x = if is_right {
        at.x - half
    } else {
        at.x + half - width
    };
    let color = if is_named { look.muted } else { look.text };
    let label = words(&look, name, 12.0, color).wrapping(iced::widget::text::Wrapping::None);
    let from_middle = at.x - (x + width / 2.0);
    let press = Press::new(label, move |frame, status| {
        frame.with_save(|frame| {
            frame.translate(Vector::new(from_middle, 0.0));
            shapes::plus(frame, &look, radius, status);
        });
    })
    .id(ADD)
    .shy(!is_named)
    .disc(Disc {
        centre: Point::new(at.x - x, half),
        radius: half,
    })
    .on_press(Message::Open(Panel::Address))
    .align(
        if is_right {
            Horizontal::Left
        } else {
            Horizontal::Right
        },
        Vertical::Center,
    )
    .padding(if is_right {
        Padding::ZERO.left(2.0 * half + 2.0)
    } else {
        Padding::ZERO.right(2.0 * half + 2.0)
    })
    .width(width)
    .height(2.0 * half);
    Some(pin(press).x(x).y(at.y - half).into())
}

fn centre<'a>(app: &App, look: &Look, plan: &Plan) -> Element<'a, Message> {
    let look = *look;
    let radius = plan.px(CENTRE);
    let parcel = &app.state.parcel;
    let count = parcel.files();
    let pointed = app
        .pointed_item
        .filter(|_| app.is_open())
        .and_then(|id| parcel.items.iter().find(|item| item.id == id));
    let is_adding = app.is_dragging() && !matches!(app.held_over(), Some(Under::Spot(_)));
    // The longest that fits is shown.
    let details = if let Some(item) = pointed {
        vec![wording::size(item.bytes)]
    } else if is_adding && !app.holds_text() {
        vec![t("drop_add").to_string(), t("drop_add_short").to_string()]
    } else if app.is_writing() || is_adding {
        vec![t("a_text").to_string()]
    } else if parcel.items.is_empty() {
        vec![t("nothing_ready").to_string()]
    } else {
        match parcel.fate {
            Fate::Sent => vec![wording::files_sent(count), t("caption_sent").to_string()],
            Fate::Parked => vec![wording::files_parked(count), t("parked_short").to_string()],
            Fate::Ready => {
                let short = t_with("files_short", &[("count", &wording::number(count))]);
                vec![wording::files(count), short, wording::number(count)]
            }
        }
    };
    let is_link = !parcel.items.is_empty() && pointed.is_none() && !is_adding;
    let over = look.over(look.surface);
    let name = t("this_computer");
    let fits = |text: &str, size: f32, font, width: f32| {
        measure(text, font, look.px(size).round(), f32::MAX).width <= width
    };
    // The words are on two lines near the middle: the circle is a little
    // narrower there.
    let name = match pointed {
        Some(item) => Some(title(
            &over,
            &item.name,
            13.0,
            over.heading,
            1.8 * radius,
            2,
        )),
        None => fits(name, 17.0, look.typo.bold, 1.8 * radius)
            .then(|| bold(&over, name, 17.0, over.heading)),
    };
    let mut details = details.into_iter();
    let detail = details.find(|text| fits(text, 12.0, look.typo.regular, 1.72 * radius));
    // The outline is half outside of the circle.
    let half = radius + plan.px(4.0);
    // Without the name, a number alone would say nothing: a document is above.
    let sheet = (name.is_none() && is_link).then(|| plan.px(SHEET.height));
    // The words lead to the list, as a link does.
    let link = detail.as_deref().filter(|_| is_link).map(|text| {
        let size =
            |size: f32, font, text: &str| measure(text, font, look.px(size).round(), f32::MAX);
        let detail = size(12.0, look.typo.regular, text);
        let above = sheet.unwrap_or_else(|| {
            let name = size(17.0, look.typo.bold, t("this_computer"));
            name.height
        });
        let tall = above + look.px(4.0) + detail.height;
        let corner = Point::new(half - detail.width / 2.0, half + tall / 2.0);
        let underline = Rectangle::new(corner, Size::new(detail.width, look.px(1.0)));
        let sheet = sheet.map(|height| Point::new(half, half - (tall - height) / 2.0));
        (underline, sheet)
    });
    let line = mix(look.surface, over.muted, 0.6);
    let detail = detail.map(|text| words(&over, text, 12.0, over.muted));
    let content = column![]
        .push(sheet.map(|height| space().height(height)))
        .push(name)
        .push(detail)
        .spacing(look.px(4.0))
        .align_x(Horizontal::Center);
    let awake = is_adding;
    let scale = plan.scale;
    let press = Press::new(content, move |frame, status| {
        shapes::centre(frame, &look, scale, status, awake);
        if let Some((underline, sheet)) = link {
            frame.fill_rectangle(underline.position(), underline.size(), line);
            if let Some(at) = sheet {
                shapes::document(frame, &look, at, 0.0, scale, 1.0);
            }
        }
    })
    .id(HERE)
    .disc(Disc {
        centre: Point::new(half, half),
        radius,
    })
    .on_press(if app.is_open() {
        Message::ClosePanel
    } else {
        Message::Open(Panel::Parcel)
    })
    .width(2.0 * half)
    .height(2.0 * half);
    pin(press)
        .x(plan.centre.x - half)
        .y(plan.centre.y - half)
        .into()
}

/// The four arms, each a way to add something. Their names show as long as no
/// road and no device is in the way, then under the pointer.
fn arms<'a>(app: &App, look: &Look, plan: &Plan) -> impl Iterator<Item = Element<'a, Message>> {
    let look = *look;
    let plan = *plan;
    let trips = trips(app, &plan);
    // What only waits hides the names that its road crosses, no others.
    let is_calm = trips.iter().all(|trip| trip.is_parked()) && plan.bloom() == 0.0;
    let seats = plan.seats();
    let devices: Vec<Rectangle> = app
        .seated(seats.len())
        .into_iter()
        .map(|(seat, _)| plan.taken(seats[seat]))
        .collect();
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
        let whole = Rectangle::new(corner, Size::new(width, height));
        let is_free = |trip: &Trip| !crosses(&whole, plan.centre, trip.parked, plan.px(22.0));
        let is_named = is_calm
            && !devices.iter().any(|device| device.intersects(&whole))
            && trips.iter().all(is_free);
        let hit = Point::new(middle.x - corner.x, height / 2.0);
        let centre = Point::ORIGIN + (plan.centre - corner);
        let outwards = Vector::new(x * FRAC_1_SQRT_2, y * FRAC_1_SQRT_2);
        let padding = if is_left {
            Padding::ZERO.right(2.0 * radius + 4.0)
        } else {
            Padding::ZERO.left(2.0 * radius + 4.0)
        };
        let color = if is_named { look.muted } else { look.text };
        let label = words(&look, name, 12.0, color).wrapping(iced::widget::text::Wrapping::None);
        let press = Press::new(label, move |frame, status| {
            shapes::arm(frame, &look, plan.scale, centre, outwards, status);
        })
        .shy(!is_named)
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

/// Whether the road between two points touches `area`. The document at its end
/// takes `side` on each side.
fn crosses(area: &Rectangle, from: Point, to: Point, side: f32) -> bool {
    const STEPS: u8 = 24;
    let area = area.expand(3.0);
    let way = to - from;
    let mut steps = (0..=STEPS).map(|step| from + way * (f32::from(step) / f32::from(STEPS)));
    let corner = Point::new(to.x - side, to.y - side);
    let document = Rectangle::new(corner, Size::new(2.0 * side, 2.0 * side));
    steps.any(|at| area.contains(at)) || document.intersects(&area)
}

/// How the last line under a device is written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Alarm,
    /// What a press would do.
    Action,
}

/// The last line under a device.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Caption {
    pub text: String,
    /// Says less, for a place where `text` does not fit.
    pub short: Option<String>,
    pub tone: Tone,
}

impl Caption {
    fn new(tone: Tone, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            short: None,
            tone,
        }
    }

    fn or(mut self, short: impl Into<String>) -> Self {
        self.short = Some(short.into());
        self
    }

    /// The one that fits in `width`.
    pub fn fit(&self, look: &Look, size: f32, width: f32) -> &str {
        let taken = measure(
            &self.text,
            look.typo.regular,
            look.px(size).round(),
            f32::MAX,
        );
        match &self.short {
            Some(short) if taken.width > width => short,
            _ => &self.text,
        }
    }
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
    let held = app.is_dragging().then(|| match app.held_over() {
        Some(Under::Spot(under)) if under == *spot => Held::Here,
        _ => Held::Elsewhere,
    });
    let is_here = held == Some(Held::Here);
    let (portrait, name, caption, panel) = match spot {
        Spot::Device(fingerprint) => {
            let Some(device) = app.device(fingerprint) else {
                return [space().into(), space().into()];
            };
            let caption = if is_here {
                on_drop(app, device)
            } else if app.pointed.as_ref() == Some(spot) {
                on_press(app, fingerprint)
            } else {
                caption(app, device)
            };
            let panel = Panel::Device(fingerprint.clone());
            let portrait = Portrait {
                held,
                ..portrait(app, device)
            };
            (Some(portrait), device.name.clone(), caption, panel)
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
                picked: false,
                held,
            };
            let caption = Caption::new(Tone::Plain, t("not_encrypted"));
            let panel = Panel::Unencrypted(address.clone());
            (Some(portrait), device.name.clone(), caption, panel)
        }
        Spot::Others(count) => (
            None,
            t("others").to_string(),
            Caption::new(Tone::Plain, wording::devices(*count as u64)),
            Panel::Others,
        ),
    };

    let scale = plan.target(1.0);
    let reach = portrait.map_or(34.0, |portrait| portrait.reach()) * scale;
    // Room for the ring of the keyboard, and to grow.
    let radius = portrait.map_or(reach, |portrait| portrait.most() * scale) + 7.0;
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
    .called(is_here)
    .disc(Disc {
        centre: Point::new(radius, radius),
        radius: reach,
    })
    .on_press(Message::Press(spot.clone()))
    .on_point(
        Message::Point(spot.clone(), true),
        Message::Point(spot.clone(), false),
    )
    .width(2.0 * radius)
    .height(2.0 * radius);
    let circle = pin(circle).x(seat.x - radius).y(seat.y - radius);

    let width = plan.name_width();
    let side = look.px(2.0);
    let room = width - 2.0 * side;
    let color = color(&look, caption.tone);
    let words = column![
        title(&look, &name, 15.0, look.heading, room, 1),
        one_line(&look, caption.fit(&look, 12.0, room), 12.0, color, room),
    ]
    .spacing(look.px(2.0))
    .align_x(Horizontal::Center);
    let label = line(&look, words, Message::Open(panel))
        .width(Length::Shrink)
        .align(Horizontal::Center, Vertical::Center)
        .padding([look.px(2.0), side]);
    let has_ring = portrait.is_some_and(|portrait| portrait.ring.is_some());
    let gap = NAME_GAP + if has_ring { 2.5 } else { 0.0 };
    // The rings go through the names. With high contrast they would cut the
    // letters.
    let label = container(label).style(move |_theme| container::Style {
        background: look.strong.then(|| look.ground.into()),
        ..container::Style::default()
    });
    let label = pin(container(label).center_x(width))
        .x(seat.x - width / 2.0)
        .y(seat.y + reach + look.px(gap - 2.0));
    [circle.into(), label.into()]
}

pub fn portrait(app: &App, device: &Device) -> Portrait {
    let transfer = app.last_trip(&device.fingerprint);
    let ring = transfer.and_then(|transfer| {
        let state = match &transfer.phase {
            Phase::Stopped(Failure::Cancelled) => return None,
            Phase::Waiting(_) if transfer.part_done() == 0.0 => return None,
            Phase::Waiting(_) => RingState::Paused,
            Phase::Stopped(_) => RingState::Broken,
            _ => RingState::Moving,
        };
        let part = transfer.part_done();
        Some(Ring { part, state })
    });
    let is_moving = ring.is_some_and(|ring| ring.state != RingState::Paused);
    Portrait {
        kind: device.kind,
        edge: match device.standing {
            Standing::Known(_) => Edge::Full,
            Standing::Unknown => Edge::Dashed,
            Standing::Impostor { .. } => Edge::Alarm,
        },
        away: !device.here && !is_moving,
        ring,
        picked: app.picked.contains(&device.fingerprint),
        held: None,
    }
}

/// What a drop on the device does.
fn on_drop(app: &App, device: &Device) -> Caption {
    let id = &device.fingerprint;
    let action = |key| Caption::new(Tone::Action, t(key));
    match app.on_drop(id) {
        OnPress::Look if matches!(device.standing, Standing::Impostor { .. }) => {
            Caption::new(Tone::Alarm, t("caption_impostor"))
        }
        OnPress::Look => action("drop_ask"),
        _ if !device.here => action("press_park"),
        _ if app.trip_with(id).is_some() => action("drop_next"),
        OnPress::SendText => action("press_text"),
        _ => action("drop_send").or(t("press_send_short")),
    }
}

/// What a press on the device does, while it is pointed at.
fn on_press(app: &App, fingerprint: &Fingerprint) -> Caption {
    let action = |key| Caption::new(Tone::Action, t(key));
    let is_away = app.device(fingerprint).is_some_and(|device| !device.here);
    match app.on_press(fingerprint) {
        OnPress::SendToAll => {
            let count = [("count", &*app.picked.len().to_string())];
            Caption::new(Tone::Action, t_with("press_all", &count))
        }
        // It leaves when the device is back.
        OnPress::SendFiles | OnPress::SendText if is_away => action("press_park"),
        OnPress::SendFiles => {
            let files = wording::files(app.state.parcel.files_for(fingerprint));
            let text = t_with("press_send", &[("files", &files)]);
            Caption::new(Tone::Action, text).or(t("press_send_short"))
        }
        OnPress::SendText => action("press_text"),
        OnPress::Follow => action("press_follow"),
        OnPress::Look => action("press_look"),
    }
}

/// The line under the name of a device: what happens with it, else who it is.
pub fn caption(app: &App, device: &Device) -> Caption {
    let plain = |text: &str| Caption::new(Tone::Plain, text);
    if let Some(transfer) = app.last_trip(&device.fingerprint)
        && let Some(told) = progress(transfer)
    {
        let waiting = app.waiting_for(&device.fingerprint).len() as u64;
        // The warning of a device goes before what waits for it.
        let is_alarm = matches!(device.standing, Standing::Impostor { .. });
        return match transfer.wait() {
            Some(_) if is_alarm => Caption::new(Tone::Alarm, t("caption_impostor")),
            Some(Wait::Away) if waiting > 1 => plain(&wording::parcels_waiting(waiting)),
            _ => told,
        };
    }
    let code = [("code", device.fingerprint.code())];
    match device.standing {
        Standing::Impostor { .. } => Caption::new(Tone::Alarm, t("caption_impostor")),
        _ if !device.here => plain(&seen(app, device)),
        Standing::Known(_) => plain(t("caption_known")),
        Standing::Unknown => {
            // A word for a feminine kind of device, in French.
            let key = if device.kind == Kind::Tablet {
                "caption_unknown_tablet"
            } else {
                "caption_unknown"
            };
            plain(&t_with(key, &code)).or(t_with("code", &code))
        }
    }
}

pub fn seen(app: &App, device: &Device) -> String {
    // Never seen by this version of the list.
    if device.last_seen == std::time::UNIX_EPOCH {
        return t("caption_away").to_string();
    }
    let when = wording::since(app.now, device.last_seen);
    t_with("seen", &[("when", &when)])
}

/// How far a transfer is, in a few words. `None` when there is nothing left to
/// say about it.
pub fn progress(transfer: &Transfer) -> Option<Caption> {
    let percent = wording::percent(transfer.part_done());
    let is_sending = transfer.direction == Direction::Sending;
    let plain = |text: String| Caption::new(Tone::Plain, text);
    let alarm = |text: String| Caption::new(Tone::Alarm, text);
    Some(match &transfer.phase {
        Phase::Waiting(wait) => match wait {
            Wait::Turn => plain(t("wait_turn").to_string()),
            Wait::Outdated => plain(t("wait_outdated").to_string()),
            Wait::Secrets => plain(t("wait_secrets").to_string()),
            _ if transfer.part_done() > 0.0 && !wait.is_refusal() => {
                plain(t_with("wait_cut", &[("percent", &percent)]))
            }
            Wait::Away | Wait::Cut => plain(t("wait_away").to_string()).or(t("wait_away_short")),
            Wait::Busy => plain(t("wait_busy").to_string()).or(t("wait_busy_short")),
            Wait::Stuck => plain(t("wait_stuck").to_string()),
            Wait::Blocked => plain(t("wait_blocked").to_string()),
        },
        Phase::Preparing => plain(t("caption_preparing").to_string()),
        Phase::Asking => plain(t("caption_asking").to_string()),
        Phase::Pin { .. } => plain(t("caption_pin").to_string()),
        Phase::Moving => match (transfer.silent, transfer.speed) {
            (Some(silent), _) => {
                let time = wording::lasting(silent.max(Duration::from_secs(1)));
                plain(t_with("caption_silent", &[("time", &time)]))
            }
            (None, Some(speed)) if speed > 0 => {
                plain(format!("{percent}, {}", wording::speed(speed))).or(percent)
            }
            _ => plain(percent),
        },
        Phase::Done if is_sending && transfer.files.done == 0 => {
            plain(t("caption_nothing").to_string())
        }
        Phase::Done => {
            let word = t(if is_sending {
                "caption_sent"
            } else {
                "caption_received"
            });
            match wording::part(transfer) {
                None => plain(word.to_string()),
                Some(part) => plain(format!("{word}, {part}")).or(part),
            }
        }
        Phase::Stopped(Failure::Cancelled) => return None,
        Phase::Stopped(Failure::Refused) => alarm(t("caption_refused").to_string()),
        // Nothing had left.
        Phase::Stopped(_) if transfer.bytes.done == 0 => alarm(
            t(if is_sending {
                "caption_not_sent"
            } else {
                "caption_not_received"
            })
            .to_string(),
        ),
        Phase::Stopped(_) => alarm(t_with("caption_cut", &[("percent", &percent)])),
    })
}

/// The colour of a caption on `look`.
pub fn color(look: &Look, tone: Tone) -> Color {
    match tone {
        Tone::Plain => look.muted,
        Tone::Alarm => look.error,
        Tone::Action => look.text,
    }
}
