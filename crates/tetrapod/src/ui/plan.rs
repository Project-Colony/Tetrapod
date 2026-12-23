//! Where everything goes in a window. Distances are written for a window of
//! 1160 by 560, the one of the design, and scaled from there.

use super::look::{DRAWN_FOR, Look};
use colony_ui::is_dyslexia_font;
use iced::{Point, Rectangle, Size};

/// The rings around the centre.
pub const RINGS: [f32; 3] = [92.0, 172.0, 252.0];
/// This computer.
pub const CENTRE: f32 = 64.0;
/// The end of the four arms.
pub const ARM: f32 = 86.0;
/// The ring of a transfer around a device.
pub const PROGRESS: f32 = 54.0;
pub const PROGRESS_WIDTH: f32 = 7.0;
/// The circle that adds a device.
pub const PLUS: f32 = 15.0;
/// Between a device and its name.
pub const NAME_GAP: f32 = 9.0;
/// The room for the name of a device, in the size of the text.
const NAME_WIDTH: f32 = 150.0;
/// Its two lines.
const NAME_HEIGHT: f32 = 40.0;
/// Between a device and the edge of the window.
const EDGE: f32 = 4.0;

/// A window narrower than this has its texts above the radar, not beside it.
const BESIDE: f32 = 860.0;

/// The places of the devices, from the centre. The first three are the ones of
/// the design.
const SEATS: [(f32, f32); 8] = [
    (266.0, -132.0),
    (-224.0, -108.0),
    (-184.0, 154.0),
    (184.0, 154.0),
    (-420.0, 20.0),
    (420.0, -24.0),
    (0.0, -206.0),
    (420.0, -188.0),
];

/// Where the circle that adds a device can be on the outer ring, in degrees
/// clockwise from the right. The first one is between two devices of the design.
const PLUS_ANGLES: [f32; 12] = [
    -56.0, -124.0, 90.0, 0.0, 180.0, 56.0, 124.0, -90.0, 30.0, 150.0, -30.0, -150.0,
];

#[derive(Debug, Clone, Copy)]
pub struct Plan {
    pub window: Size,
    /// The size of the radar, 1 in the design.
    pub scale: f32,
    pub centre: Point,
    /// Left of the texts.
    pub margin: f32,
    /// The room of the texts at the top left.
    pub words: Size,
    /// The texts are above the radar, and a card takes the whole width.
    pub narrow: bool,
    /// How far the radar has moved to the left to make room for a card.
    shift: f32,
    text: f32,
    /// The part of `text` that comes from the size of the window.
    zoom: f32,
    /// How much wider than usual the letters are.
    letters: f32,
}

impl Plan {
    pub fn new(window: Size, look: &Look) -> Self {
        let text = look.typo.scale;
        let letters = if is_dyslexia_font() { 1.2 } else { 1.0 };
        let narrow = window.width < BESIDE;
        let reach = RINGS[2];
        if narrow {
            let margin = 20.0;
            let words = Size::new(window.width - 2.0 * margin, 104.0 * text);
            let room = window.height - words.height;
            let scale = (window.width / 620.0)
                .min((room - 16.0) / (2.0 * reach))
                .max(0.3);
            let left = (room - 2.0 * reach * scale).max(0.0);
            Self {
                window,
                scale,
                centre: Point::new(
                    window.width / 2.0,
                    words.height + reach * scale + (0.4 * left).min(60.0),
                ),
                margin,
                words,
                narrow,
                shift: 0.0,
                text,
                zoom: look.zoom,
                letters,
            }
        } else {
            let scale = (window.height / DRAWN_FOR.height).min(window.width / BESIDE);
            let centre = Point::new(window.width / 2.0, window.height * 286.0 / DRAWN_FOR.height);
            let margin = 34.0 * (window.width / DRAWN_FOR.width).clamp(0.7, 1.5);
            // The ring is that far on the left at the height of these lines.
            let room = centre.x - 0.7 * reach * scale - margin;
            Self {
                window,
                scale,
                centre,
                margin,
                words: Size::new(room.min(300.0 * text * letters), 100.0 * text),
                narrow,
                shift: 0.0,
                text,
                zoom: look.zoom,
                letters,
            }
        }
    }

