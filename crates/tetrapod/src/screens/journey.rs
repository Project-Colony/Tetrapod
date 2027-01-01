//! The journey: the files on their way, one column for each of the two
//! transfers begun last and a line for those that wait their turn; the files
//! that come in; and what came of them, with what failed and what to do about
//! it. "En route" and "C'est arrivé" of the design.

use super::cards::arrived::failures_text;
use crate::app::{App, CARD, Message};
use crate::engine::state::{Direction, Phase, Transfer, Wait};
use crate::i18n::{t, t_with};
use crate::ui::Look;
use crate::ui::controls::{self, action, lamp_link, one_line, words};
use crate::ui::deck::{BIG, BODY, Deck, HEAD, MID};
use crate::ui::fit::measure;
use crate::ui::icons::{self, Icon};
use crate::ui::look::mix;
use crate::ui::scene::{Calm, Fall};
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::canvas::{self, Frame, Geometry, Path};
use iced::widget::{Row, canvas as canvas_widget, column, container, pin, row, space, text};
use iced::{Color, Element, Length, Padding, Point, Rectangle, Renderer, Size, Theme, mouse};
use std::time::Duration;
use tetrapod_scene::{Placed, Scene};

/// How many transfers fly at once on the scene; the others are one line.
pub const FLYING: usize = 2;
/// "Envoyer autre chose", for the keyboard.
pub const LEAVE: &str = "leave-journey";
/// The way to stop a transfer of the journey, for the keyboard.
pub fn cancel_id(id: u64) -> String {
    format!("cancel-{id}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// Files leave for one or two devices.
    Going,
    /// Files come in.
    Coming,
    /// What came of a transfer.
    Over,
}

#[derive(Debug, Clone)]
pub struct Journey<'a> {
    pub way: Way,
    /// The columns, the main one first.
    pub shown: Vec<&'a Transfer>,
    /// What waits its turn, and what runs beside the columns.
    pub next: Vec<&'a Transfer>,
}

impl Journey<'_> {
    /// The picture under it: from above while files travel, the terrace of the
    /// device once they are there, the visitor for what comes in.
    pub fn scene(&self) -> Scene {
        match (self.way, self.shown.first()) {
            // The files are in the hold while the other device is asked, as
            // the approved take-off shows; every byte sent, the ship waits
            // over the terrace of the device for its answer.
            (Way::Going, Some(first)) if first.phase != Phase::Moving => Scene::Ramp,
            (Way::Going, Some(first))
                if first.bytes.total > 0 && first.bytes.done >= first.bytes.total =>
            {
                Scene::Arrival
            }
            (Way::Going, _) => Scene::Flight,
            (Way::Coming, _) => Scene::Landing,
            (Way::Over, Some(first)) if first.direction == Direction::Receiving => Scene::Landing,
            // Cut on the way, or refused: the ship has not arrived.
            (Way::Over, Some(first)) if first.phase != Phase::Done => Scene::Flight,
            (Way::Over, _) => Scene::Arrival,
        }
    }

    /// The transfers it tells of.
    pub fn ids(&self) -> Vec<u64> {
        self.shown
            .iter()
            .chain(&self.next)
            .map(|one| one.id)
            .collect()
    }
}

/// Whether a transfer is told as over: its result, or a send that went well
/// and is told for a few seconds.
fn is_told(transfer: &Transfer) -> bool {
    crate::app::has_result(transfer)
        || (transfer.direction == Direction::Sending && transfer.phase == Phase::Done)
}

/// A transfer on its way: files move between the two devices.
fn travels(transfer: &Transfer) -> bool {
    matches!(
        transfer.phase,
        Phase::Preparing | Phase::Asking | Phase::Moving
    )
}

/// What the journey shows now, if the user did not leave it.
pub fn of(app: &App) -> Option<Journey<'_>> {
    let journey = all(app)?;
    let ids = journey.ids();
    let is_left = !ids.is_empty() && ids.iter().all(|id| app.left.contains(id));
    (!is_left).then_some(journey)
}

