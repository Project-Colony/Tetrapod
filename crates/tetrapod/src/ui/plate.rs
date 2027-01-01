//! The metal plates of the design: the devices, Ajouter, the buttons of the
//! scene and the card. Gunmetal lit from the upper left on a dark theme, light
//! brushed metal on a light one, opaque with a strong edge in high contrast.

use super::look::{Look, mix};
use super::press::Status;
use colony_ui::contrast_on;
use colony_ui::theme::contrast_ratio;
use iced::widget::canvas::{Fill, Frame, Gradient, Path, Stroke, fill, gradient, stroke};
use iced::{Color, Point, Size, border};

/// Room around a plate for the ring of the keyboard.
pub const MARGIN: f32 = 4.0;

/// The light on the left edge of a device.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Lamp {
    /// Ajouter, a button: none.
    #[default]
    None,
    /// A known device that is there.
    Lit,
    /// Unknown, or away.
    Off,
    /// The name of a known device with another certificate.
    Red,
    /// A transfer, this part done.
    Part(f32),
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Plate {
    pub lamp: Lamp,
    pub away: bool,
    /// Files are held over it.
    pub hot: bool,
    /// Picked with Shift.
    pub chosen: bool,
    /// The main button, in the colour of the lamps.
    pub amber: bool,
    pub radius: f32,
}

/// The colours of the metal on `look`: top, bottom, the lit edge and the dark one.
pub fn metal(look: &Look) -> [Color; 4] {
    let body = look.body;
    if look.strong {
        return [body, body, look.heading, look.heading];
    }
    if look.ground.r + look.ground.g + look.ground.b > 1.5 {
        [
            mix(body, Color::WHITE, 0.35),
            mix(body, Color::BLACK, 0.06),
            Color::WHITE,
            mix(body, Color::BLACK, 0.35),
        ]
    } else {
        [
            mix(body, Color::WHITE, 0.07),
            mix(body, Color::BLACK, 0.22),
            Color::from_rgb(1.0, 0.80, 0.62),
            Color::BLACK,
        ]
    }
}

/// The colours of the words on a plate: readable on the end of its metal that
/// is closest to them.
pub fn on(look: &Look) -> Look {
    let [top, bottom, ..] = metal(look);
    let light = look.ground.r + look.ground.g + look.ground.b > 1.5;
    look.over(if light { bottom } else { top })
}

/// The ink of the words on a plate, `amber` for the main button.
pub fn ink(look: &Look, amber: bool) -> Color {
    if amber {
        contrast_on(look.lamp)
    } else {
        on(look).heading
    }
}

/// The two ends of the main button: the colour of the lamps, moved away from
/// its ink until the words on it are read.
pub fn main_button(look: &Look) -> [Color; 2] {
    let ink = ink(look, true);
    let away = if ink.r + ink.g + ink.b > 1.5 {
        Color::BLACK
    } else {
        Color::WHITE
    };
    let ends = |fill: Color| [mix(fill, Color::WHITE, 0.18), mix(fill, Color::BLACK, 0.08)];
    (0u8..=20)
        .map(|step| ends(mix(look.lamp, away, f32::from(step) / 20.0)))
        .find(|ends| ends.iter().all(|end| contrast_ratio(ink, *end) >= 4.5))
        .unwrap_or_else(|| ends(away))
}

/// The colour over a plate that files are held over, with how much of it lies
/// at its top, two thirds down and at its bottom: the copper of the design with
/// kaya, the lamps' colour in other themes. Lighter where the words on it would
/// not be read.
pub fn hot(look: &Look) -> (Color, [f32; 3]) {
    let (color, parts) = if look.mode == tetrapod_scene::Mode::Kaya {
        (Color::from_rgb8(0xff, 0x8a, 0x2a), [0.5, 0.34, 0.24])
    } else {
        (look.lamp, [0.42, 0.26, 0.16])
    };
    let words = on(look);
    let [top, bottom, ..] = metal(look);
    let read = |[first, _, last]: [f32; 3]| {
        [(top, first), (bottom, last)].iter().all(|(metal, part)| {
            let fill = mix(*metal, color, *part);
            [words.heading, words.text]
                .iter()
                .all(|ink| contrast_ratio(*ink, fill) >= 4.5)
        })
    };
    let parts = (0u8..=10)
        .map(|step| parts.map(|part| part * f32::from(10 - step) / 10.0))
        .find(|parts| read(*parts))
        .unwrap_or([0.0; 3]);
    (color, parts)
}

