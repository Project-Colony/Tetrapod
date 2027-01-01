//! The devices, each on a metal plate in a row on the ground, with Ajouter or
//! "+N" at the end of the row. What a press or a drop on each does.

use crate::app::{App, Message, OnPress, Panel, Spot, control};
use crate::engine::state::{Device, Direction, Kind, Phase, Standing, Transfer, Wait};
use crate::engine::{Failure, Fingerprint};
use crate::i18n::{t, t_with};
use crate::ui::Look;
use crate::ui::controls::one_line;
use crate::ui::deck::{BODY, Deck, HEAD, MID};
use crate::ui::fit::{fit, measure};
use crate::ui::icons::{self, Icon};
use crate::ui::plate::{self, Lamp, MARGIN, Plate};
use crate::ui::press::Press;
use crate::ui::shapes::{Edge, Portrait, Ring, RingState};
use crate::wording;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, pin, row, space, text};
use iced::{Color, Element, Padding, Point, Rectangle, Size};
use std::time::Duration;

/// The plate that adds a device by its address, for the keyboard.
pub const ADD: &str = "add";

/// The drawing in the corner of a plate, which opens the card of its device.
pub fn about(spot: &Spot) -> String {
    format!("about-{}", control(spot))
}

/// What files are held over, or were dropped on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Under {
    Spot(Spot),
    /// The ground, a card, or nothing: they join the parcel.
    Nothing,
}

/// The layout of the window with its plates, and who is on them.
#[derive(Debug, Clone)]
pub struct Row {
    pub deck: Deck,
    /// The devices that have a plate, in the order of the row.
    pub spots: Vec<Spot>,
    /// How many have none: they are behind "+N".
    pub others: usize,
}

/// Where the card in the corner is, or will be once it is drawn.
fn card(app: &App, deck: &Deck) -> Option<Rectangle> {
    let first = *app.cards().first()?;
    if let Some(card) = super::cards::place(app, deck) {
        return Some(card);
    }
    let wide = super::cards::is_wide(app, first);
    let (right, bottom) = deck.card_margins();
    let left = app.size.width - right - deck.card_width(wide);
    Some(Rectangle::new(
        Point::new(left, 0.0),
        Size::new(app.size.width - left, app.size.height - bottom),
    ))
}

/// How wide the drawing of a device is on its plate.
fn drawing(look: &Look, spot: &Spot, app: &App, first: bool) -> f32 {
    let size = look.px(if first { 48.0 } else { 26.0 });
    2.0 * Icon::of(kind_of(app, spot)).right_side() * size / 24.0
}

/// Nobody was ever found: the help takes the place of the plates.
pub fn is_empty(app: &App) -> bool {
    super::header::is_alone(app) && app.state.devices.is_empty() && app.state.unencrypted.is_empty()
}

/// Who sits on the plates of a row that has `slots` of them.
fn seated(app: &App, slots: usize) -> (Vec<Spot>, usize) {
    let all = app.guests();
    let devices = |seated: Vec<(usize, Spot)>| -> Vec<Spot> {
        let seated = seated.into_iter();
        let devices = seated.filter(|(_, spot)| !matches!(spot, Spot::Others(_)));
        devices.map(|(_, spot)| spot).collect()
    };
    if all <= slots {
        return (devices(app.seated(slots)), 0);
    }
    // "+N" goes at the end of the row, in the place of Ajouter.
    let spots = devices(app.seated_with_more(slots));
    let others = all - spots.len();
    (spots, others)
}

pub fn layout(app: &App, look: &Look) -> Row {
    let deck = Deck::new(app.size, look);
    let deck = if super::header::footer_fits(app, look, &deck).1 {
        deck.footer_on_two_lines()
    } else {
        deck
    };
    if is_empty(app) {
        return Row {
            deck: deck.empty(),
            spots: Vec::new(),
            others: 0,
        };
    }
    let (spots, others) = seated(app, deck.slots());
    let needs: Vec<f32> = spots
        .iter()
        .enumerate()
        .map(|(index, spot)| {
            // At rest: what a press or a drop would do is shortened to fit.
            let (name, caption) = words(app, spot, false);
            let first = index == 0;
            let size = if first { HEAD } else { MID };
            let font = if first {
                look.light(false)
            } else {
                look.typo.regular
            };
            let wide = |text: &str, size: f32, font| {
                measure(text, font, look.px(size).round(), f32::MAX).width
            };
            let caption = wide(&caption.text, BODY, look.typo.regular)
                + caption.code.as_deref().map_or(0.0, |code| {
                    look.px(7.0) + wide(code, BODY, look.typo.medium)
                });
            let drawing = drawing(look, spot, app, first);
            deck.need(first, wide(&name, size, font), caption, drawing)
        })
        .collect();
    let mut deck = deck.seat(&needs, true);
    // The plates stay where the hand knows them; those under a card wait for
    // it to go.
    let mut spots = spots;
    if let Some(card) = card(app, &deck) {
        let kept: Vec<(Rectangle, Spot)> = deck
            .plates
            .iter()
            .copied()
            .zip(spots)
            .filter(|(plate, _)| !plate.intersects(&card))
            .collect();
        (deck.plates, spots) = kept.into_iter().unzip();
        deck.last = deck.last.filter(|last| !last.intersects(&card));
    }
    Row {
        deck,
        spots,
        others,
    }
}