/// The same, left or not.
pub fn all(app: &App) -> Option<Journey<'_>> {
    let transfers = &app.state.transfers;
    let running: Vec<&Transfer> = transfers.iter().filter(|one| travels(one)).collect();
    let turn = transfers
        .iter()
        .filter(|one| one.direction == Direction::Sending && one.wait() == Some(Wait::Turn));
    if !running.is_empty() {
        let going = running
            .iter()
            .any(|one| one.direction == Direction::Sending);
        // The two begun last fly; the engine lists them in the order they
        // began.
        let split = running.len().saturating_sub(FLYING);
        let (beside, shown) = running.split_at(split);
        let mut shown = shown.to_vec();
        shown.reverse();
        let next = beside.iter().copied().chain(turn).collect();
        return Some(Journey {
            way: if going { Way::Going } else { Way::Coming },
            shown,
            next,
        });
    }
    let over = transfers.iter().find(|one| is_told(one))?;
    Some(Journey {
        way: Way::Over,
        shown: vec![over],
        next: turn.collect(),
    })
}

/// The places of the journey in the window, from the numbers of `pc.py`: a
/// main column from 32 to 612 and a second from 668 to 1068, on lines that sit
/// on the footer.
pub struct Places {
    pub columns: [(f32, f32); 2],
    pub figure: f32,
    pub speed: f32,
    pub bar: f32,
    pub line: f32,
    pub buttons: f32,
    pub last: f32,
    /// The side of the buttons of a result.
    pub actions: (f32, f32),
}

impl Places {
    pub fn new(deck: &Deck) -> Self {
        let px = |length: f32| deck.px(length);
        let (left, right) = (deck.left, deck.right);
        let row = right - left;
        let columns = if deck.small {
            [(left, right), (left, right)]
        } else {
            let first = left + row * 580.0 / 1036.0;
            let second = left + row * 636.0 / 1036.0;
            [(left, first), (second, right)]
        };
        let last = deck.footer;
        Self {
            columns,
            figure: last - px(104.0),
            speed: last - px(128.0),
            bar: last - px(84.0),
            line: last - px(45.0),
            buttons: last - px(72.0),
            last,
            actions: columns[1],
        }
    }
}

/// The veil under the figures, darker than the one under the plates: the
/// stops of the design in a window of 720, on the last line, a little darker
/// for the quiet words beside the big figure. The visitor of the landing has
/// white steam under the figure: its veil starts higher.
pub fn bottom(deck: &Deck, scene: Scene) -> Vec<(f32, f32)> {
    let last = deck.footer;
    let px = |length: f32| deck.px(length);
    let stops: [(f32, f32); 4] = if scene == Scene::Landing {
        [(300.0, 0.0), (236.0, 0.48), (176.0, 0.8), (96.0, 0.9)]
    } else {
        // A little darker than the design beside the figure: the dust of a
        // take-off passes under its quiet words.
        [(276.0, 0.0), (206.0, 0.36), (146.0, 0.79), (66.0, 0.88)]
    };
    stops
        .into_iter()
        .map(|(up, part)| (last - px(up), part))
        .chain([(deck.window.height, 0.95)])
        .collect()
}

/// The headline of the journey and the line under it.
pub fn headline(journey: &Journey<'_>) -> (String, String) {
    let Some(first) = journey.shown.first() else {
        return (String::new(), String::new());
    };
    match journey.way {
        Way::Going if journey.shown.len() > 1 => {
            let bytes = journey.shown.iter().map(|one| one.bytes.total).sum();
            let count = wording::devices(journey.shown.len() as u64);
            let under = t_with(
                "parcel_total",
                &[("files", &count), ("size", &wording::size(bytes))],
            );
            (t("journey_going").to_string(), under)
        }
        Way::Going => (t("journey_going").to_string(), sized(first)),
        Way::Coming => {
            let what = wording::what(first);
            (
                first.peer.name.clone(),
                t_with("journey_coming", &[("what", &what)]),
            )
        }
        Way::Over => match (&first.phase, first.direction) {
            (Phase::Done, Direction::Sending) => (
                t("journey_arrived").to_string(),
                wording::size(first.bytes.done),
            ),
            (Phase::Done, Direction::Receiving) => {
                let key = if first.is_whole() {
                    "journey_sent_all"
                } else {
                    "journey_sent_part"
                };
                (first.peer.name.clone(), t(key).to_string())
            }
            (Phase::Stopped(why), _) => (
                first.peer.name.clone(),
                first_sentence(&wording::explain(why)),
            ),
            _ => (first.peer.name.clone(), String::new()),
        },
    }
}

/// The first sentence of an explanation, for a line under a headline.
fn first_sentence(text: &str) -> String {
    match text.split_once(". ") {
        Some((first, _)) => format!("{first}."),
        None => text.to_string(),
    }
}

