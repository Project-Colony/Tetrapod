//! "Ce qui attend": the parcels that wait for their device, each on a plate in
//! front of the crates, with the way to send it now, to cancel it and to see
//! more. Opened from "N en attente" in the footer.

use super::cards::waiting::{kept, sized};
use crate::app::{App, CARD, Message, Panel};
use crate::engine::state::{Transfer, Wait};
use crate::i18n::{t, t_with};
use crate::ui::Look;
use crate::ui::controls::{self, action, lamp_link, one_line, words};
use crate::ui::deck::{BODY, Deck, HEAD, MID};
use crate::ui::icons::{self, Icon};
use crate::ui::plate::{self, Lamp, MARGIN, Plate};
use crate::ui::press::Press;
use crate::wording;
use iced::alignment::Vertical;
use iced::widget::{Row, column, container, pin, row, scrollable, space, stack, text};
use iced::{Element, Length, Padding, Point, Size};

/// The parcels that wait, the first to leave first.
pub fn parcels(app: &App) -> Vec<&Transfer> {
    let transfers = app.state.transfers.iter();
    transfers.filter(|one| one.wait().is_some()).collect()
}

/// The veil under the plates of the view, from the design.
pub fn bottom(deck: &Deck) -> Vec<(f32, f32)> {
    let last = deck.footer;
    let px = |length: f32| deck.px(length);
    [(306.0, 0.0), (236.0, 0.34), (176.0, 0.72), (76.0, 0.90)]
        .into_iter()
        .map(|(up, part)| (last - px(up), part))
        .chain([(deck.window.height, 0.96)])
        .collect()
}

/// The top of the plates, their height, and the widths of the first one and
/// of the others.
fn sizes(deck: &Deck) -> (f32, f32, f32, f32) {
    let height = deck.px(160.0);
    let top = deck.footer - deck.px(192.0);
    let row = deck.right - deck.left;
    if deck.small {
        return (top, height, row, row);
    }
    // Larger texts make larger plates; the row scrolls when they do not fit.
    let first = (row * 592.0 / 1036.0).max(deck.px(592.0));
    let other = (row * 428.0 / 1036.0).max(deck.px(428.0));
    (top, height, first, other)
}

pub fn view<'a>(app: &'a App, look: &Look, deck: &Deck) -> Vec<Element<'a, Message>> {
    let scene = look.on_scene();
    let parcels = parcels(app);
    let (top, height, first, other) = sizes(deck);
    let gap = deck.px(16.0);
    let plates = parcels.iter().enumerate().map(|(index, parcel)| {
        let main = index == 0;
        let width = if main { first } else { other };
        one(app, look, parcel, main, Size::new(width, height))
    });
    let row = Row::with_children(plates).spacing(gap - 2.0 * MARGIN);
    let row = scrollable(row)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new().width(4.0).scroller_width(4.0),
        ))
        .width(deck.right - deck.left + 2.0 * MARGIN);
    let mut parts: Vec<Element<'a, Message>> =
        vec![pin(row).x(deck.left - MARGIN).y(top - MARGIN).into()];
    // Back to the plates, with either word of the design.
    let side = scene.px(4.0);
    let back = action(
        &scene,
        Icon::Back,
        t("back_terrace"),
        None,
        Some(Message::ClosePanel),
    );
    let other = action(
        &scene,
        Icon::Plus,
        t("send_else"),
        None,
        Some(Message::ClosePanel),
    );
    let line = row![back, space().width(Length::Fill), other].align_y(Vertical::Center);
    parts.push(
        pin(container(line).width(deck.right - deck.left + 2.0 * side))
            .x(deck.left - side)
            .y(Deck::top_of(deck.footer, scene.px(BODY)) - scene.px(4.0))
            .into(),
    );
    parts
}

/// "Vacances, 340 fichiers, 1,2 Go": its name, then how much.
fn described(parcel: &Transfer) -> String {
    let sized = sized(parcel);
    if parcel.files.total > 1 && !parcel.title.is_empty() && parcel.text.is_none() {
        format!("{}, {sized}", parcel.title)
    } else {
        sized
    }
}