/// Who is under `at`: a plate, with a little room around it, since files are
/// heavier than a pointer.
pub fn under(app: &App, at: Point) -> Under {
    let look = Look::current(app.size);
    let row = layout(app, &look);
    if app.page.open || super::cards::place(app, &row.deck).is_some_and(|card| card.contains(at)) {
        return Under::Nothing;
    }
    let room = 8.0;
    let found = row
        .deck
        .plates
        .iter()
        .zip(&row.spots)
        .find(|(plate, _)| plate.expand(room).contains(at));
    if let Some((_, spot)) = found {
        return Under::Spot(spot.clone());
    }
    match row.deck.last {
        Some(last) if row.others > 0 && last.expand(room).contains(at) => {
            Under::Spot(Spot::Others(row.others))
        }
        _ => Under::Nothing,
    }
}

/// The plates, in the order of the keyboard: each device then its drawing, then
/// Ajouter or "+N".
pub fn view<'a>(app: &'a App, look: &Look, row: &Row) -> Vec<Element<'a, Message>> {
    let mut plates = Vec::new();
    for (index, (rect, spot)) in row.deck.plates.iter().zip(&row.spots).enumerate() {
        plates.extend(device(app, look, &row.deck, *rect, spot, index == 0));
    }
    if let Some(last) = row.deck.last {
        plates.push(if row.others > 0 {
            more(look, &row.deck, last, row.others)
        } else {
            add(look, &row.deck, last)
        });
    }
    plates
}

/// The name of a device and the line under it, as a plate shows them.
pub struct Words {
    pub text: String,
    /// The four characters of an unknown device, after its line.
    pub code: Option<String>,
    pub tone: Tone,
}

/// `live`: what the pointer and files held over the window change.
fn words(app: &App, spot: &Spot, live: bool) -> (String, Words) {
    let plain = |text: String| Words {
        text,
        code: None,
        tone: Tone::Plain,
    };
    match spot {
        Spot::Device(fingerprint) => {
            let Some(device) = app.device(fingerprint) else {
                return (String::new(), plain(String::new()));
            };
            let held =
                live && app.is_dragging() && app.held_over() == Some(Under::Spot(spot.clone()));
            let pointed = live && app.pointed.as_ref() == Some(spot);
            let caption = if held {
                on_drop(app, device)
            } else if pointed {
                on_press(app, fingerprint)
            } else {
                caption(app, device)
            };
            let is_plain = app.last_trip(fingerprint).is_none() && !held;
            let words = match device.standing {
                // The code goes after the word, in the colour of the names.
                Standing::Unknown if device.here && is_plain && !pointed => {
                    let key = if device.kind == Kind::Tablet {
                        "unknown_word_tablet"
                    } else {
                        "unknown_word"
                    };
                    Words {
                        text: t(key).to_string(),
                        code: Some(device.fingerprint.code().to_string()),
                        tone: Tone::Plain,
                    }
                }
                _ => Words {
                    text: caption.text,
                    code: None,
                    tone: caption.tone,
                },
            };
            (device.name.clone(), words)
        }
        Spot::Unencrypted(address) => {
            let mut devices = app.state.unencrypted.iter();
            let name = devices
                .find(|device| device.address == *address)
                .map_or_else(|| address.clone(), |device| device.name.clone());
            (name, plain(t("not_encrypted").to_string()))
        }
        Spot::Others(count) => (format!("+{count}"), plain(t("see_others").to_string())),
    }
}

/// How the lamp and the metal of a device look.
fn plate_of(app: &App, spot: &Spot, held: bool) -> Plate {
    let base = Plate {
        radius: 20.0,
        hot: held,
        ..Plate::default()
    };
    match spot {
        Spot::Device(fingerprint) => {
            let Some(device) = app.device(fingerprint) else {
                return base;
            };
            let transfer = app.last_trip(fingerprint);
            let part = transfer
                .filter(|transfer| {
                    !matches!(
                        transfer.phase,
                        Phase::Stopped(Failure::Cancelled) | Phase::Done
                    )
                })
                .map(Transfer::part_done)
                .filter(|part| *part > 0.0);
            let moving = transfer.is_some_and(|transfer| transfer.phase == Phase::Moving);
            let lamp = match (&device.standing, part) {
                (Standing::Impostor { .. }, _) => Lamp::Red,
                (_, Some(part)) => Lamp::Part(part),
                (Standing::Known(_), _) if device.here => Lamp::Lit,
                _ => Lamp::Off,
            };
            Plate {
                lamp,
                away: !device.here && !moving,
                chosen: app.picked.contains(fingerprint),
                ..base
            }
        }
        Spot::Unencrypted(_) => Plate {
            lamp: Lamp::Off,
            away: true,
            ..base
        },
        Spot::Others(_) => base,
    }
}