fn rounded(at: Point, size: Size, radius: f32) -> Path {
    Path::rounded_rectangle(at, size, border::radius(radius.min(size.height / 2.0)))
}

fn linear(from: Point, to: Point, stops: &[(f32, Color)]) -> Gradient {
    let mut line = gradient::Linear::new(from, to);
    for (offset, color) in stops {
        line = line.add_stop(*offset, *color);
    }
    Gradient::Linear(line)
}

/// Draws the plate over the whole frame but its margin.
pub fn paint(frame: &mut Frame, look: &Look, plate: Plate, status: Status) {
    let size = Size::new(frame.width() - 2.0 * MARGIN, frame.height() - 2.0 * MARGIN);
    let sink = if status.pressed { 1.0 } else { 0.0 };
    let at = Point::new(MARGIN, MARGIN + sink);
    let radius = plate.radius;
    let shape = rounded(at, size, radius);
    let end = Point::new(at.x + size.width, at.y + size.height);
    let [top, bottom, lit, dark] = metal(look);
    let (top, bottom) = if plate.amber {
        let [top, bottom] = main_button(look);
        (top, bottom)
    } else {
        (top, bottom)
    };
    // Under the pointer it comes forward, pressed it goes in.
    let toward = |color: Color| {
        let color = mix(color, look.heading, 0.06 * status.hover);
        if status.pressed {
            mix(color, Color::BLACK, 0.12)
        } else if plate.away && !look.strong {
            mix(color, look.ground, 0.35)
        } else {
            color
        }
    };
    let body = linear(at, end, &[(0.0, toward(top)), (1.0, toward(bottom))]);
    frame.fill(
        &shape,
        Fill {
            style: fill::Style::Gradient(body),
            ..Fill::default()
        },
    );
    if look.strong {
        frame.stroke(
            &shape,
            Stroke::default().with_color(look.heading).with_width(1.5),
        );
    } else {
        brushed(frame, look, at, size, radius, plate.amber);
        if let Lamp::Lit | Lamp::Red | Lamp::Part(_) = plate.lamp {
            warmth(frame, look, plate, at, size);
        }
        // The evening comes from the upper left: a lit edge there, a dark one
        // below.
        let edge = |color: Color, alpha: f32| Color { a: alpha, ..color };
        let strength = if plate.away { 0.5 } else { 1.0 };
        let light = linear(
            at,
            Point::new(at.x + size.width.min(360.0) * 0.6, at.y + size.height),
            &[
                (0.0, edge(lit, 0.5 * strength)),
                (0.45, edge(lit, 0.12 * strength)),
                (1.0, edge(lit, 0.0)),
            ],
        );
        frame.stroke(
            &shape,
            Stroke {
                style: stroke::Style::Gradient(light),
                width: 1.0,
                ..Stroke::default()
            },
        );
        let inner = rounded(
            Point::new(at.x + 0.8, at.y + 1.2),
            Size::new(size.width - 1.6, size.height - 2.0),
            radius - 0.8,
        );
        let shade = linear(
            Point::new(at.x, at.y + size.height * 0.5),
            Point::new(at.x, at.y + size.height),
            &[(0.0, edge(dark, 0.0)), (1.0, edge(dark, 0.45))],
        );
        frame.stroke(
            &inner,
            Stroke {
                style: stroke::Style::Gradient(shade),
                width: 1.2,
                ..Stroke::default()
            },
        );
    }
    if plate.hot && !look.strong {
        let glow = Color {
            a: 0.9,
            ..mix(look.lamp, Color::WHITE, 0.25)
        };
        frame.stroke(&shape, Stroke::default().with_color(glow).with_width(2.0));
        let (color, [top, middle, bottom]) = hot(look);
        let wash = linear(
            at,
            Point::new(at.x, end.y),
            &[
                (0.0, Color { a: top, ..color }),
                (0.6, Color { a: middle, ..color }),
                (1.0, Color { a: bottom, ..color }),
            ],
        );
        frame.fill(
            &shape,
            Fill {
                style: fill::Style::Gradient(wash),
                ..Fill::default()
            },
        );
        // The design glows brightest along the inside of its edge.
        for (inset, alpha) in [(2.0, 0.30), (4.5, 0.16), (8.0, 0.07)] {
            let rim = rounded(
                Point::new(at.x + inset, at.y + inset),
                Size::new(size.width - 2.0 * inset, size.height - 2.0 * inset),
                radius - inset,
            );
            frame.stroke(
                &rim,
                Stroke::default()
                    .with_color(Color { a: alpha, ..color })
                    .with_width(3.0),
            );
        }
    }
    if plate.chosen {
        frame.stroke(
            &shape,
            Stroke::default().with_color(look.lamp).with_width(2.0),
        );
    }
    lamp(frame, look, plate, at, size);
    if status.focused {
        let ring = rounded(
            Point::new(1.0, 1.0),
            Size::new(frame.width() - 2.0, frame.height() - 2.0),
            radius + MARGIN - 1.0,
        );
        frame.stroke(
            &ring,
            Stroke::default().with_color(look.ring()).with_width(2.0),
        );
    }
}

