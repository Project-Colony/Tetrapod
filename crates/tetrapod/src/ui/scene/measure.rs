//! For the tests: what lies under the texts of the window, and the contrast
//! of each text with it, as the design measured it. The stills are painted on
//! the processor with the veils added here; a picture drawn by the graphics
//! card already has its veils.

use super::{Calm, Shade, Veils, alpha, head_calm, painted, ring_calm};
use crate::i18n::t;
use crate::ui::deck::{ASCENT, BIG, BODY, Deck, HEAD, Head, MID, TITLE};
use crate::ui::fit::measure;
use crate::ui::look::Look;
use iced::widget::image::Handle;
use iced::{Color, Point};
use tetrapod_scene::Scene;

/// A text to measure: where its baseline starts, its size, its length, its
/// colour and what it is.
pub type Text = (Point, f32, f32, Color, &'static str);

/// What lies under the texts of a window: the still, then the veils in the
/// order they are drawn, `scale` pixels a point.
pub struct Under {
    pixels: Vec<[f32; 3]>,
    width: usize,
    height: usize,
    scale: f32,
    veil: [f32; 3],
    /// The colour of the darkening from the top.
    dusk: [f32; 3],
    /// The colour of the veil beside a panel.
    side: [f32; 3],
    strong: bool,
    veils: Veils,
    calms: Vec<Calm>,
}

impl Under {
    pub fn new(look: &Look, deck: &Deck, scene: Scene, head: Head, quiet: bool) -> Self {
        let mut calms = vec![head_calm(deck, look, head)];
        if let Some(ring) = deck.ring(scene).filter(|_| !quiet) {
            calms.push(ring_calm(look, ring));
        }
        let veils = Veils {
            top: super::top(deck, head),
            bottom: super::bottom(deck),
            side: Vec::new(),
            quiet,
        };
        Self::with(look, deck, scene, Shade::Plain, veils, calms, 1.0)
    }

    pub fn with(
        look: &Look,
        deck: &Deck,
        scene: Scene,
        shade: Shade,
        veils: Veils,
        calms: Vec<Calm>,
        scale: f32,
    ) -> Self {
        let width = (deck.window.width * scale).round() as usize;
        let height = (deck.window.height * scale).round() as usize;
        let pixels = match painted(look, deck, scene, scale, shade) {
            Some(Handle::Rgba { pixels, .. }) => pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| [0, 1, 2].map(|c| f32::from(p[c]) / 255.0))
                .collect(),
            _ => vec![[look.ground.r, look.ground.g, look.ground.b]; width * height],
        };
        Self {
            pixels,
            width,
            height,
            scale,
            veil: [look.veil.r, look.veil.g, look.veil.b],
            dusk: {
                let dusk = look.dusk();
                [dusk.r, dusk.g, dusk.b]
            },
            side: {
                let side = look.side_veil();
                [side.r, side.g, side.b]
            },
            strong: look.strong,
            veils,
            calms,
        }
    }

    /// A window as it was drawn, veils and all, `scale` pixels a point.
    pub fn drawn(rgba: &[u8], width: usize, height: usize, scale: f32) -> Self {
        Self {
            pixels: rgba
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| [0, 1, 2].map(|c| f32::from(p[c]) / 255.0))
                .collect(),
            width,
            height,
            scale,
            veil: [0.0; 3],
            dusk: [0.0; 3],
            side: [0.0; 3],
            strong: false,
            veils: Veils::default(),
            calms: Vec::new(),
        }
    }

    /// What lies at the point `x`, `y` of the window.
    fn at(&self, x: usize, y: usize) -> Option<[f32; 3]> {
        let (px, py) = (
            ((x as f32 + 0.5) * self.scale) as usize,
            ((y as f32 + 0.5) * self.scale) as usize,
        );
        if px >= self.width || py >= self.height {
            return None;
        }
        let mut pixel = *self.pixels.get(py * self.width + px)?;
        let lay = |pixel: &mut [f32; 3], color: [f32; 3], part: f32| {
            for c in 0..3 {
                pixel[c] += (color[c] - pixel[c]) * part;
            }
        };
        let over = |pixel: &mut [f32; 3], part: f32| lay(pixel, self.veil, part);
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        if self.strong {
            over(&mut pixel, 0.88);
            return Some(pixel);
        }
        let veils = &self.veils;
        if veils.quiet {
            over(&mut pixel, 0.3);
        }
        if let (Some(first), Some(last)) = (veils.top.first(), veils.top.last())
            && (first.0..=last.0).contains(&y)
        {
            lay(&mut pixel, self.dusk, alpha(&veils.top, y));
        }
        if veils.bottom.first().is_some_and(|first| y >= first.0) {
            over(&mut pixel, alpha(&veils.bottom, y));
        }
        if veils.side.first().is_some_and(|first| x >= first.0) {
            lay(&mut pixel, self.side, alpha(&veils.side, x));
        }
        for calm in &self.calms {
            let color = [calm.color.r, calm.color.g, calm.color.b];
            lay(&mut pixel, color, calm.part(Point::new(x, y)));
        }
        Some(pixel)
    }
}