/// "Vacances, 1,2 Go".
fn sized(transfer: &Transfer) -> String {
    let what = wording::what(transfer);
    if transfer.text.is_some() || transfer.bytes.total == 0 {
        return what;
    }
    let size = wording::size(transfer.bytes.total);
    t_with("parcel_total", &[("files", &what), ("size", &size)])
}

/// Everything the journey puts over the scene, in the order of the keyboard.
pub fn view<'a>(
    app: &'a App,
    look: &Look,
    deck: &Deck,
    journey: &Journey<'a>,
) -> Vec<Element<'a, Message>> {
    let scene = look.on_scene();
    let places = Places::new(deck);
    let mut parts: Vec<Element<'a, Message>> = Vec::new();
    let alive = app.scene_alive(true);
    // On the graphics card the light of the device comes nearer with the
    // bytes: its name goes with it.
    let frame = alive.then(|| app.play.frame(app.scene_now()));
    let reach = frame.as_ref().map(|frame| {
        let live = frame
            .shown
            .iter()
            .find(|shown| shown.scene == Scene::Flight)
            .map_or(0.0, |shown| shown.live);
        (frame.light.0, live)
    });
    // While the ship takes off the ramp or the dust still shows: no name in
    // the sky yet.
    let in_the_air = frame.as_ref().is_none_or(|frame| {
        frame.weight(Scene::Flight) + frame.weight(Scene::Arrival) >= 0.5 && frame.dust < 0.5
    });
    let lit = lights_at(deck, journey, reach);
    let radius = frame.as_ref().map(|frame| frame.light.1);
    parts.push(
        canvas_widget(beacons(
            look,
            deck,
            journey,
            (alive, in_the_air, radius),
            lit.clone(),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into(),
    );
    if in_the_air {
        parts.extend(names(&scene, deck, journey, lit));
    }
    for (index, transfer) in journey.shown.iter().enumerate() {
        let main = index == 0;
        // One column under a small window.
        if deck.small && !main {
            break;
        }
        let column = places.columns[index];
        parts.extend(match journey.way {
            Way::Over => result(app, &scene, &places, column, transfer),
            _ => running(&scene, &places, column, transfer, main),
        });
    }
    parts.push(bottom_line(app, &scene, deck, &places, journey));
    parts
}

/// A number in the thin letters of the design, with its unit after it.
fn figure<'a>(
    look: &Look,
    number: String,
    unit: String,
    size: f32,
    extra: bool,
) -> Element<'a, Message> {
    let unit_size = if size >= BIG { HEAD } else { MID };
    let number = text(number)
        .size(look.px(size).round())
        .font(look.light(extra))
        .color(look.heading)
        .wrapping(text::Wrapping::None);
    let unit = text(unit)
        .size(look.px(unit_size).round())
        .font(look.light(extra))
        .color(look.heading)
        .wrapping(text::Wrapping::None);
    // On the baseline of the number: below it a line keeps 0.29 of its size.
    let lower = BELOW_BASELINE * look.px(size - unit_size);
    row![number, container(unit).padding(Padding::ZERO.bottom(lower))]
        .spacing(look.px(6.0))
        .align_y(Vertical::Bottom)
        .into()
}

/// What a line of text keeps under its baseline, in sizes of its letters: the
/// Colony font in a line of 1.3.
const BELOW_BASELINE: f32 = 1.3 - crate::ui::deck::ASCENT;

/// Something smaller put on the baseline of a figure of `size`.
fn on_baseline<'a>(
    look: &Look,
    content: impl Into<Element<'a, Message>>,
    size: f32,
    small: f32,
) -> Element<'a, Message> {
    let lower = BELOW_BASELINE * look.px(size - small);
    container(content)
        .padding(Padding::ZERO.bottom(lower))
        .into()
}

/// The baseline of `size` letters at `baseline`, as the top of their line.
fn top(look: &Look, baseline: f32, size: f32) -> f32 {
    Deck::top_of(baseline, look.px(size).round())
}

/// The line of progress: a rail, the part done, a glow at its end.
struct Bar {
    look: Look,
    part: f32,
}