    /// With the radar moved to the left until a wide card covers none of the
    /// devices of the design, `part` of the way, from 0 to 1. Together, so that
    /// each stays where the hand expects it from the others.
    pub fn making_room(mut self, part: f32) -> Self {
        if self.narrow {
            return self;
        }
        let half = self.name_width() / 2.0;
        let (right, _) = self.card_margins();
        let card = self.window.width - right - self.card_width(true);
        let [first, second, ..] = SEATS.map(|(x, y)| self.at(x, y));
        let most = (second.x - half - EDGE).max(0.0);
        self.shift = part * (first.x + half + 10.0 - card).clamp(0.0, most);
        self.centre.x -= self.shift;
        self
    }

    /// A length of the radar.
    pub fn px(&self, length: f32) -> f32 {
        length * self.scale
    }

    pub fn at(&self, x: f32, y: f32) -> Point {
        Point::new(self.centre.x + self.px(x), self.centre.y + self.px(y))
    }

    /// Where the parcels for the device at `device` wait: on the middle ring, at
    /// its angle, or at the nearest one that is free when the device is too
    /// close to the ring for that. `taken` are the devices that are there.
    pub fn parking(&self, device: Point, taken: &[Point]) -> Point {
        let way = device - self.centre;
        let length = way.x.hypot(way.y).max(1.0);
        let round = self.target(PROGRESS + PROGRESS_WIDTH / 2.0);
        let edge = length - round;
        let ring = self.px(RINGS[1]);
        let straight = self.centre + way * (ring / length);
        // Room for the gap of a cut road, and for a piece of the road.
        let gap = self.px(62.0);
        if ring + gap <= edge {
            return straight;
        }
        let side = self.px(24.0);
        let window = Rectangle::with_size(self.window);
        let words = Rectangle::with_size(Size::new(self.window.width, self.words.height));
        let angle = way.y.atan2(way.x);
        let turns = (1..=16u8).flat_map(|step| [1.0, -1.0].map(|way| way * f32::from(step) * 5.0));
        let on_ring = turns.map(|turn| {
            let (sin, cos) = (angle + turn.to_radians()).sin_cos();
            Point::new(self.centre.x + cos * ring, self.centre.y + sin * ring)
        });
        let is_free = |at: &Point| {
            let corner = Point::new(at.x - side, at.y - side);
            let sheet = Rectangle::new(corner, Size::new(2.0 * side, 2.0 * side));
            let mut devices = taken.iter();
            at.distance(device) >= round + gap
                && sheet.is_within(&window)
                && (!self.narrow || !sheet.intersects(&words))
                && !devices.any(|other| self.taken(*other).intersects(&sheet))
        };
        let mut on_ring = on_ring.filter(is_free);
        on_ring.next().unwrap_or_else(|| {
            if ring + side <= edge {
                return straight;
            }
            let half = f32::midpoint(self.px(RINGS[0]), edge);
            self.centre + way * (half / length)
        })
    }

    /// The size of what the user has to hit, which does not shrink as much as
    /// the radar.
    pub fn target(&self, length: f32) -> f32 {
        self.px(length).max(0.72 * length)
    }

    /// The margins of the cards, right and bottom.
    pub fn card_margins(&self) -> (f32, f32) {
        if self.narrow {
            (14.0, 14.0)
        } else {
            let zoom = (self.window.height / DRAWN_FOR.height).clamp(0.5, 1.5);
            (26.0 * zoom, 48.0 * zoom)
        }
    }

    /// Where the name of the program ends, in a window whose cards take the whole
    /// width. A window too low for both keeps the card.
    pub fn name_height(&self, look: &Look) -> f32 {
        if self.window.height < 420.0 {
            return 14.0;
        }
        18.0 + look.px(34.0)
    }

    /// The width of a card, `wide` for one with a list or a long text.
    pub fn card_width(&self, wide: bool) -> f32 {
        let (right, _) = self.card_margins();
        let most = self.window.width - 2.0 * right;
        if self.narrow {
            return most.min(420.0 * self.text * self.letters);
        }
        most.min(if wide { 330.0 } else { 250.0 } * self.text * self.letters)
    }