pub fn luminance(c: [f32; 3]) -> f32 {
    let lin = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// The contrast of `color` with the most hostile twentieth of what lies
/// behind a text whose baseline starts at `at`, as the design measured it.
pub fn contrast(ground: &Under, at: Point, size: f32, long: f32, color: Color) -> f32 {
    let (x0, x1) = (
        at.x.max(0.0) as usize,
        (at.x + long).min(ground.width as f32 / ground.scale - 1.0) as usize,
    );
    let (y0, y1) = (
        (at.y - 0.74 * size).max(0.0) as usize,
        (at.y + 0.2 * size) as usize,
    );
    let mut under: Vec<f32> = (y0..=y1)
        .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
        .filter_map(|(x, y)| ground.at(x, y).map(luminance))
        .collect();
    under.sort_by(f32::total_cmp);
    if under.is_empty() {
        return f32::MAX;
    }
    let text = luminance([color.r, color.g, color.b]);
    let ratio = |v: f32| (text.max(v) + 0.05) / (text.min(v) + 0.05);
    let at = |part: f32| under[((under.len() - 1) as f32 * part) as usize];
    ratio(at(0.05)).min(ratio(at(0.95)))
}

fn wide(text: &str, size: f32, font: iced::Font) -> f32 {
    measure(text, font, size, f32::MAX).width
}

/// The texts of the home: the name, the state line or a headline, the ring and
/// the footer, or the steps of the help when nobody answers.
pub fn home(look: &Look, deck: &Deck, scene: Scene, head: Head, empty: bool) -> Vec<Text> {
    let words = look.on_scene();
    let width = deck.window.width;
    let mut texts: Vec<Text> = Vec::new();
    let name = if empty { MID } else { TITLE };
    texts.push((
        deck.name,
        name,
        wide("Tetrapod", name, look.light(false)),
        words.heading,
        "name",
    ));
    match head {
        Head::Name => texts.push((
            deck.line,
            BODY,
            wide(t("ready_line"), BODY, look.typo.regular),
            words.heading,
            "state",
        )),
        Head::News => {
            let title = if empty {
                t("nobody_title")
            } else {
                "5 fichiers"
            };
            let long = wide(title, HEAD, look.light(false)).min(width - deck.headline.x - 20.0);
            texts.push((deck.headline, HEAD, long, words.heading, "headline"));
            if !empty {
                texts.push((
                    deck.under_headline,
                    BODY,
                    wide("96 Mo", BODY, look.typo.regular),
                    words.heading,
                    "size",
                ));
            }
        }
    }
    if let Some(ring) = deck.ring(scene) {
        let line = t(if scene == Scene::Ramp {
            "ring_later"
        } else {
            "ring_drop"
        });
        let long = wide(line, BODY, look.typo.medium);
        let at = Point::new(ring.x - 6.0 - long / 2.0, ring.y + 0.4);
        texts.push((at, BODY, long, words.heading, "ring"));
    }
    if empty {
        let at = Point::new(deck.left + 28.0, deck.steps);
        texts.push((at, BODY, width - deck.left - 60.0, words.heading, "steps"));
        let report = Point::new(deck.left, deck.footer);
        texts.push((
            report,
            BODY,
            wide(t("report_write"), BODY, look.typo.medium),
            words.lamp_text(),
            "report",
        ));
    } else {
        let band = Point::new(deck.left, deck.footer);
        texts.push((band, BODY, deck.right - deck.left, words.heading, "footer"));
        texts.push((band, BODY, deck.right - deck.left, words.muted, "keys"));
    }
    texts
}

/// The texts of the side panel: the title, the line under it, lines of all
/// kinds down to its foot, and the last line.
pub fn panel(look: &Look, deck: &Deck) -> Vec<Text> {
    let panel = look.panel();
    let area = deck.panel;
    let title = area.y + ASCENT * HEAD;
    let mut texts = vec![
        (
            Point::new(area.x, title),
            HEAD,
            wide("PC portable", HEAD, look.light(false)),
            panel.heading,
            "title",
        ),
        (
            Point::new(area.x, title + 30.0),
            MID,
            wide("veut vous envoyer 18 fichiers", MID, look.typo.regular).min(area.width),
            panel.heading,
            "under the title",
        ),
        (
            Point::new(area.x, deck.panel_last),
            BODY,
            area.width,
            panel.muted,
            "last line",
        ),
    ];
    let mut line = title + 78.0;
    while line < deck.panel_foot - 20.0 {
        texts.push((
            Point::new(area.x, line),
            BODY,
            area.width,
            panel.text,
            "a line",
        ));
        texts.push((
            Point::new(area.x, line),
            BODY,
            area.width,
            panel.muted,
            "a quiet line",
        ));
        texts.push((
            Point::new(area.x + area.width - 70.0, line),
            BODY,
            70.0,
            panel.lamp_text(),
            "a link",
        ));
        line += 34.0;
    }
    texts
}

/// The headline of the journey and of the waiting view, with the line under
/// it.
fn headline(look: &Look, deck: &Deck, texts: &mut Vec<Text>) {
    let words = look.on_scene();
    texts.push((
        deck.headline,
        HEAD,
        wide("C’est arrivé", HEAD, look.light(false)),
        words.heading,
        "headline",
    ));
    texts.push((
        deck.under_headline,
        BODY,
        wide("2 appareils, 1,3 Go", BODY, look.typo.regular),
        words.heading,
        "under the headline",
    ));
}

/// The texts of the journey, for its first `columns` transfers: the figure,
/// the speed, the time left, what travels, then the last line.
pub fn journey(look: &Look, deck: &Deck, columns: usize) -> Vec<Text> {
    let words = look.on_scene();
    let places = crate::screens::journey::Places::new(deck);
    let mut texts = Vec::new();
    headline(look, deck, &mut texts);
    for (index, (left, right)) in places.columns.into_iter().enumerate().take(columns) {
        let figure = if index == 0 { BIG } else { HEAD };
        texts.push((
            Point::new(left, places.figure),
            figure,
            wide("62", figure, look.light(true)),
            words.heading,
            "figure",
        ));
        let speed = wide("12 Mo/s", MID, look.typo.regular);
        texts.push((
            Point::new(right - speed, places.speed),
            MID,
            speed,
            words.heading,
            "speed",
        ));
        let soon = wide("encore 1 min", BODY, look.typo.regular);
        texts.push((
            Point::new(right - soon, places.figure),
            BODY,
            soon,
            words.muted,
            "time left",
        ));
        texts.push((
            Point::new(left, places.line),
            BODY,
            (right - left) * 0.7,
            words.heading,
            "files",
        ));
    }
    texts.push((
        Point::new(deck.left, places.last),
        BODY,
        (deck.right - deck.left) * 0.5,
        words.muted,
        "then",
    ));
    let leave = wide("Envoyer autre chose", BODY, look.typo.medium);
    texts.push((
        Point::new(deck.right - leave, places.last),
        BODY,
        leave,
        words.heading,
        "send something else",
    ));
    texts
}

/// The texts of the waiting view: the headline and the bottom line.
pub fn waiting(look: &Look, deck: &Deck) -> Vec<Text> {
    let words = look.on_scene();
    let mut texts = Vec::new();
    headline(look, deck, &mut texts);
    texts.push((
        Point::new(deck.left, deck.footer),
        BODY,
        deck.right - deck.left,
        words.heading,
        "bottom line",
    ));
    texts
}

/// The texts of `texts` under `floor` over `ground`, with what they are.
pub fn below(ground: &Under, texts: &[Text], floor: f32) -> Vec<(f32, &'static str)> {
    texts
        .iter()
        .map(|(at, size, long, color, what)| (contrast(ground, *at, *size, *long, *color), *what))
        .filter(|(ratio, _)| *ratio < floor)
        .collect()
}