/// One parcel on its plate: the device, why it waits, what it holds, and what
/// can be done.
fn one<'a>(
    app: &'a App,
    look: &Look,
    parcel: &'a Transfer,
    main: bool,
    size: Size,
) -> Element<'a, Message> {
    let on = plate::on(look);
    let device = app.device(&parcel.peer.fingerprint);
    let part = parcel.part_done();
    let is_cut = part > 0.0 && parcel.wait().is_some_and(|wait| !wait.is_refusal());
    let is_away = device.is_some_and(|device| !device.here);
    let metal = Plate {
        lamp: if is_cut { Lamp::Part(part) } else { Lamp::Off },
        away: is_away && !is_cut,
        radius: look.px(24.0),
        ..Plate::default()
    };
    let paint = *look;
    let back = Press::new(space(), move |frame, status| {
        plate::paint(frame, &paint, metal, status);
    })
    .width(size.width + 2.0 * MARGIN)
    .height(size.height + 2.0 * MARGIN);
    let name_size = if main { HEAD } else { MID };
    let name = text(parcel.peer.name.clone())
        .size(look.px(name_size).round())
        .font(if main {
            look.light(false)
        } else {
            look.typo.regular
        })
        .color(on.heading)
        .wrapping(text::Wrapping::None);
    let room = size.width - look.px(34.0 + 28.0 + 48.0);
    // Why it waits: "coupé à 62 %" in the colour of the lamps, then what is left.
    let why = super::plates::progress(parcel)
        .map(|caption| caption.text)
        .unwrap_or_default();
    let why = if main {
        let left = parcel.files.total.saturating_sub(parcel.files.done);
        let rest = (is_cut && parcel.files.total > 1).then(|| {
            let left = [
                ("left", wording::number(left)),
                ("total", wording::number(parcel.files.total)),
            ];
            let vars: Vec<(&str, &str)> = left.iter().map(|(k, v)| (*k, v.as_str())).collect();
            t_with("left_of", &vars)
        });
        let first = text(why)
            .size(look.px(BODY).round())
            .font(look.typo.medium)
            .color(if is_cut { on.lamp_text() } else { on.muted })
            .wrapping(text::Wrapping::None);
        let rest = rest.map(|rest| one_line(&on, &format!(", {rest}"), BODY, on.text, room * 0.6));
        column![row![first].push(rest)]
    } else {
        // Away: since when. Else why it waits.
        let seen = device
            .filter(|device| !device.here)
            .map_or(why, |device| super::plates::seen(app, device));
        column![
            one_line(&on, &seen, BODY, on.muted, room),
            one_line(&on, &described(parcel), BODY, on.text, room),
        ]
        .spacing(look.px(2.0))
    };
    // It leaves now, unless its turn comes by itself.
    let can_hurry = !matches!(parcel.wait(), Some(Wait::Turn | Wait::Secrets));
    let hurry = (main && can_hurry).then(|| {
        controls::button(
            look,
            t("try_now"),
            true,
            Some(Message::Hurry(parcel.id)),
            look.px(208.0),
        )
        .id(CARD)
    });
    let cancel = controls::button(
        look,
        t("cancel"),
        false,
        Some(Message::CancelTransfer(parcel.id)),
        look.px(120.0),
    );
    let cancel = if main && !can_hurry {
        cancel.id(CARD)
    } else {
        cancel
    };
    let details = Message::Open(Panel::Device(parcel.peer.fingerprint.clone()));
    let kept = parcel
        .kept_until
        .zip(app.now)
        .filter(|_| kept(app, parcel).is_some())
        .and_then(|(until, now)| until.duration_since(now).ok());
    let end: Element<'a, Message> = match (main, kept) {
        (false, Some(left)) => words(&on, wording::kept_short(left), BODY, on.muted).into(),
        _ => lamp_link(&on, t("details"), details).into(),
    };
    let buttons = row![]
        .push(hurry)
        .push(cancel)
        .push(container(end).align_right(Length::Fill))
        .spacing(look.px(16.0) - 2.0 * MARGIN)
        .align_y(Vertical::Center);
    let content = column![name, why, space().height(Length::Fill), buttons]
        .spacing(look.px(if main { 4.0 } else { 6.0 }))
        .padding(
            Padding::ZERO
                .left(MARGIN + look.px(34.0) - MARGIN)
                .right(MARGIN + look.px(28.0))
                .top(MARGIN + look.px(if main { 14.0 } else { 16.0 }))
                .bottom(MARGIN + look.px(12.0)),
        )
        .width(size.width + 2.0 * MARGIN)
        .height(size.height + 2.0 * MARGIN);
    // The drawing of its device, on the right.
    let kind = device.map_or(crate::engine::state::Kind::Computer, |device| device.kind);
    let icon = Icon::of(kind);
    let side = look.px(if main { 48.0 } else { 28.0 });
    let drawing = icons::element(icon, side, on.muted, look.px(1.6));
    let x = size.width + MARGIN - look.px(28.0) - icon.right_side() * side / 24.0 - side / 2.0;
    let y = MARGIN + look.px(if main { 44.0 } else { 32.0 }) - side / 2.0;
    let drawing = pin(drawing).x(x).y(y);
    let _ = Point::ORIGIN;
    stack![back, drawing, content].into()
}