    /// The width a name can take under its device.
    pub fn name_width(&self) -> f32 {
        // Letters that the user enlarged get more room, not all that they
        // would take: there are other devices.
        let chosen = self.text / self.zoom;
        let wanted = NAME_WIDTH * self.zoom * f32::midpoint(1.0, chosen) * self.letters;
        if self.narrow {
            // Beside the centre, when the letters allow it.
            let beside = self.centre.x - self.px(RINGS[0] + 6.0) - 10.0;
            wanted.min(beside.max(100.0 * self.text))
        } else {
            wanted
        }
    }

    /// The room left of the radar under the first texts. `None` when there is
    /// none, and those texts go in a card.
    pub fn beside(&self) -> Option<f32> {
        let room = self.centre.x - self.px(RINGS[2]) - self.margin - 14.0;
        let is_high = self.window.height >= 480.0 * self.text;
        (!self.narrow && is_high && room >= 180.0).then_some(room.min(250.0 * self.text))
    }

    /// Everything a device can cover around `centre`: its ring and its name.
    pub fn taken(&self, centre: Point) -> Rectangle {
        let radius = self.target(PROGRESS + PROGRESS_WIDTH / 2.0);
        let width = self.name_width().max(2.0 * radius);
        Rectangle::new(
            Point::new(centre.x - width / 2.0, centre.y - radius),
            Size::new(
                width,
                2.0 * radius + NAME_GAP * self.text + NAME_HEIGHT * self.text,
            ),
        )
    }

    /// In a narrow window, a column on each side of the centre, from the row
    /// beside it.
    fn columns(&self) -> Vec<Point> {
        if !self.narrow {
            return Vec::new();
        }
        let one = self.taken(Point::ORIGIN);
        let aside = (self.window.width / 2.0 - one.width / 2.0 - 6.0).min(self.px(RINGS[2]));
        let first = self.words.height - one.y + 2.0;
        let step = one.height + 6.0;
        let count = ((self.window.height - self.words.height) / step) as u16;
        let rows = (0..count).map(|row| first + f32::from(row) * step);
        let mut rows: Vec<f32> = rows.collect();
        let away = |y: f32| (y - self.centre.y).abs();
        rows.sort_by(|one, other| away(*one).total_cmp(&away(*other)));
        rows.into_iter()
            .flat_map(|y| [aside, -aside].map(|x| Point::new(self.centre.x + x, y)))
            .collect()
    }

    /// The places for devices that the window has, the best first. None of
    /// them touches another, the centre or the texts.
    pub fn seats(&self) -> Vec<Point> {
        let mut rest = *self;
        rest.centre.x += self.shift;
        let half = self.name_width() / 2.0;
        let moved = |seat: Point| Point::new((seat.x - self.shift).max(half + EDGE), seat.y);
        rest.seats_at_rest().into_iter().map(moved).collect()
    }

    /// The place of the circle that adds a device: on the outer ring, away from
    /// every seat. `None` in a window that is full.
    pub fn plus(&self) -> Option<Point> {
        let mut rest = *self;
        rest.centre.x += self.shift;
        let mut taken = rest.reserved();
        taken.extend(
            rest.seats_at_rest()
                .into_iter()
                .map(|seat| rest.taken(seat)),
        );
        let radius = rest.target(PLUS) + 4.0;
        PLUS_ANGLES
            .into_iter()
            .map(|angle| {
                let (sin, cos) = angle.to_radians().sin_cos();
                rest.at(cos * RINGS[2], sin * RINGS[2])
            })
            .find(|at| {
                let corner = Point::new(at.x - radius, at.y - radius);
                let box_ = Rectangle::new(corner, Size::new(2.0 * radius, 2.0 * radius));
                let is_inside = box_.x >= EDGE
                    && box_.y >= EDGE
                    && box_.x + box_.width <= self.window.width - EDGE
                    && box_.y + box_.height <= self.window.height - EDGE;
                is_inside && !taken.iter().any(|other| other.intersects(&box_))
            })
            .map(|at| Point::new(at.x - self.shift, at.y))
    }