impl<Message> canvas::Program<Message> for Bar {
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
        let look = &self.look;
        let middle = bounds.height / 2.0;
        let rail = Path::rounded_rectangle(
            Point::new(0.0, middle - 1.5),
            Size::new(bounds.width, 3.0),
            iced::border::radius(1.5),
        );
        frame.fill(
            &rail,
            Color {
                a: 0.22,
                ..look.heading
            },
        );
        let done = bounds.width * self.part.clamp(0.0, 1.0);
        if done > 0.0 {
            let fill = Path::rounded_rectangle(
                Point::new(0.0, middle - 1.5),
                Size::new(done, 3.0),
                iced::border::radius(1.5),
            );
            frame.fill(&fill, look.lamp_text());
        }
        if self.part < 0.95 && !look.strong {
            for (radius, alpha) in [(8.0, 0.18), (5.0, 0.3), (2.5, 0.9)] {
                let glow = Path::circle(Point::new(done, middle), radius);
                frame.fill(
                    &glow,
                    Color {
                        a: alpha,
                        ..mix(look.lamp, Color::WHITE, 0.3)
                    },
                );
            }
        }
        vec![frame.into_geometry()]
    }
}

fn bar<'a>(look: &Look, part: f32, (left, right): (f32, f32), y: f32) -> Element<'a, Message> {
    let bar = canvas_widget(Bar { look: *look, part })
        .width(right - left + 8.0)
        .height(18.0);
    pin(bar).x(left).y(y + 1.5 - 9.0).into()
}

/// A transfer on its way: how far, how fast, how long still, the files, and
/// the way to stop it.
fn running<'a>(
    look: &Look,
    places: &Places,
    (left, right): (f32, f32),
    transfer: &'a Transfer,
    main: bool,
) -> Vec<Element<'a, Message>> {
    let mut parts = Vec::new();
    let part = transfer.part_done();
    let percent = (part * 100.0).floor().clamp(0.0, 99.0) as u64;
    let size = if main { BIG } else { HEAD };
    let number = figure(look, percent.to_string(), "%".to_string(), size, main);
    let x = if main { left - 4.0 } else { left - 2.0 };
    parts.push(pin(number).x(x).y(top(look, places.figure, size)).into());
    // Speed and time left, on the right of the column.
    let (fast, left_time) = match (transfer.silent, transfer.speed) {
        (Some(silent), _) => {
            let time = wording::lasting(silent.max(Duration::from_secs(1)));
            (t_with("caption_silent", &[("time", &time)]), None)
        }
        (None, Some(speed)) if speed > 0 && transfer.phase == Phase::Moving => (
            wording::speed(speed),
            transfer
                .time_left()
                .map(|time| t_with("time_left", &[("time", &wording::lasting(time))])),
        ),
        _ => (String::new(), None),
    };
    let width = right - left;
    let fast = container(words(look, fast, MID, look.heading).wrapping(text::Wrapping::None))
        .align_right(width);
    parts.push(pin(fast).x(left).y(top(look, places.speed, MID)).into());
    if let Some(left_time) = left_time {
        let soon =
            container(words(look, left_time, BODY, look.muted).wrapping(text::Wrapping::None))
                .align_right(width);
        parts.push(pin(soon).x(left).y(top(look, places.figure, BODY)).into());
    }
    parts.push(bar(look, part, (left, right), places.bar));
    // What travels, or why it does not move yet.
    let line = match transfer.phase {
        Phase::Moving if transfer.files.total > 1 => {
            let done = wording::arrived(transfer.files.done, transfer.files.total);
            if main || transfer.title.is_empty() {
                done
            } else {
                format!("{}, {done}", transfer.title)
            }
        }
        Phase::Moving => wording::what(transfer),
        _ => super::plates::progress(transfer)
            .map(|caption| caption.text)
            .unwrap_or_default(),
    };
    let cancel_width = look.px(120.0);
    let room = (width - cancel_width - look.px(16.0)).max(look.px(60.0));
    parts.push(
        pin(one_line(look, &line, BODY, look.heading, room))
            .x(left)
            .y(top(look, places.line, BODY))
            .into(),
    );
    let cancel = controls::button(
        look,
        t("cancel"),
        false,
        Some(Message::CancelTransfer(transfer.id)),
        cancel_width,
    );
    let cancel = cancel.id(cancel_id(transfer.id));
    parts.push(
        pin(cancel)
            .x(right - cancel_width - crate::ui::plate::MARGIN)
            .y(places.buttons - crate::ui::plate::MARGIN)
            .into(),
    );
    parts
}