/// Fine lines along the plate, as in brushed metal. The same on every plate.
fn brushed(frame: &mut Frame, look: &Look, at: Point, size: Size, radius: f32, amber: bool) {
    if amber {
        return;
    }
    let light = look.ground.r + look.ground.g + look.ground.b > 1.5;
    let (ink, strength) = if light {
        (Color::BLACK, 0.035)
    } else {
        (Color::WHITE, 0.025)
    };
    let mut seed = 0x9e37_79b9_u32;
    let mut y = at.y + radius * 0.5;
    while y < at.y + size.height - radius * 0.5 {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let part = (seed % 1000) as f32 / 1000.0;
        let from = at.x + radius * 0.4 + part * size.width * 0.3;
        let to = at.x + size.width - radius * 0.4 - (1.0 - part) * size.width * 0.2;
        let line = Path::line(Point::new(from, y), Point::new(to, y));
        let color = Color {
            a: strength * (0.4 + part),
            ..ink
        };
        frame.stroke(&line, Stroke::default().with_color(color).with_width(0.7));
        y += 2.0 + 3.0 * part;
    }
}

/// The warm light that the lamp throws on its plate.
fn warmth(frame: &mut Frame, look: &Look, plate: Plate, at: Point, size: Size) {
    let color = if plate.lamp == Lamp::Red {
        look.error
    } else {
        look.lamp
    };
    let middle = Point::new(at.x + 17.0, at.y + lamp_middle(size.height));
    // A red plate glows as in the approved picture: its warning is the point.
    let strength = match plate.lamp {
        Lamp::Red => 0.16,
        _ if plate.hot => 0.10,
        _ => 0.05,
    };
    for step in 1..=5u8 {
        let reach = f32::from(step) * 18.0;
        let glow = Path::circle(middle, reach.min(size.height * 1.4));
        let color = Color {
            a: strength / f32::from(step),
            ..color
        };
        frame.with_save(|frame| {
            frame.fill(&glow, color);
        });
    }
}

fn lamp_middle(height: f32) -> f32 {
    if height < 150.0 { height / 2.0 } else { 48.0 }
}