    /// The places that no device can take: the texts, the centre, the links and
    /// the card of a request.
    fn reserved(&self) -> Vec<Rectangle> {
        let centre = self.px(RINGS[0] + 6.0);
        let mut taken = vec![
            Rectangle::new(
                Point::ORIGIN,
                Size::new(self.margin + self.words.width, self.words.height),
            ),
            Rectangle::new(
                Point::new(self.centre.x - centre, self.centre.y - centre),
                Size::new(2.0 * centre, 2.0 * centre),
            ),
        ];
        // The links at the bottom left.
        let (right, bottom) = self.card_margins();
        let links = Size::new(
            self.margin + 150.0 * self.text * self.letters,
            bottom + 48.0 * self.text,
        );
        taken.push(Rectangle::new(
            Point::new(0.0, self.window.height - links.height),
            links,
        ));
        // The card of a request. A small window has no place to keep for it.
        let size = Size::new(self.card_width(false), 140.0 * self.text);
        if !self.narrow || self.window.height - self.words.height > 3.0 * size.height {
            taken.push(Rectangle::new(
                Point::new(
                    self.window.width - right - size.width,
                    self.window.height - bottom - size.height,
                ),
                size,
            ));
        }
        taken
    }

    fn seats_at_rest(&self) -> Vec<Point> {
        let window = Rectangle::with_size(self.window);
        let mut taken = self.reserved();
        let around = [1.0, 1.2, 1.4, 1.7, 2.2, 2.8].into_iter().flat_map(|part| {
            (0..24u8).map(move |step| {
                // Right first, then one side and the other.
                let turn = f32::from(step / 2 * 7 % 12) * 15.0;
                let angle = if step % 2 == 0 { -turn } else { turn - 180.0 };
                let (sin, cos) = angle.to_radians().sin_cos();
                (cos * RINGS[2] * part, sin * RINGS[2] * part)
            })
        });
        let drawn = SEATS.into_iter().chain(around);
        let drawn = drawn.map(|(x, y)| self.at(x, y));
        let columns = self.columns();
        let mut seats = Vec::new();
        for seat in columns.into_iter().chain(drawn) {
            let box_ = self.taken(seat);
            let is_inside = box_.x >= window.x + EDGE
                && box_.x + box_.width <= window.width - EDGE
                && box_.y >= EDGE
                && box_.y + box_.height <= window.height - EDGE;
            if is_inside && !taken.iter().any(|other| other.intersects(&box_)) {
                taken.push(box_);
                seats.push(seat);
            }
            if seats.len() == SEATS.len() {
                break;
            }
        }
        seats
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;
    use colony_ui::{FontSize, TextSize, set_font_size, set_text_size};

    fn plan(width: f32, height: f32) -> Plan {
        let window = Size::new(width, height);
        Plan::new(window, &Look::current(window))
    }

    #[test]
    fn the_design_is_kept_as_it_was_drawn() {
        with_globals(|| {
            let plan = plan(1160.0, 560.0);
            assert_eq!((plan.scale, plan.centre), (1.0, Point::new(580.0, 286.0)));
            let seats = plan.seats();
            assert_eq!(
                seats[..3],
                [
                    Point::new(846.0, 154.0),
                    Point::new(356.0, 178.0),
                    Point::new(396.0, 440.0)
                ]
            );
            assert_eq!(seats.len(), 8);
            assert_eq!(plan.card_width(false), 250.0);
        });
    }

    #[test]
    fn a_parcel_waits_on_the_middle_ring_and_never_under_a_device() {
        with_globals(|| {
            // Three devices, as in the design. The smallest window has room for
            // no document on the ring.
            for (width, height) in [
                (1160.0, 560.0),
                (3440.0, 1440.0),
                (900.0, 560.0),
                (760.0, 1200.0),
                (640.0, 700.0),
                (400.0, 700.0),
            ] {
                let plan = plan(width, height);
                let seats = plan.seats();
                let seats = &seats[..3];
                for seat in seats {
                    let at = plan.parking(*seat, seats);
                    let from_centre = at.distance(plan.centre);
                    let off = (from_centre - plan.px(RINGS[1])).abs();
                    assert!(off < 0.01, "{width} by {height}: {from_centre}");
                    let gap = at.distance(*seat) - plan.target(PROGRESS);
                    assert!(gap > plan.px(44.0), "{width} by {height}: {gap}");
                }
            }
            let small = plan(360.0, 320.0);
            for seat in small.seats() {
                let at = small.parking(seat, &small.seats());
                assert!(at.distance(small.centre) < seat.distance(small.centre));
            }
        });
    }

    #[test]
    fn a_wide_card_covers_no_device_of_the_design() {
        with_globals(|| {
            for (width, height) in [(1160.0, 560.0), (1920.0, 1080.0), (3440.0, 1440.0)] {
                let plan = plan(width, height).making_room(1.0);
                let card = width - plan.card_margins().0 - plan.card_width(true);
                for seat in &plan.seats()[..3] {
                    let taken = plan.taken(*seat);
                    assert!(taken.x + taken.width <= card, "{width} by {height}");
                    assert!(taken.x >= 0.0);
                }
            }
        });
    }

    #[test]
    fn the_circle_that_adds_a_device_is_in_nobody_s_way() {
        with_globals(|| {
            let circle = plan(1160.0, 560.0).plus().unwrap();
            assert!((circle.x - 720.9).abs() < 0.1 && (circle.y - 77.1).abs() < 0.1);
            for (width, height) in [
                (1920.0, 1080.0),
                (3440.0, 1440.0),
                (900.0, 560.0),
                (640.0, 700.0),
                (400.0, 700.0),
                (760.0, 1200.0),
            ] {
                let plan = plan(width, height);
                let radius = plan.target(PLUS);
                let Some(at) = plan.plus() else {
                    assert!(plan.narrow, "{width} by {height}");
                    continue;
                };
                for seat in plan.seats() {
                    let device = plan.taken(seat).expand(radius);
                    assert!(!device.contains(at), "{width} by {height}");
                }
                let aside = plan.making_room(1.0).plus().unwrap();
                assert_eq!(aside.y, at.y, "it moves with the radar");
            }
        });
    }

    #[test]
    fn a_request_covers_no_device_in_a_narrow_window() {
        with_globals(|| {
            for (width, height) in [(400.0, 700.0), (640.0, 700.0), (760.0, 1200.0)] {
                let plan = plan(width, height);
                let (right, bottom) = plan.card_margins();
                let size = Size::new(plan.card_width(false), 140.0);
                let corner = Point::new(width - right - size.width, height - bottom - size.height);
                let card = Rectangle::new(corner, size);
                let seats = plan.seats();
                assert!(seats.len() >= 3, "{width} by {height}");
                let covered = |seat: &Point| plan.taken(*seat).intersects(&card);
                assert!(!seats.iter().any(covered), "{width} by {height}");
            }
        });
    }

    #[test]
    fn devices_never_cover_each_other_in_any_window() {
        with_globals(|| {
            for size in [
                (FontSize::Default, TextSize::Default),
                (FontSize::Large, TextSize::XLarge),
            ] {
                set_font_size(size.0);
                set_text_size(size.1);
                for (width, height) in [
                    (1160.0, 560.0),
                    (1920.0, 1080.0),
                    (3440.0, 1440.0),
                    (900.0, 560.0),
                    (640.0, 700.0),
                    (400.0, 700.0),
                    (360.0, 320.0),
                    (1160.0, 340.0),
                ] {
                    let plan = plan(width, height);
                    let boxes: Vec<_> = plan.seats().iter().map(|at| plan.taken(*at)).collect();
                    for (index, one) in boxes.iter().enumerate() {
                        assert!(one.y >= 0.0 && one.y + one.height <= height, "{one:?}");
                        assert!(
                            !boxes[index + 1..].iter().any(|other| other.intersects(one)),
                            "{width} by {height}"
                        );
                    }
                }
            }
        });
    }
}