/// What came of a transfer: how many files, what failed and why, and what to do
/// now. The notes that have no place in the design go above the figure.
fn result<'a>(
    app: &'a App,
    look: &Look,
    places: &Places,
    (left, right): (f32, f32),
    transfer: &'a Transfer,
) -> Vec<Element<'a, Message>> {
    let mut parts = Vec::new();
    let is_sending = transfer.direction == Direction::Sending;
    let width = right - left;
    // "24 photos sur 25", or the name of a text.
    let (number, unit) = if transfer.text.is_some() {
        (t("text_title").to_string(), String::new())
    } else {
        let done = transfer.files.done;
        let key = if done == 1 { "unit_one" } else { "unit_many" };
        (wording::number(done), t(key).to_string())
    };
    let mut head = Row::new().push(figure(look, number, unit, BIG, true));
    if transfer.files.done != transfer.files.total && transfer.text.is_none() {
        let total = wording::number(transfer.files.total);
        let out_of = words(
            look,
            t_with("out_of", &[("total", &total)]),
            MID,
            look.muted,
        );
        head = head.push(on_baseline(look, out_of, BIG, MID));
    }
    let head = head.spacing(look.px(14.0)).align_y(Vertical::Bottom);
    parts.push(
        pin(head)
            .x(left - 4.0)
            .y(top(look, places.figure, BIG))
            .into(),
    );
    if !is_sending {
        let size = container(words(
            look,
            wording::size(transfer.bytes.done),
            MID,
            look.heading,
        ))
        .align_right(width);
        parts.push(pin(size).x(left).y(top(look, places.speed, MID)).into());
    }
    // The part of the files that arrived, as the figure says.
    let part = match transfer.files.total {
        0 => transfer.part_done(),
        total => transfer.files.done as f32 / total as f32,
    };
    parts.push(bar(look, part, (left, right), places.bar));

    // The first failure with its way out, or where the files are.
    let failed = transfer.failures.len() as u64;
    let line: Element<'a, Message> = if let Some(first) = transfer.failures.first() {
        let retry = (is_sending && failed == 1)
            .then(|| lamp_link(look, t("retry_word"), Message::SendAgain(transfer.id)).id(CARD));
        let drawing = icons::element(
            Icon::of_file(&first.name),
            look.px(22.0),
            look.muted,
            look.px(1.6),
        );
        let size = look.px(BODY).round();
        let name_width = measure(&first.name, look.typo.regular, size, f32::MAX).width + 1.0;
        let retry_width = if is_sending && failed == 1 {
            measure(t("retry_word"), look.typo.medium, size, f32::MAX).width + look.px(18.0)
        } else {
            0.0
        };
        let name_room = name_width.min(width * 0.45);
        let reason_room =
            (width - name_room - retry_width - look.px(22.0 + 30.0)).max(look.px(60.0));
        // The whole explanation where it fits, else its first sentence: the
        // list that Copier la liste gives has the rest.
        let whole = wording::after_name(&first.why);
        let reason = |text: &str| match failed {
            1 => text.to_string(),
            _ => format!("{text}, {}", wording::others(failed - 1)),
        };
        let fits =
            |text: &str| measure(text, look.typo.regular, size, f32::MAX).width <= reason_room;
        let reason = if fits(&reason(&whole)) {
            reason(&whole)
        } else {
            reason(first_sentence(&whole).trim_end_matches('.'))
        };
        row![
            drawing,
            one_line(look, &first.name, BODY, look.heading, name_room),
            container(one_line(look, &reason, BODY, look.muted, reason_room)).width(Length::Fill),
        ]
        .push(retry)
        .spacing(look.px(10.0))
        .align_y(Vertical::Center)
        .into()
    } else if let (Some(folder), false) = (&transfer.folder, is_sending) {
        let place = wording::landed(transfer, folder);
        let paths = wording::copy_paths(transfer.received.len());
        let copy = (!transfer.received.is_empty())
            .then(|| lamp_link(look, paths, Message::CopyPaths(transfer.id)));
        row![container(one_line(look, &place, BODY, look.muted, width * 0.6)).width(Length::Fill)]
            .push(copy)
            .align_y(Vertical::Center)
            .into()
    } else if let Phase::Stopped(_) = transfer.phase {
        let left = transfer.files.total.saturating_sub(transfer.files.done);
        words(look, wording::left_to_redo(left), BODY, look.muted).into()
    } else {
        space().into()
    };
    parts.push(
        pin(container(line).width(width))
            .x(left)
            .y(top(look, places.line, BODY) - look.px(4.0))
            .into(),
    );

    // What the old card said beside: files left there, known, refused, renewed,
    // kept after a cut.
    let left_there = transfer.left_there();
    let mut notes: Vec<Element<'a, Message>> = Vec::new();
    if is_sending && left_there > 0 {
        notes.push(words(look, wording::left_there(left_there), BODY, look.muted).into());
    }
    if transfer.known > 0 {
        notes.push(
            row![
                words(look, wording::known_left(transfer.known), BODY, look.muted),
                lamp_link(look, t("take_all"), Message::TakeAgain(transfer.id)),
            ]
            .spacing(look.px(8.0))
            .align_y(Vertical::Center)
            .into(),
        );
    }
    if let Some(refused) = wording::refused_count(transfer.refused) {
        notes.push(words(look, refused, BODY, look.muted).into());
    }
    if !transfer.renewed.is_empty() {
        let names = wording::some_of(&transfer.renewed);
        notes.push(
            words(
                look,
                t_with("result_renewed", &[("files", &names)]),
                BODY,
                look.muted,
            )
            .into(),
        );
    }
    if !is_sending && matches!(transfer.phase, Phase::Stopped(_)) && !transfer.received.is_empty() {
        notes.push(words(look, t("result_kept"), BODY, look.muted).into());
    }
    if is_sending && transfer.phase == Phase::Done && transfer.files.done == 0 {
        notes.push(words(look, t("result_nothing_desc"), BODY, look.muted).into());
    }
    if !notes.is_empty() {
        let count = notes.len() as f32;
        let height = count * look.px(BODY) * 1.3 + (count - 1.0) * look.px(4.0);
        let notes = column(notes).spacing(look.px(4.0)).width(width);
        let y = top(look, places.figure, BIG) - height - look.px(8.0);
        parts.push(pin(notes).x(left).y(y).into());
    }

    // The buttons, on the right.
    let mut buttons: Vec<(String, bool, Message)> = Vec::new();
    if is_sending {
        let retry = match &transfer.phase {
            Phase::Stopped(_) if transfer.files.done > 0 => Some(t("send_rest").to_string()),
            Phase::Stopped(_) => Some(t("send_again").to_string()),
            _ if failed > 1 => Some(wording::retry(failed)),
            _ if failed == 0 && !transfer.is_whole() => Some(t("offer_again").to_string()),
            _ => None,
        };
        if failed > 0 {
            buttons.push((
                t("copy_list").to_string(),
                false,
                Message::Copy(failures_text(transfer)),
            ));
        }
        match retry {
            Some(retry) => {
                buttons.push((
                    t("done_word").to_string(),
                    false,
                    Message::Dismiss(transfer.id),
                ));
                buttons.push((retry, true, Message::SendAgain(transfer.id)));
            }
            None => buttons.push((
                t("done_word").to_string(),
                true,
                Message::Dismiss(transfer.id),
            )),
        }
    } else {
        if !transfer.received.is_empty() && transfer.folder.is_some() {
            buttons.push((
                t("show_word").to_string(),
                false,
                Message::ShowReceived(transfer.id),
            ));
            buttons.push((
                t("copy").to_string(),
                false,
                Message::CopyReceived(transfer.id),
            ));
        }
        buttons.push((
            t("done_word").to_string(),
            true,
            Message::Dismiss(transfer.id),
        ));
    }
    let _ = app;
    // The way to send again a single failure has the place of the keyboard.
    let link_first = is_sending && failed == 1;
    parts.push(actions(look, places, buttons, !link_first));
    parts
}

