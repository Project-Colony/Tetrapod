//! The drawings of the radar: the devices, the arms of the centre and what
//! travels between them. Lengths are those of the design, times `scale`.

use super::look::{Look, mix};
use super::plan::{ARM, CENTRE, PROGRESS, PROGRESS_WIDTH};
use super::press::Status;
use crate::engine::state::Kind;
use iced::widget::canvas::path::Arc;
use iced::widget::canvas::{Frame, LineCap, LineDash, LineJoin, Path, Stroke};
use iced::{Color, Point, Radians, Size, Vector, border};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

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
    /// While files are held over the window.
    pub held: Option<Held>,
}

/// What files that are held over the window make of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// They would go to it.
    Here,
    Elsewhere,
}

/// How much a device grows under files that are held over it.
const GROWS: f32 = 0.16;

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

    /// The same for the largest it can be now.
    pub fn most(&self) -> f32 {
        match self.held {
            Some(Held::Here) => self.reach() * (1.0 + GROWS),
            _ => self.reach(),
        }
    }

    /// In the middle of `frame`.
    pub fn draw(&self, frame: &mut Frame, look: &Look, scale: f32, status: Status) {
        let middle = frame.center();
        let scale = match self.held {
            Some(Held::Here) => scale * (1.0 + GROWS * status.hover),
            _ => scale,
        };
        let is_faint = match self.held {
            Some(held) => held == Held::Elsewhere,
            None => self.away,
        };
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

/// The parcels that wait for a device, `count` of them, in the middle of
/// `frame`. `turn` is the direction of the device.
pub fn parked(frame: &mut Frame, look: &Look, scale: f32, turn: f32, count: usize, status: Status) {
    let middle = frame.center();
    let bigger = if status.pressed {
        1.0
    } else {
        1.0 + 0.12 * status.hover
    };
    // The ring under them does not go through.
    frame.fill(&Path::circle(middle, 21.0 * scale), look.ground);
    let behind = count.min(3) - 1;
    for place in (0..=behind).rev() {
        let away = place as f32 * 4.5 * scale;
        let at = Point::new(middle.x + away, middle.y - away);
        let strength = 0.85 - 0.25 * place as f32;
        let strength = strength + (1.0 - strength) * status.hover;
        document(frame, look, at, turn, bigger * scale, strength);
    }
    if status.focused {
        let ring = Path::circle(middle, 23.0 * scale);
        frame.stroke(&ring, line(look.ring(), 2.0));
    }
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

/// Several devices that have no place of their own.
pub fn crowd(frame: &mut Frame, look: &Look, scale: f32, status: Status) {
    let portrait = Portrait {
        kind: Kind::Computer,
        edge: Edge::Dashed,
        away: false,
        ring: None,
        picked: false,
        held: None,
    };
    let radius = portrait.radius() * scale;
    let middle = frame.center();
    let strength = 0.14 * status.hover + if status.pressed { 0.14 } else { 0.0 };
    frame.fill(
        &Path::circle(middle, radius),
        mix(look.body, look.accent, strength),
    );
    let dashes = [5.0 * scale, 6.0 * scale];
    let outline = Stroke {
        line_dash: LineDash {
            segments: &dashes,
            offset: 0,
        },
        ..line(look.muted, (2.0 * scale).max(1.5))
    };
    frame.stroke(&Path::circle(middle, radius), outline);
    if status.focused {
        frame.stroke(&Path::circle(middle, radius + 5.0), line(look.ring(), 2.0));
    }
}

/// The circle that adds a device.
pub fn plus(frame: &mut Frame, look: &Look, radius: f32, status: Status) {
    let middle = frame.center();
    let strength = if status.pressed {
        0.28
    } else {
        0.14 * status.hover
    };
    frame.fill(
        &Path::circle(middle, radius),
        mix(look.ground, look.accent, strength),
    );
    let color = mix(look.muted, look.heading, status.hover);
    let dashes = [0.27 * radius, 0.33 * radius];
    let outline = Stroke {
        line_dash: LineDash {
            segments: &dashes,
            offset: 0,
        },
        ..line(color, if look.strong { 2.0 } else { 1.5 })
    };
    frame.stroke(&Path::circle(middle, radius), outline);
    let arm = 0.4 * radius;
    for (x, y) in [(arm, 0.0), (0.0, arm)] {
        let from = Point::new(middle.x - x, middle.y - y);
        let to = Point::new(middle.x + x, middle.y + y);
        frame.stroke(&Path::line(from, to), round(color, 2.0));
    }
    if status.focused {
        frame.stroke(&Path::circle(middle, radius + 4.0), line(look.ring(), 2.0));
    }
}

/// This computer: the body of the animal. `awake` when files are over the
/// window.
pub fn centre(frame: &mut Frame, look: &Look, scale: f32, status: Status, awake: bool) {
    let middle = frame.center();
    let radius = CENTRE * scale;
    let strength = if status.pressed || awake {
        0.2
    } else {
        0.1 * status.hover
    };
    let fill = mix(look.surface, look.accent, strength);
    frame.fill(&Path::circle(middle, radius), fill);
    frame.stroke(
        &Path::circle(middle, radius),
        line(look.accent, 3.0 * scale),
    );
    if status.focused {
        let inner = Path::circle(middle, radius - 5.0 * scale.max(1.0));
        frame.stroke(&inner, line(look.ring(), 2.0));
    }
}

/// One of its legs. `outwards` is its direction from the centre, which is at
/// `centre` in the frame.
pub fn arm(
    frame: &mut Frame,
    look: &Look,
    scale: f32,
    centre: Point,
    outwards: Vector,
    status: Status,
) {
    let longer = if status.pressed {
        0.0
    } else {
        3.0 * status.hover
    };
    let color = if status.focused {
        look.ring()
    } else {
        mix(look.accent, look.heading, 0.5 * status.hover)
    };
    let stroke = line(color, 3.0 * scale);
    let at = |along: f32, across: f32| {
        Point::new(
            centre.x + scale * (outwards.x * along - outwards.y * across),
            centre.y + scale * (outwards.y * along + outwards.x * across),
        )
    };
    let end = ARM + longer;
    frame.stroke(&Path::line(at(CENTRE + 1.0, 0.0), at(end, 0.0)), stroke);
    frame.stroke(&Path::line(at(end, -12.0), at(end, 12.0)), stroke);
    if status.focused {
        let ring = Path::circle(at(ARM - 6.0, 0.0), (17.0 * scale).max(10.0));
        frame.stroke(&ring, line(look.ring(), 2.0));
    }
}

/// The size of a document.
pub const SHEET: Size = Size::new(22.0, 28.0);

/// A document. `strength` is 0 when it cannot be seen.
pub fn document(frame: &mut Frame, look: &Look, at: Point, turn: f32, scale: f32, strength: f32) {
    let sheet = mix(look.ground, look.accent, strength);
    let ink = mix(look.ground, look.surface, strength);
    // A page is never upside down.
    let turn = if turn.abs() > FRAC_PI_2 {
        turn - PI * turn.signum()
    } else {
        turn
    };
    frame.with_save(|frame| {
        frame.translate(Vector::new(at.x, at.y));
        frame.rotate(turn);
        let size = SHEET * scale;
        let corner = Point::new(-size.width / 2.0, -size.height / 2.0);
        let page = Path::rounded_rectangle(corner, size, border::radius(3.0 * scale));
        frame.fill(&page, sheet);
        for (y, to) in [(-5.0, 6.0), (1.0, 6.0), (7.0, 2.0)] {
            let from = Point::new(-6.0 * scale, y * scale);
            let to = Point::new(to * scale, y * scale);
            frame.stroke(&Path::line(from, to), line(ink, 2.0 * scale));
        }
    });
}

/// A folder, of the size of a document.
pub fn folder(frame: &mut Frame, look: &Look, at: Point, scale: f32, strength: f32) {
    let sheet = mix(look.ground, look.accent, strength);
    let ink = mix(look.ground, look.surface, strength);
    let point = |x: f32, y: f32| Point::new(at.x + x * scale, at.y + y * scale);
    let shape = Path::new(|path| {
        path.move_to(point(-14.0, -9.0));
        path.line_to(point(-4.5, -9.0));
        path.line_to(point(-1.5, -5.5));
        path.line_to(point(14.0, -5.5));
        path.line_to(point(14.0, 11.0));
        path.line_to(point(-14.0, 11.0));
        path.close();
    });
    frame.fill(&shape, sheet);
    // Its corners are round like those of a document.
    frame.stroke(&shape, line(sheet, 2.5 * scale));
    let edge = Path::line(point(-14.0, -1.5), point(14.0, -1.5));
    frame.stroke(&edge, line(ink, 1.6 * scale));
}

/// An item of the open parcel, in the middle of its room. `there` is how far it
/// has come, from 0 to 1.
pub fn petal(
    frame: &mut Frame,
    look: &Look,
    at: Point,
    scale: f32,
    is_folder: bool,
    there: f32,
    status: Status,
) {
    let look = look.on_disc();
    let near = if status.focused { 1.0 } else { status.hover };
    let bigger = scale * there * (1.0 + 0.1 * near);
    let strength = there * (0.78 + 0.22 * near);
    if is_folder {
        folder(frame, &look, at, 0.86 * bigger, strength);
    } else {
        document(frame, &look, at, 0.0, bigger, strength);
    }
    // What a click does, on each of them. Small ones show it under the pointer.
    let seen = if scale < 0.6 { near } else { there };
    if seen > 0.5 {
        let corner = Point::new(at.x + 11.5 * scale, at.y - 13.0 * scale);
        let radius = (7.0 * scale).max(4.5);
        let ink = mix(look.muted, look.error, near);
        frame.fill(&Path::circle(corner, radius + 1.5), look.ground);
        cross(frame, corner, ink, 0.45 * radius, (2.0 * scale).max(1.4));
    }
    if status.focused {
        let ring = Path::circle(at, 19.0 * scale);
        frame.stroke(&ring, line(look.ring(), 2.0));
    }
}

/// The road to a device.
pub fn road(frame: &mut Frame, from: Point, to: Point, color: Color, scale: f32) {
    let dots = [2.0 * scale, 9.0 * scale];
    let stroke = Stroke {
        line_dash: LineDash {
            segments: &dots,
            offset: 0,
        },
        ..round(color, 3.0 * scale)
    };
    frame.stroke(&Path::line(from, to), stroke);
}

/// A cross, to remove, to close, or where a road is cut.
pub fn cross(frame: &mut Frame, middle: Point, color: Color, radius: f32, width: f32) {
    for side in [1.0, -1.0] {
        let from = Point::new(middle.x - radius, middle.y - side * radius);
        let to = Point::new(middle.x + radius, middle.y + side * radius);
        frame.stroke(&Path::line(from, to), round(color, width));
    }
}
