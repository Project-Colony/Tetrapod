//! The portrait of a device on its card, and the small signs of the cards.
//! Lengths are those of the design, times `scale`.

use super::look::{Look, mix};
use super::press::Status;
use crate::engine::state::Kind;
use iced::widget::canvas::path::Arc;
use iced::widget::canvas::{Frame, LineCap, LineDash, LineJoin, Path, Stroke};
use iced::{Color, Point, Radians, Size, border};
use std::f32::consts::{FRAC_PI_2, TAU};

/// The ring of a transfer around the portrait of a device.
const PROGRESS: f32 = 54.0;
const PROGRESS_WIDTH: f32 = 7.0;

pub fn line<'a>(color: Color, width: f32) -> Stroke<'a> {
    Stroke {
        line_join: LineJoin::Round,
        ..Stroke::default().with_color(color).with_width(width)
    }
}

fn round<'a>(color: Color, width: f32) -> Stroke<'a> {
    Stroke {
        line_cap: LineCap::Round,
        ..line(color, width)
    }
}

/// How a device looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Portrait {
    pub kind: Kind,
    pub edge: Edge,
    /// Not there now.
    pub away: bool,
    pub ring: Option<Ring>,
    /// Picked with others, to send to all of them.
    pub picked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// Known.
    Full,
    /// Unknown.
    Dashed,
    /// Pretends to be another.
    Alarm,
}

/// The ring of a transfer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    /// Between 0 and 1.
    pub part: f32,
    pub state: RingState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RingState {
    Moving,
    /// The rest leaves later, by itself.
    Paused,
    Broken,
}

impl Portrait {
    /// The radius of the device, in the design.
    pub fn radius(&self) -> f32 {
        match (self.ring, self.edge) {
            (Some(_), _) => 42.0,
            (None, Edge::Full) => 38.0,
            (None, _) => 34.0,
        }
    }

    /// How far it goes from its centre, ring included.
    pub fn reach(&self) -> f32 {
        match self.ring {
            Some(_) => PROGRESS + PROGRESS_WIDTH / 2.0,
            None => self.radius(),
        }
    }

    /// In the middle of `frame`.
    pub fn draw(&self, frame: &mut Frame, look: &Look, scale: f32, status: Status) {
        let middle = frame.center();
        let is_faint = self.away;
        let radius = self.radius() * scale;
        let known = self.edge == Edge::Full;
        let color = match self.edge {
            Edge::Full => look.accent,
            Edge::Dashed => look.muted,
            Edge::Alarm => look.error,
        };
        let faded = |color: Color| {
            if is_faint {
                mix(color, look.ground, 0.5)
            } else {
                color
            }
        };
        let color = faded(color);

        if let Some(ring) = self.ring {
            let radius = PROGRESS * scale;
            let width = PROGRESS_WIDTH * scale;
            let (color, track) = match ring.state {
                RingState::Moving => (look.accent, look.line),
                RingState::Paused => (mix(look.ground, look.accent, 0.55), look.line),
                RingState::Broken => (look.error, mix(look.ground, look.error, 0.4)),
            };
            frame.stroke(&Path::circle(middle, radius), line(track, width));
            progress(frame, middle, radius, ring.part, round(color, width));
        }

        let strength = if status.pressed {
            0.28
        } else {
            0.14 * status.hover
        };
        let fill = mix(look.body, look.accent, strength);
        let fill = if is_faint {
            mix(look.ground, fill, 0.5 + 0.5 * status.hover)
        } else {
            fill
        };
        frame.fill(&Path::circle(middle, radius), fill);
        let dashes = [5.0 * scale, 6.0 * scale];
        let width = (2.0 * scale).max(1.5) * if look.strong { 1.4 } else { 1.0 };
        let outline = Stroke {
            line_dash: LineDash {
                segments: if known { &[] } else { &dashes },
                offset: 0,
            },
            ..line(color, width)
        };
        frame.stroke(&Path::circle(middle, radius), outline);
        let ink = match self.edge {
            Edge::Full => look.heading,
            Edge::Dashed => look.muted,
            Edge::Alarm => look.error,
        };
        device(frame, self.kind, middle, scale, faded(ink));

        if self.picked {
            // On the edge, where a ring of progress can be too.
            let along = std::f32::consts::FRAC_1_SQRT_2 * radius;
            let at = Point::new(middle.x + along, middle.y - along);
            tick(frame, look, at, 11.0 * scale);
        }
        if status.focused {
            let radius = self.reach() * scale + 5.0;
            frame.stroke(&Path::circle(middle, radius), line(look.ring(), 2.0));
        }
    }
}

