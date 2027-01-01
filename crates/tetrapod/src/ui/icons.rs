//! The drawings of the design: one family of 24 units, one line width, round
//! ends. The paths are the ones of the approved pictures, written as SVG paths.

use crate::engine::state::Kind;
use iced::widget::canvas::path::Builder;
use iced::widget::canvas::{self, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Element, Point, Rectangle, Renderer, Theme, mouse};
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Photo,
    Film,
    File,
    Zip,
    Folder,
    Text,
    Paste,
    Phone,
    Laptop,
    Tablet,
    Crate,
    Plus,
    Down,
    Drop,
    Again,
    /// Back to where it was.
    Back,
}

impl Icon {
    fn path(self) -> &'static str {
        match self {
            Icon::Photo => {
                "M6.5 4h11A2.5 2.5 0 0 1 20 6.5v11a2.5 2.5 0 0 1-2.5 2.5h-11A2.5 2.5 0 0 1 4 17.5v-11A2.5 2.5 0 0 1 6.5 4ZM4.2 16.8l4.2-4.3a1.6 1.6 0 0 1 2.3 0l7 7.2M17.2 8.6a1.5 1.5 0 1 1-3 0a1.5 1.5 0 1 1 3 0Z"
            }
            Icon::Film => {
                "M6.5 4.5h11A2.5 2.5 0 0 1 20 7v10a2.5 2.5 0 0 1-2.5 2.5h-11A2.5 2.5 0 0 1 4 17V7A2.5 2.5 0 0 1 6.5 4.5ZM10.2 9.2l4.6 2.8l-4.6 2.8Z"
            }
            Icon::File => {
                "M13.5 3.5H8A2.5 2.5 0 0 0 5.5 6v12A2.5 2.5 0 0 0 8 20.5h8a2.5 2.5 0 0 0 2.5-2.5V8.5ZM13.5 3.5v3.5A1.5 1.5 0 0 0 15 8.5h3.5"
            }
            Icon::Zip => {
                "M13.5 3.5H8A2.5 2.5 0 0 0 5.5 6v12A2.5 2.5 0 0 0 8 20.5h8a2.5 2.5 0 0 0 2.5-2.5V8.5ZM13.5 3.5v3.5A1.5 1.5 0 0 0 15 8.5h3.5M10 8v.01M10 11v.01M10 14v2.5"
            }
            Icon::Folder => {
                "M5.5 5.5h4l2.2 2.5h6.8A1.8 1.8 0 0 1 20.3 9.8v7.4A1.8 1.8 0 0 1 18.5 19h-13A1.8 1.8 0 0 1 3.7 17.2V7.3A1.8 1.8 0 0 1 5.5 5.5Z"
            }
            Icon::Text => "M5 7.5V5.5h14v2M12 5.5v13M9.5 18.5h5",
            Icon::Paste => {
                "M9 5H7.5A2 2 0 0 0 5.5 7v11.5a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2H15M10.3 3.5h3.4A1.3 1.3 0 0 1 15 4.8v.9A1.3 1.3 0 0 1 13.7 7h-3.4A1.3 1.3 0 0 1 9 5.7v-.9A1.3 1.3 0 0 1 10.3 3.5ZM9 12h6M9 15.5h4"
            }
            Icon::Phone => {
                "M8.8 3h6.4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-6.4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM10.8 18h2.4"
            }
            Icon::Laptop => "M7 5h10a1.8 1.8 0 0 1 1.8 1.8V15H5.2V6.8A1.8 1.8 0 0 1 7 5ZM3 18.5h18",
            Icon::Tablet => {
                "M7.5 3.5h9a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2v-13a2 2 0 0 1 2-2ZM12 17.3v.01"
            }
            Icon::Crate => {
                "M12 3.5l7.5 4v9l-7.5 4l-7.5-4v-9ZM4.7 7.7l7.3 4l7.3-4M12 11.7v8.6M8.2 5.6l7.4 4"
            }
            Icon::Plus => "M12 5v14M5 12h14",
            Icon::Down => "M7.5 10l4.5 4.5L16.5 10",
            Icon::Back => "M14 7.5L9.5 12l4.5 4.5",
            Icon::Drop => "M12 4v11M7.5 10.8l4.5 4.5l4.5-4.5M5 19.5h14",
            Icon::Again => "M19.5 12a7.5 7.5 0 1 1-2.3-5.4M17.6 3.2v3.6h-3.6",
        }
    }

    /// The drawing of a kind of device.
    pub fn of(kind: Kind) -> Icon {
        match kind {
            Kind::Phone => Icon::Phone,
            Kind::Tablet => Icon::Tablet,
            _ => Icon::Laptop,
        }
    }

    /// The drawing of a kind of file, by the end of its name.
    pub fn of_file(name: &str) -> Icon {
        let extension = name.rsplit_once('.').map(|(_, it)| it.to_ascii_lowercase());
        match extension.as_deref() {
            Some("jpg" | "jpeg" | "png" | "webp" | "gif" | "heic" | "avif") => Icon::Photo,
            Some("mp4" | "mov" | "mkv" | "webm" | "avi") => Icon::Film,
            Some("zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "zst") => Icon::Zip,
            _ => Icon::File,
        }
    }

    /// Where the right edge of the drawing is, from its middle, in units: the
    /// devices are narrower than their 24 units and end on the edge of the plate.
    pub fn right_side(self) -> f32 {
        match self {
            Icon::Phone => 5.2,
            Icon::Laptop => 9.0,
            Icon::Tablet => 6.5,
            _ => 8.0,
        }
    }
}