/// Buttons in a row that ends on the right of the window.
fn actions<'a>(
    look: &Look,
    places: &Places,
    buttons: Vec<(String, bool, Message)>,
    main_first: bool,
) -> Element<'a, Message> {
    let (left, right) = places.actions;
    let gap = look.px(16.0);
    let margin = crate::ui::plate::MARGIN;
    let widths: Vec<f32> = buttons
        .iter()
        .map(|(label, main, _)| {
            let font = if *main {
                look.typo.bold
            } else {
                look.typo.medium
            };
            let words = measure(label, font, look.px(BODY).round(), f32::MAX).width;
            (words + look.px(40.0)).max(look.px(120.0))
        })
        .collect();
    let all: f32 = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
    // Large texts: the buttons take room on the left before they shrink.
    let left = left.min(right - all).max(places.columns[0].0);
    let scale = if all > right - left {
        (right - left) / all
    } else {
        1.0
    };
    let row = Row::with_children(buttons.into_iter().zip(widths).map(
        |((label, main, message), width)| {
            let button = controls::button(look, &label, main, Some(message), width * scale);
            if main && main_first {
                button.id(CARD).into()
            } else {
                button.into()
            }
        },
    ))
    .spacing(gap * scale - 2.0 * margin);
    let row = container(row).align_right(right - left + margin);
    pin(row).x(left).y(places.buttons - margin).into()
}