/// The bar of light on the left: lit, off, red, or lit up to a part.
fn lamp(frame: &mut Frame, look: &Look, plate: Plate, at: Point, size: Size) {
    let half = if size.height < 150.0 { 15.0 } else { 24.0 };
    let middle = Point::new(at.x + 17.0, at.y + lamp_middle(size.height));
    let color = match plate.lamp {
        Lamp::None => return,
        Lamp::Red => look.error,
        _ => look.lamp,
    };
    let socket = rounded(
        Point::new(middle.x - 3.0, middle.y - half - 1.2),
        Size::new(6.0, 2.0 * half + 2.4),
        3.0,
    );
    let ground = if look.ground.r + look.ground.g + look.ground.b > 1.5 {
        mix(look.body, Color::BLACK, 0.3)
    } else {
        Color::from_rgba(0.03, 0.02, 0.02, 0.5)
    };
    frame.fill(&socket, ground);
    let bar = |from: f32, to: f32, color: Color, frame: &mut Frame| {
        let top = middle.y + half - 2.0 * half * to;
        let height = 2.0 * half * (to - from);
        if height > 0.0 {
            let shape = rounded(Point::new(middle.x - 2.0, top), Size::new(4.0, height), 2.0);
            frame.fill(&shape, color);
        }
    };
    let off = mix(look.body, look.heading, 0.3);
    let lit = mix(color, Color::WHITE, 0.25);
    match plate.lamp {
        Lamp::Off => bar(0.0, 1.0, off, frame),
        Lamp::Part(part) => {
            let part = part.clamp(0.0, 1.0);
            bar(part, 1.0, off, frame);
            bar(0.0, part, lit, frame);
        }
        _ => {
            if !look.strong {
                let glow = rounded(
                    Point::new(middle.x - 5.0, middle.y - half - 3.0),
                    Size::new(10.0, 2.0 * half + 6.0),
                    5.0,
                );
                frame.fill(&glow, Color { a: 0.25, ..color });
            }
            bar(0.0, 1.0, lit, frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;
    use crate::ui::look::DRAWN_FOR;
    use colony_ui::theme::{THEME_FAMILIES, set_active_theme, set_high_contrast};

    #[test]
    fn the_words_on_a_plate_are_read_on_all_of_its_metal() {
        with_globals(|| {
            for strong in [false, true] {
                set_high_contrast(strong);
                for (family, variant) in THEME_FAMILIES
                    .iter()
                    .flat_map(|family| family.variants.iter().map(move |v| (family.key, v.key)))
                {
                    set_active_theme(family, variant);
                    let look = Look::current(DRAWN_FOR);
                    let words = on(&look);
                    let floor = if strong { 7.0 } else { 4.5 };
                    for metal in &metal(&look)[..2] {
                        for (color, what) in [(words.heading, "names"), (words.muted, "lines")] {
                            let ratio = contrast_ratio(color, *metal);
                            assert!(ratio >= floor, "{family} {variant}, {what}: {ratio:.2}");
                        }
                    }
                    // Under the words of a plate that files are held over (the
                    // light of its edge stays outside of them). High contrast
                    // has none.
                    let (hot_color, [top, _, bottom]) = hot(&look);
                    if (family, variant, strong) == ("stellar_blade", "kaya", false) {
                        assert!(top >= 0.5, "kaya keeps the copper of the design: {top}");
                    }
                    let [metal_top, metal_bottom, ..] = metal(&look);
                    let washed = [(metal_top, top), (metal_bottom, bottom)];
                    for (metal, part) in washed.into_iter().filter(|_| !strong) {
                        let fill = mix(metal, hot_color, part);
                        // Its line says what a drop does, in the colour of texts.
                        for (color, what) in [(words.heading, "names"), (words.text, "lines")] {
                            let ratio = contrast_ratio(color, fill);
                            assert!(ratio >= 4.5, "{family} {variant}, {what} hot: {ratio:.2}");
                        }
                    }
                    for fill in main_button(&look) {
                        let ratio = contrast_ratio(ink(&look, true), fill);
                        assert!(ratio >= 4.5, "{family} {variant}, main button: {ratio:.2}");
                    }
                }
            }
            set_high_contrast(false);
        });
    }
}
