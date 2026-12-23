//! What lies under the devices: the rings, the sweep of the search, and the
//! files on their way. It asks for a new frame only while something moves.

use super::look::{Look, mix};
use super::plan::{PROGRESS, PROGRESS_WIDTH, Plan, RINGS};
use super::shapes;
use colony_ui::effects_enabled;
use iced::time::Instant;
use iced::widget::canvas::path::Arc;
use iced::widget::canvas::{Action, Frame, Geometry, Path, Program};
use iced::{Color, Event, Point, Radians, Rectangle, Renderer, Theme, mouse, window};

/// The sweep, in degrees: where it is in the design, and how wide.
const SWEEP: (f32, f32) = (-132.0, 44.0);
/// Seconds for a whole turn.
const TURN: f32 = 5.0;
/// Seconds for the sweep to come or go.
const FADE: f32 = 0.5;
/// Seconds for a document to go from one end to the other.
const JOURNEY: f32 = 3.2;
/// Between two documents, in the design.
const SPACING: f32 = 44.0;

/// A transfer, drawn as a road from the centre to a device.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trip {
    pub device: Point,
    /// Where its parcel is while it waits.
    pub parked: Point,
    pub inwards: bool,
    pub state: Travel,
}

impl Trip {
    pub fn is_parked(&self) -> bool {
        matches!(self.state, Travel::Parked | Travel::Cut)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Travel {
    /// The road is there, nothing is on it.
    Waiting,
    Moving,
    /// It stopped before the end.
    Broken,
    /// A parcel waits on the middle ring.
    Parked,
    /// The same, after a part of it arrived.
    Cut,
}

pub struct Sky {
    pub look: Look,
    pub plan: Plan,
    pub searching: bool,
    pub trips: Vec<Trip>,
}

#[derive(Debug, Default)]
pub struct Motion {
    last: Option<Instant>,
    /// Seconds since something began to move.
    time: f32,
    /// How visible the sweep is.
    sweep: f32,
}

impl Sky {
    fn is_moving(&self, motion: &Motion) -> bool {
        self.searching
            || motion.sweep > 0.0
            || self.trips.iter().any(|trip| trip.state == Travel::Moving)
    }

    fn draw_sweep(&self, frame: &mut Frame, motion: &Motion) {
        if motion.sweep == 0.0 {
            return;
        }
        let start = (SWEEP.0 + 360.0 * motion.time / TURN).to_radians();
        let (centre, radius) = (self.plan.centre, self.plan.px(RINGS[2]));
        let slice = Path::new(|path| {
            path.move_to(centre);
            path.arc(Arc {
                center: centre,
                radius,
                start_angle: Radians(start),
                end_angle: Radians(start + SWEEP.1.to_radians()),
            });
            path.line_to(centre);
            path.close();
        });
        let mut color = self.look.accent;
        color.a = motion.sweep * if self.look.strong { 0.16 } else { 0.08 };
        frame.fill(&slice, color);
    }

    fn draw_trip(&self, frame: &mut Frame, trip: &Trip, motion: &Motion) {
        let scale = self.plan.scale;
        let way = trip.device - self.plan.centre;
        let length = way.x.hypot(way.y).max(1.0);
        let (x, y) = (way.x / length, way.y / length);
        let from = self.plan.inner();
        let ring = self.plan.target(PROGRESS + PROGRESS_WIDTH / 2.0) + 2.0 * scale;
        let to = (length - ring).max(from);
        let at = |distance: f32| {
            Point::new(
                self.plan.centre.x + x * distance,
                self.plan.centre.y + y * distance,
            )
        };
        let look = &self.look;
        match trip.state {
            Travel::Waiting => {
                let color = mix(look.ground, look.accent, 0.55);
                shapes::road(frame, at(from), at(to), color, scale);
            }
            Travel::Broken => {
                let stop = from + 0.55 * (to - from);
                shapes::road(frame, at(from), at(stop), look.error, scale);
                // Some themes have an accent close to the colour of errors.
                let end = at(stop + 14.0 * scale);
                shapes::cross(frame, end, look.error, 6.0 * scale, 3.0 * scale);
            }
            Travel::Parked | Travel::Cut => {
                let color = mix(look.ground, look.accent, 0.55);
                let side = 22.0 * scale;
                // In a small window, it is not on the straight way to the device.
                let (centre, parked) = (self.plan.centre, trip.parked);
                let end = (parked.distance(centre) - side).max(from);
                let start = towards(centre, parked, from);
                shapes::road(frame, start, towards(centre, parked, end), color, scale);
                // What arrived is on the other side of the gap.
                if trip.state == Travel::Cut {
                    let whole = parked.distance(trip.device);
                    let start = (2.0 * side).min(whole - ring);
                    let start = towards(parked, trip.device, start);
                    let end = towards(parked, trip.device, whole - ring);
                    shapes::road(frame, start, end, color, scale);
                }
            }
            Travel::Moving => {
                shapes::road(frame, at(from), at(to), look.accent, scale);
                let count = ((to - from) / (SPACING * scale)).round().max(1.0);
                for index in 0..count as u32 {
                    let moved = 0.28 + index as f32 / count + motion.time / JOURNEY;
                    let part = moved.fract();
                    // They come out of one end and go into the other.
                    let strength = (part / 0.12).min((0.92 - part) / 0.16).min(1.0);
                    if strength <= 0.0 {
                        continue;
                    }
                    let along = if trip.inwards { 1.0 - part } else { part };
                    let place = at(from + along * (to - from));
                    let size = scale * (0.6 + 0.4 * strength);
                    shapes::document(frame, look, place, y.atan2(x), size, strength);
                }
            }
        }
    }
}

/// The point at `distance` from `from` on the way to `to`.
fn towards(from: Point, to: Point, distance: f32) -> Point {
    let way = to - from;
    from + way * (distance / way.x.hypot(way.y).max(1.0))
}

impl<Message> Program<Message> for Sky {
    type State = Motion;

    fn update(
        &self,
        motion: &mut Motion,
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return None;
        };
        let target = if self.searching { 1.0 } else { 0.0 };
        if !effects_enabled() {
            *motion = Motion {
                sweep: target,
                ..Motion::default()
            };
            return None;
        }
        if !self.is_moving(motion) {
            *motion = Motion::default();
            return None;
        }
        // A frame that comes late does not make a jump.
        let elapsed = motion.last.map_or(0.0, |last| {
            now.saturating_duration_since(last).as_secs_f32().min(0.1)
        });
        motion.last = Some(*now);
        motion.time += elapsed;
        let step = elapsed / FADE;
        motion.sweep += (target - motion.sweep).clamp(-step, step);
        Some(Action::request_redraw())
    }

    fn draw(
        &self,
        motion: &Motion,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        // Seen by nobody. Without a graphics card, iced draws again only what
        // changed, and forgets the width of the lines: rings that move would
        // leave slivers behind. This makes it draw the whole window again.
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color::TRANSPARENT);
        let look = &self.look;
        let centre = self.plan.centre;
        let width = if look.strong { 2.0 } else { 1.5 } * self.plan.scale.clamp(0.8, 1.4);
        frame.fill(&Path::circle(centre, self.plan.inner()), look.disc);
        let rings = [
            self.plan.inner(),
            self.plan.px(RINGS[1]),
            self.plan.px(RINGS[2]),
        ];
        for ring in rings {
            let ring = Path::circle(centre, ring);
            frame.stroke(&ring, shapes::line(look.line, width));
        }
        self.draw_sweep(&mut frame, motion);
        for trip in &self.trips {
            self.draw_trip(&mut frame, trip, motion);
        }
        vec![frame.into_geometry()]
    }
}