/// "Ensuite : Tablette, 1 fichier" on the left, "Envoyer autre chose" on the
/// right.
fn bottom_line<'a>(
    app: &App,
    look: &Look,
    deck: &Deck,
    places: &Places,
    journey: &Journey<'a>,
) -> Element<'a, Message> {
    let _ = app;
    let next = journey.next.first().map(|first| {
        let what = match first.text {
            Some(_) => wording::what(first),
            None => wording::files(first.files.total),
        };
        let what = format!("{}, {what}", first.peer.name);
        let what = match journey.next.len() {
            1 => what,
            count => format!("{what} {}", wording::others(count as u64 - 1)),
        };
        t_with("then_line", &[("what", &what)])
    });
    // What the way back to the plates leaves of the row.
    let size = look.px(BODY).round();
    let leave_width = measure(t("send_else"), look.typo.medium, size, f32::MAX).width
        + look.px(24.0 + 10.0 + 8.0 + 16.0);
    let room = (deck.right - deck.left - leave_width).max(look.px(60.0));
    let next = next.map(|next| one_line(look, &next, BODY, look.muted, room));
    let leave = action(
        look,
        Icon::Plus,
        t("send_else"),
        None,
        Some(Message::LeaveJourney),
    )
    .id(LEAVE);
    let side = look.px(4.0);
    let line = row![
        container(next.map_or_else(|| space().into(), Element::from)).width(Length::Fill),
        leave
    ]
    .align_y(Vertical::Center);
    pin(container(line).width(deck.right - deck.left + side))
        .x(deck.left)
        .y(Deck::top_of(places.last, look.px(BODY)) - look.px(4.0))
        .into()
}

/// Where the light of each device is on the scene, with the point of its ship
/// the beads start from.
fn lights(deck: &Deck, journey: &Journey<'_>) -> Vec<(Point, Point)> {
    let scene = journey.scene();
    // The name goes beside the light of the device the ship flies to, or over
    // whose terrace it is; a cut transfer says it in its headline.
    let is_told = match journey.way {
        Way::Going => true,
        Way::Over => scene == Scene::Arrival,
        Way::Coming => false,
    };
    if !is_told {
        return Vec::new();
    }
    let Placed::Picture(picture) = deck.place(scene) else {
        return Vec::new();
    };
    let frame = tetrapod_scene::Places::get().frame(scene);
    let at = |share: [f32; 2]| {
        let [x, y] = picture.at(share);
        Point::new(x, y)
    };
    let mut lights = Vec::new();
    if let (Some(light), Some(nose)) = (frame.anchors.get("light"), frame.anchors.get("nose")) {
        lights.push((at(*light), at(*nose)));
    }
    if scene == Scene::Flight && journey.shown.len() > 1 && !deck.small {
        let (light, nose) = crate::ui::scene::SECOND_LIGHT;
        lights.push((at(light), at(nose)));
    }
    lights
}

/// Where the lights are now, with the points of their ships: on the graphics
/// card the light of the transfer the scene follows comes nearer with its
/// bytes (`reach`, in points, and how live the flight is).
fn lights_at(deck: &Deck, journey: &Journey<'_>, reach: Option<(f32, f32)>) -> Vec<(Point, Point)> {
    let flies = journey.scene() == Scene::Flight;
    lights(deck, journey)
        .into_iter()
        .enumerate()
        .map(|(index, (light, nose))| match reach {
            Some((reach, live)) if flies && index == 0 => {
                let (dx, dy) = (light.x - nose.x, light.y - nose.y);
                let still = dx.hypot(dy).max(1.0);
                let reach = still + (reach - still) * live;
                let moved = Point::new(nose.x + dx / still * reach, nose.y + dy / still * reach);
                (moved, nose)
            }
            _ => (light, nose),
        })
        .collect()
}