/// Draws `icon` with its middle at `centre`, `size` across, lines `line` wide.
pub fn draw(frame: &mut Frame, icon: Icon, centre: Point, size: f32, color: Color, line: f32) {
    let corner = Point::new(centre.x - size / 2.0, centre.y - size / 2.0);
    let path = parse(icon.path(), corner, size / 24.0);
    let stroke = Stroke {
        width: line,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
    .with_color(color);
    frame.stroke(&path, stroke);
}

/// A drawing that is lit: a soft light under its lines.
pub fn lit(
    frame: &mut Frame,
    icon: Icon,
    centre: Point,
    size: f32,
    glow: Color,
    color: Color,
    line: f32,
) {
    draw(
        frame,
        icon,
        centre,
        size,
        Color { a: 0.16, ..glow },
        4.0 * line,
    );
    draw(
        frame,
        icon,
        centre,
        size,
        Color { a: 0.22, ..glow },
        2.4 * line,
    );
    draw(frame, icon, centre, size, color, line);
}

/// A drawing among words, `size` points across.
pub fn element<'a, Message: 'a>(
    icon: Icon,
    size: f32,
    color: Color,
    line: f32,
) -> Element<'a, Message> {
    iced::widget::canvas(Drawing { icon, color, line })
        .width(size)
        .height(size)
        .into()
}

struct Drawing {
    icon: Icon,
    color: Color,
    line: f32,
}

impl<Message> canvas::Program<Message> for Drawing {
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
        let centre = frame.center();
        draw(
            &mut frame,
            self.icon,
            centre,
            bounds.width,
            self.color,
            self.line,
        );
        vec![frame.into_geometry()]
    }
}

/// The numbers and letters of an SVG path.
struct Tokens<'a> {
    rest: &'a str,
}

impl Tokens<'_> {
    fn skip(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', ',']);
    }

    fn command(&mut self) -> Option<char> {
        self.skip();
        let first = self.rest.chars().next()?;
        first.is_ascii_alphabetic().then(|| {
            self.rest = &self.rest[1..];
            first
        })
    }

    fn has_number(&mut self) -> bool {
        self.skip();
        self.rest
            .starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.')
    }

    fn number(&mut self) -> f32 {
        self.skip();
        let bytes = self.rest.as_bytes();
        let mut end = usize::from(bytes.first() == Some(&b'-'));
        let mut dot = false;
        while let Some(&byte) = bytes.get(end) {
            match byte {
                b'0'..=b'9' => {}
                b'.' if !dot => dot = true,
                _ => break,
            }
            end += 1;
        }
        let (number, rest) = self.rest.split_at(end);
        self.rest = rest;
        number.parse().unwrap_or(0.0)
    }

    fn point(&mut self) -> (f32, f32) {
        (self.number(), self.number())
    }
}

/// The path `d` in units of 24, its corner at `corner`, `k` points per unit. The
/// commands of these drawings: M, L, H, V, A, Z, in both cases.
fn parse(d: &str, corner: Point, k: f32) -> Path {
    let at = |(x, y): (f32, f32)| Point::new(corner.x + x * k, corner.y + y * k);
    let mut tokens = Tokens { rest: d };
    let mut path = Builder::new();
    let (mut here, mut start) = ((0.0, 0.0), (0.0, 0.0));
    while let Some(command) = tokens.command() {
        let relative = command.is_ascii_lowercase();
        let from = |here: (f32, f32), (x, y): (f32, f32)| {
            if relative {
                (here.0 + x, here.1 + y)
            } else {
                (x, y)
            }
        };
        let mut first = true;
        loop {
            match command.to_ascii_uppercase() {
                'M' => {
                    here = from(here, tokens.point());
                    if first {
                        start = here;
                        path.move_to(at(here));
                    } else {
                        path.line_to(at(here));
                    }
                }
                'L' => {
                    here = from(here, tokens.point());
                    path.line_to(at(here));
                }
                'H' => {
                    let x = tokens.number();
                    here.0 = if relative { here.0 + x } else { x };
                    path.line_to(at(here));
                }
                'V' => {
                    let y = tokens.number();
                    here.1 = if relative { here.1 + y } else { y };
                    path.line_to(at(here));
                }
                'A' => {
                    let radii = tokens.point();
                    let _turn = tokens.number();
                    let large = tokens.number() != 0.0;
                    let sweep = tokens.number() != 0.0;
                    let to = from(here, tokens.point());
                    arc(&mut path, here, to, radii, large, sweep, &at);
                    here = to;
                }
                'Z' => {
                    path.close();
                    here = start;
                    break;
                }
                _ => break,
            }
            first = false;
            if !tokens.has_number() {
                break;
            }
        }
    }
    path.build()
}

