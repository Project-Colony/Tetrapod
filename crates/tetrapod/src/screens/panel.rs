//! The side panel of the "Demande" picture, around the first card: on the
//! right of a wide window over the scene, under a veil that darkens toward the
//! right edge; the whole window in a small one. While it is there the head, the
//! plates and the footer are not.

use super::cards::{Desk, Sheet};
use crate::app::{App, Card, Message};
use crate::ui::Look;
use crate::ui::arrive::Arrive;
use crate::ui::controls::scroll;
use crate::ui::deck::Deck;
use crate::ui::look::mix;
use iced::widget::{Column, column, container, opaque, pin, space};
use iced::{Color, Element, Length, Padding, border};

/// The card that the panel shows: the first one, unless the journey or the
/// waiting view tells it.
pub fn card(app: &App) -> Option<Card<'_>> {
    let first = *app.cards().first()?;
    match first {
        Card::Result(_) | Card::Panel(crate::app::Panel::Waiting) => None,
        card => Some(card),
    }
}

/// The veil of the panel, from the left edge of the window to the right, in
/// points: where it starts to darken, and how much at each place. The design
/// starts at 470 and reaches .62 where its panel starts, at 684 in a window of
/// 1100, in a plum (`Look::side_veil`); kaya keeps it. In other themes its quiet
/// lines and links did not stay readable there over the brightest skies: the
/// veil reaches .78 at the panel and .88 at the edge.
pub fn side(deck: &Deck, look: &Look) -> Vec<(f32, f32)> {
    if deck.small {
        return vec![(0.0, 0.88), (deck.window.width, 0.88)];
    }
    let start = deck.panel.x;
    let end = deck.window.width;
    let before = start - deck.px(214.0).min(start);
    let design = look.side_veil() != look.veil;
    type Stops = &'static [(f32, f32)];
    let (lead, rest): (Stops, Stops) = if design {
        (
            &[
                (0.0, 0.0),
                (0.187, 0.02),
                (0.374, 0.08),
                (0.537, 0.18),
                (0.701, 0.30),
                (0.85, 0.46),
                (1.0, 0.62),
            ],
            &[(0.11, 0.72), (0.24, 0.78), (0.67, 0.81), (1.0, 0.82)],
        )
    } else {
        (
            &[
                (0.0, 0.0),
                (0.187, 0.03),
                (0.374, 0.10),
                (0.537, 0.22),
                (0.701, 0.38),
                (0.85, 0.58),
                (1.0, 0.78),
            ],
            &[(0.11, 0.83), (0.24, 0.86), (0.67, 0.88), (1.0, 0.88)],
        )
    };
    let mut stops: Vec<(f32, f32)> = lead
        .iter()
        .map(|(at, part)| (before + at * (start - before), *part))
        .collect();
    let width = end - start;
    for (at, part) in rest {
        stops.push((start + at * width, *part));
    }
    stops
}

/// The panel of the first card, or nothing. Its veil is one of the scene's.
pub fn view<'a>(app: &'a App, look: &Look, deck: &Deck) -> Vec<Element<'a, Message>> {
    let Some(first) = card(app) else {
        return Vec::new();
    };
    let inside = look.panel();
    let area = deck.panel;
    // The buttons that stay in sight, and the line under them.
    let foot_room = deck.panel_last - deck.panel_foot;
    let list = (area.height - foot_room - look.px(190.0)).max(look.px(80.0));
    let desk = Desk::new(app, inside, area.width, list);
    let Some(sheet) = desk.sheet(first) else {
        return Vec::new();
    };
    let Sheet {
        content,
        foot,
        last,
        warns,
    } = sheet;
    let mut layers = Vec::new();
    let below = foot.as_ref().map_or(0.0, |(_, height)| *height) + look.px(12.0);
    let below = below + last.as_ref().map_or(0.0, |_| look.px(36.0));
    let room = (area.height - below).max(look.px(60.0));
    // The whole content scrolls in a window too low for it, with room on the
    // right for the bar.
    let side = look.px(12.0);
    let content = scroll(
        &inside,
        container(content.width(area.width)).padding(Padding::ZERO.right(side)),
    )
    .width(area.width + side)
    .height(Length::Shrink);
    let content = container(content).max_height(room);
    let mut body = column![content];
    // After the content, for the keyboard.
    let mut below_body: Vec<Element<'a, Message>> = Vec::new();
    if let Some((foot, height)) = foot {
        // On the bottom of the panel, or above the line under it.
        let end = if last.is_some() {
            deck.panel_last - look.px(32.0)
        } else {
            deck.panel_last + look.px(4.0)
        };
        let top = end - height;
        let foot = container(foot).width(area.width);
        below_body.push(pin(foot).x(area.x).y(top).into());
    }
    if let Some(last) = last {
        let top = Deck::top_of(deck.panel_last, inside.px(12.0).round());
        below_body.push(
            pin(container(last).width(area.width))
                .x(area.x)
                .y(top)
                .into(),
        );
    }
    // A mark for the card behind, and the edge of warnings.
    let behind = (app.cards().len() > 1 && !matches!(app.cards()[1], Card::Result(_)))
        .then(|| mark(&inside, area.width, mix(inside.heading, inside.ground, 0.6)));
    let warned = warns.then(|| mark(&inside, area.width, inside.error));
    // The title stays on its line: the marks go above it.
    let marks = usize::from(behind.is_some()) + usize::from(warned.is_some());
    let above = marks as f32 * (3.0 + look.px(8.0));
    body = Column::new()
        .push(behind)
        .push(warned)
        .push(body)
        .spacing(look.px(8.0));
    let key = first.key();
    let body = container(opaque(body)).width(area.width + side);
    layers.push(
        pin(Arrive::new(key, body))
            .x(area.x)
            .y(area.y - above)
            .into(),
    );
    layers.extend(below_body);
    layers
}

/// A short bar above the title: the edge of the next card, or the colour of a
/// warning.
fn mark<'a>(look: &Look, width: f32, color: Color) -> Element<'a, Message> {
    let length = (width * 0.18).min(look.px(48.0));
    container(space().width(length).height(3.0))
        .style(move |_theme| container::Style {
            background: Some(color.into()),
            border: border::rounded(1.5),
            ..container::Style::default()
        })
        .into()
}