fn kind_of(app: &App, spot: &Spot) -> Kind {
    match spot {
        Spot::Device(fingerprint) => app.device(fingerprint).map_or(Kind::Computer, |it| it.kind),
        Spot::Unencrypted(address) => {
            let mut devices = app.state.unencrypted.iter();
            devices
                .find(|device| device.address == *address)
                .map_or(Kind::Computer, |device| device.kind)
        }
        Spot::Others(_) => Kind::Computer,
    }
}

/// A device: its plate, then the drawing that opens its card.
fn device<'a>(
    app: &'a App,
    look: &Look,
    deck: &Deck,
    rect: Rectangle,
    spot: &Spot,
    first: bool,
) -> Vec<Element<'a, Message>> {
    let words_look = plate::on(look);
    let held = app.is_dragging() && app.held_over() == Some(Under::Spot(spot.clone()));
    let plate = plate_of(app, spot, held);
    let (name, line) = words(app, spot, true);
    let big = first;
    let room = deck.words_in(&rect, first, drawing(look, spot, app, first));
    let name_font = if big {
        look.light(false)
    } else {
        look.typo.regular
    };
    // A name a little too long takes smaller letters before it is shortened.
    let design = look.px(if big { HEAD } else { MID }).round();
    let fits = |size: f32| measure(&name, name_font, size, f32::MAX).width <= room;
    let name_size = [1.0, 0.95, 0.9, 0.85]
        .map(|part| (design * part).round())
        .into_iter()
        .find(|size| fits(*size))
        .unwrap_or((design * 0.85).round());
    let name = fit(&name, name_font, name_size, room, 1);
    let name = text(name)
        .size(name_size)
        .font(name_font)
        .color(words_look.heading)
        .wrapping(text::Wrapping::None);
    let color = match line.tone {
        Tone::Plain => words_look.muted,
        Tone::Alarm => words_look.error,
        Tone::Action => words_look.text,
    };
    let code_room = line.code.as_deref().map_or(0.0, |code| {
        let size = look.px(BODY).round();
        look.px(7.0) + measure(code, look.typo.medium, size, f32::MAX).width
    });
    let caption = one_line(
        &words_look,
        &line.text,
        BODY,
        color,
        (room - code_room).max(0.0),
    );
    let code = line.code.map(|code| {
        text(code)
            .size(look.px(BODY).round())
            .font(look.typo.medium)
            .color(words_look.heading)
            .wrapping(text::Wrapping::None)
    });
    let below = row![caption].push(code).spacing(look.px(7.0));
    let content = column![name, below].spacing(look.px(if big { 1.0 } else { 0.0 }));
    let paint_look = *look;
    let press = Press::new(content, move |frame, status| {
        plate::paint(frame, &paint_look, plate, status);
    })
    .id(control(spot))
    .called(held)
    .on_press(Message::Press(spot.clone()))
    .on_point(
        Message::Point(spot.clone(), true),
        Message::Point(spot.clone(), false),
    )
    .align(Horizontal::Left, Vertical::Bottom)
    .padding(
        Padding::ZERO
            .left(MARGIN + look.px(34.0))
            .bottom(MARGIN + look.px(16.0) - look.px(BODY) * 0.29),
    )
    .width(rect.width + 2.0 * MARGIN)
    .height(rect.height + 2.0 * MARGIN);
    // A plate under files rises a little.
    let lift = if held { 6.0 } else { 0.0 };
    let press = pin(press).x(rect.x - MARGIN).y(rect.y - MARGIN - lift);
    // The drawing of the device, on the right.
    let icon = Icon::of(kind_of(app, spot));
    let (size, middle) = if big {
        let size = look.px(48.0);
        let x = rect.x + rect.width - look.px(28.0) - icon.right_side() * size / 24.0;
        (size, Point::new(x, rect.y + rect.height / 2.0))
    } else {
        let size = look.px(26.0);
        let x = rect.x + rect.width - look.px(18.0) - icon.right_side() * size / 24.0;
        (size, Point::new(x, rect.y + look.px(28.0)))
    };
    let lit = matches!(plate.lamp, Lamp::Lit);
    let icon_look = *look;
    let side = size + 2.0 * look.px(8.0);
    let ink = if lit && !look.strong {
        crate::ui::look::mix(look.lamp, Color::WHITE, 0.62)
    } else if lit {
        plate::on(look).heading
    } else {
        plate::on(look).muted
    };
    let glow = look.lamp;
    let line = look.px(1.6);
    // Under files, the files that the pointer carries take its place.
    let drawing = Press::new(space(), move |frame, status| {
        if held {
            return;
        }
        let centre = Point::new(frame.width() / 2.0, frame.height() / 2.0);
        let ink = crate::ui::look::mix(ink, icon_look.heading, status.hover);
        if lit && !icon_look.strong {
            icons::lit(frame, icon, centre, size, glow, ink, line);
        } else {
            icons::draw(frame, icon, centre, size, ink, line);
        }
        if status.focused {
            let ring = iced::widget::canvas::Path::rounded_rectangle(
                Point::new(1.0, 1.0),
                Size::new(frame.width() - 2.0, frame.height() - 2.0),
                iced::border::radius(8.0),
            );
            frame.stroke(
                &ring,
                iced::widget::canvas::Stroke::default()
                    .with_color(icon_look.ring())
                    .with_width(2.0),
            );
        }
    })
    .id(about(spot))
    .on_press(Message::Open(panel_of(spot)))
    .width(side)
    .height(side);
    let drawing = pin(drawing)
        .x(middle.x - side / 2.0)
        .y(middle.y - side / 2.0 - lift);
    vec![press.into(), drawing.into()]
}