/// An SVG arc without a turn, as curves.
fn arc(
    path: &mut Builder,
    from: (f32, f32),
    to: (f32, f32),
    radii: (f32, f32),
    large: bool,
    sweep: bool,
    at: &impl Fn((f32, f32)) -> Point,
) {
    let curves = curves(from, to, radii, large, sweep);
    if curves.is_empty() {
        path.line_to(at(to));
    }
    for [one, two, end] in curves {
        path.bezier_curve_to(at(one), at(two), at(end));
    }
}

type Pair = (f32, f32);

/// The cubic curves of an arc, a quarter turn at most each: two handles and the
/// end. None for a straight line. From the SVG notes on arcs, section F.6.5.
fn curves(from: Pair, to: Pair, (rx, ry): Pair, large: bool, sweep: bool) -> Vec<[Pair; 3]> {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || from == to {
        return Vec::new();
    }
    let (x1, y1) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let lambda = (x1 / rx).powi(2) + (y1 / ry).powi(2);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let top = (rx * ry).powi(2) - (rx * y1).powi(2) - (ry * x1).powi(2);
    let bottom = (rx * y1).powi(2) + (ry * x1).powi(2);
    let coef = sign * (top / bottom).max(0.0).sqrt();
    let (cx1, cy1) = (coef * rx * y1 / ry, -coef * ry * x1 / rx);
    let centre = (
        cx1 + f32::midpoint(from.0, to.0),
        cy1 + f32::midpoint(from.1, to.1),
    );
    let angle = |x: f32, y: f32| y.atan2(x);
    let first = angle((x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut turn = angle((-x1 - cx1) / rx, (-y1 - cy1) / ry) - first;
    if sweep && turn < 0.0 {
        turn += TAU;
    } else if !sweep && turn > 0.0 {
        turn -= TAU;
    }
    // A quarter at most each. The angle of three quarters can come out a
    // little over 3π/2 (seen on Apple's processors): that is still three.
    let parts = (turn.abs() / FRAC_PI_2 - 1e-3).ceil().max(1.0);
    let step = turn / parts;
    let handle = 4.0 / 3.0 * (step / 4.0).tan();
    let on = |a: f32| (centre.0 + rx * a.cos(), centre.1 + ry * a.sin());
    let along = |a: f32| (-rx * a.sin(), ry * a.cos());
    (0..parts as u8)
        .map(|part| {
            let a = first + step * f32::from(part);
            let (start, end) = (on(a), on(a + step));
            let (d1, d2) = (along(a), along(a + step));
            let one = (start.0 + handle * d1.0, start.1 + handle * d1.1);
            let two = (end.0 - handle * d2.0, end.1 - handle * d2.1);
            [one, two, end]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_of_a_path_are_read_as_svg_writes_them() {
        let mut tokens = Tokens {
            rest: "1.6-.5.5,2 -3.25",
        };
        let read: Vec<f32> =
            std::iter::from_fn(|| tokens.has_number().then(|| tokens.number())).collect();
        assert_eq!(read, [1.6, -0.5, 0.5, 2.0, -3.25]);
        let mut tokens = Tokens { rest: "a2 2 0 0 1" };
        assert_eq!(tokens.command(), Some('a'));
        assert_eq!(tokens.number(), 2.0);
    }

    #[test]
    fn a_quarter_arc_ends_where_svg_says() {
        // The rounded corner at the top right of a box: its centre is (0, 2).
        let corner = curves((0.0, 0.0), (2.0, 2.0), (2.0, 2.0), false, true);
        assert_eq!(corner.len(), 1);
        let [one, two, end] = corner[0];
        assert!((end.0 - 2.0).abs() < 1e-5 && (end.1 - 2.0).abs() < 1e-5);
        let middle = |a: f32, b: f32, c: f32, d: f32| 0.125 * (a + 3.0 * b + 3.0 * c + d);
        let (x, y) = (
            middle(0.0, one.0, two.0, end.0),
            middle(0.0, one.1, two.1, end.1),
        );
        assert!(
            (x.hypot(y - 2.0) - 2.0).abs() < 0.01,
            "on the circle: {x} {y}"
        );
        assert!(x > 1.0 && y < 1.0, "on the outer side");
        // The other way round, a large arc is three quarters.
        assert_eq!(
            curves((0.0, 0.0), (2.0, 2.0), (2.0, 2.0), true, true).len(),
            3
        );
        // Every drawing can be read to its end.
        for icon in [
            Icon::Photo,
            Icon::Film,
            Icon::File,
            Icon::Zip,
            Icon::Folder,
            Icon::Text,
            Icon::Paste,
            Icon::Phone,
            Icon::Laptop,
            Icon::Tablet,
            Icon::Crate,
            Icon::Plus,
            Icon::Down,
            Icon::Drop,
            Icon::Again,
            Icon::Back,
        ] {
            let mut tokens = Tokens { rest: icon.path() };
            while tokens.command().is_some() {
                while tokens.has_number() {
                    tokens.number();
                }
            }
            assert!(tokens.rest.trim().is_empty(), "{icon:?}");
        }
    }
}