/// The names of the devices beside their lights, on the left of a light too
/// near the right edge of the window.
fn names<'a>(
    look: &Look,
    deck: &Deck,
    journey: &Journey<'a>,
    lights: Vec<(Point, Point)>,
) -> Vec<Element<'a, Message>> {
    let size = look.px(MID).round();
    lights
        .into_iter()
        .zip(&journey.shown)
        .map(|((light, _), transfer)| {
            let word = transfer.peer.name.clone();
            let wide = measure(&word, look.typo.medium, size, f32::MAX).width;
            let x = if light.x + 28.0 + wide > deck.window.width - 8.0 {
                light.x - 28.0 - wide
            } else {
                light.x + 28.0
            };
            let name = text(word)
                .size(size)
                .font(look.typo.medium)
                .color(look.heading)
                .wrapping(text::Wrapping::None);
            pin(name)
                .x(x.max(8.0))
                .y(Deck::top_of(light.y + 6.0, size))
                .into()
        })
        .collect()
}

/// The lights of the devices, with beads from each ship toward its light.
/// On the graphics card the scene draws the beads, the light of the terrace
/// and the second ship; the lights of a flight are drawn here, over the veil
/// of the headline, once the ship is in the air.
fn beacons(
    look: &Look,
    deck: &Deck,
    journey: &Journey<'_>,
    (card, in_the_air, radius): (bool, bool, Option<f32>),
    lights: Vec<(Point, Point)>,
) -> Beacons {
    Beacons {
        card,
        spots: journey.scene() == Scene::Flight && in_the_air,
        radius,
        look: *look,
        lights,
        second: (journey.way == Way::Going && journey.shown.len() > 1 && !deck.small)
            .then(|| crate::ui::scene::second_ship(look, deck))
            .flatten(),
    }
}

struct Beacons {
    /// The graphics card may draw the scene: there the beads and the second
    /// ship are its own.
    card: bool,
    /// On the card: the lights of a flight.
    spots: bool,
    /// The light that comes nearer grows: its radius on the card.
    radius: Option<f32>,
    look: Look,
    lights: Vec<(Point, Point)>,
    /// The second ship of a flight: where its picture goes, turned.
    second: Option<crate::ui::scene::Turned>,
}

impl<Message> canvas::Program<Message> for Beacons {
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
        let look = &self.look;
        let on_card = self.card && matches!(renderer, Renderer::Primary(_));
        if on_card && !self.spots {
            return vec![frame.into_geometry()];
        }
        if let Some(second) = self.second.as_ref().filter(|_| !on_card) {
            second.draw(&mut frame);
        }
        if look.strong {
            return vec![frame.into_geometry()];
        }
        let glow = mix(look.lamp, Color::WHITE, 0.35);
        for (index, (light, nose)) in self.lights.iter().enumerate() {
            // The warm light around it, then the light itself (`haloK` and
            // `star` of the design).
            let shrink = index as f32 * 2.0;
            for (half, total, fall, color) in [
                (46.0, 0.5, Fall::Halo, look.lamp),
                (9.5 - shrink, 0.85, Fall::Star, glow),
            ] {
                let calm = Calm {
                    middle: *light,
                    half: Size::new(half, half),
                    total,
                    fall,
                    color,
                };
                crate::ui::scene::calm(&mut frame, &calm);
            }
            // Beads from the nose up to the light, the nearest brightest.
            let beads = if on_card { 0 } else { 7 };
            for step in 1..beads {
                let part = step as f32 / beads as f32;
                let at = Point::new(
                    nose.x + (light.x - nose.x) * part,
                    nose.y + (light.y + 9.0 - nose.y) * part,
                );
                let dot = Path::circle(at, 2.6 - 1.0 * part);
                frame.fill(
                    &dot,
                    Color {
                        a: 1.0 - 0.45 * part,
                        ..glow
                    },
                );
            }
            let dot = match self.radius.filter(|_| on_card && index == 0) {
                Some(radius) => radius * 0.55,
                None => 3.6 - 0.6 * index as f32,
            };
            frame.fill(
                &Path::circle(*light, dot),
                Color::from_rgb8(0xff, 0xfa, 0xf0),
            );
        }
        vec![frame.into_geometry()]
    }
}