/// The card of what is on a plate.
fn panel_of(spot: &Spot) -> Panel {
    match spot {
        Spot::Device(fingerprint) => Panel::Device(fingerprint.clone()),
        Spot::Unencrypted(address) => Panel::Unencrypted(address.clone()),
        Spot::Others(_) => Panel::Others,
    }
}

/// The plate at the end: a word, a line, a drawing in its corner.
fn end<'a>(
    look: &Look,
    deck: &Deck,
    rect: Rectangle,
    id: String,
    words: (String, String),
    icon: Icon,
    message: Message,
) -> Element<'a, Message> {
    let words_look = plate::on(look);
    let room = (rect.width - look.px(20.0 + 12.0)).max(0.0);
    let square = deck.small;
    let has_drawing = !(square && words.0.starts_with('+'));
    let content: Element<'a, Message> = if square {
        // A square: the "+N" alone, or the drawing alone.
        if words.0.starts_with('+') {
            text(words.0)
                .size(look.px(MID).round())
                .font(look.typo.regular)
                .color(words_look.heading)
                .into()
        } else {
            space().into()
        }
    } else {
        column![
            one_line(&words_look, &words.0, MID, words_look.heading, room),
            one_line(&words_look, &words.1, BODY, words_look.muted, room),
        ]
        .into()
    };
    let paint_look = *look;
    let icon_size = look.px(if square { 24.0 } else { 26.0 });
    let plate = Plate {
        radius: 20.0,
        ..Plate::default()
    };
    let corner = look.px(30.0);
    let top = look.px(28.0);
    let line = look.px(1.6);
    let press = Press::new(content, move |frame, status| {
        plate::paint(frame, &paint_look, plate, status);
        if has_drawing {
            let centre = if square {
                Point::new(frame.width() / 2.0, frame.height() / 2.0)
            } else {
                Point::new(frame.width() - MARGIN - corner, MARGIN + top)
            };
            let ink = crate::ui::look::mix(
                plate::on(&paint_look).muted,
                paint_look.heading,
                status.hover,
            );
            icons::draw(frame, icon, centre, icon_size, ink, line);
        }
    })
    .id(id)
    .on_press(message)
    .width(rect.width + 2.0 * MARGIN)
    .height(rect.height + 2.0 * MARGIN);
    let press = if square {
        press
    } else {
        press.align(Horizontal::Left, Vertical::Bottom).padding(
            Padding::ZERO
                .left(MARGIN + look.px(20.0))
                .bottom(MARGIN + look.px(16.0) - look.px(BODY) * 0.29),
        )
    };
    pin(press).x(rect.x - MARGIN).y(rect.y - MARGIN).into()
}

fn add<'a>(look: &Look, deck: &Deck, rect: Rectangle) -> Element<'a, Message> {
    let words = (t("add_word").to_string(), t("by_address").to_string());
    end(
        look,
        deck,
        rect,
        ADD.to_string(),
        words,
        Icon::Plus,
        Message::Open(Panel::Address),
    )
}

fn more<'a>(look: &Look, deck: &Deck, rect: Rectangle, count: usize) -> Element<'a, Message> {
    let spot = Spot::Others(count);
    let words = (format!("+{count}"), t("see_others").to_string());
    end(
        look,
        deck,
        rect,
        control(&spot),
        words,
        Icon::Down,
        Message::Press(spot),
    )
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