/// The sign of what is picked.
fn tick(frame: &mut Frame, look: &Look, middle: Point, radius: f32) {
    // Apart from the outline behind it.
    frame.fill(&Path::circle(middle, 1.3 * radius), look.ground);
    frame.fill(&Path::circle(middle, radius), look.accent);
    let point = |x: f32, y: f32| Point::new(middle.x + x * radius, middle.y + y * radius);
    let sign = Path::new(|path| {
        path.move_to(point(-0.45, 0.03));
        path.line_to(point(-0.1, 0.38));
        path.line_to(point(0.48, -0.34));
    });
    let ink = colony_ui::contrast_on(look.accent);
    frame.stroke(&sign, round(ink, 0.2 * radius));
}

/// The part of a ring, from the top, clockwise.
fn progress(frame: &mut Frame, centre: Point, radius: f32, part: f32, stroke: Stroke<'_>) {
    if part >= 0.999 {
        frame.stroke(&Path::circle(centre, radius), stroke);
    } else if part > 0.0 {
        let arc = Path::new(|path| {
            path.arc(Arc {
                center: centre,
                radius,
                start_angle: Radians(-FRAC_PI_2),
                end_angle: Radians(-FRAC_PI_2 + TAU * part),
            });
        });
        frame.stroke(&arc, stroke);
    }
}

/// The sign of a kind of device.
pub fn device(frame: &mut Frame, kind: Kind, middle: Point, scale: f32, color: Color) {
    let stroke = line(color, 2.6 * scale);
    let point = |x: f32, y: f32| Point::new(middle.x + x * scale, middle.y + y * scale);
    let sheet = |x: f32, y: f32, width: f32, height: f32, radius: f32| {
        let size = Size::new(width * scale, height * scale);
        Path::rounded_rectangle(point(x, y), size, border::radius(radius * scale))
    };
    match kind {
        Kind::Phone => {
            frame.stroke(&sheet(-12.0, -20.0, 24.0, 40.0, 4.0), stroke);
            frame.stroke(&Path::line(point(-4.0, 14.0), point(4.0, 14.0)), stroke);
        }
        Kind::Tablet => frame.stroke(&sheet(-13.0, -17.0, 26.0, 34.0, 3.0), stroke),
        Kind::Computer => {
            frame.stroke(&sheet(-18.0, -14.0, 36.0, 24.0, 2.0), stroke);
            frame.stroke(&Path::line(point(-24.0, 16.0), point(24.0, 16.0)), stroke);
        }
        Kind::Server => {
            for top in [-15.0, 2.0] {
                frame.stroke(&sheet(-17.0, top, 34.0, 13.0, 2.0), stroke);
                let light = Path::line(point(-10.0, top + 6.5), point(-7.0, top + 6.5));
                frame.stroke(&light, stroke);
            }
        }
    }
}

/// A cross, to remove, to close, or where a road is cut.
pub fn cross(frame: &mut Frame, middle: Point, color: Color, radius: f32, width: f32) {
    for side in [1.0, -1.0] {
        let from = Point::new(middle.x - radius, middle.y - side * radius);
        let to = Point::new(middle.x + radius, middle.y + side * radius);
        frame.stroke(&Path::line(from, to), round(color, width));
    }
}
