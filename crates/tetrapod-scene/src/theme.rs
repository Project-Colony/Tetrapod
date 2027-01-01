//! Which light a theme takes. How a still is tinted toward its palette.

/// The two hours of the world, rendered apart: a light theme needs a pale sky
/// and pale stone under its dark texts, which no tint of the evening gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Light {
    /// The evening of the approved pictures, for every dark theme.
    Soir,
    /// The morning, for every light theme.
    Matin,
}

impl Light {
    /// The folder of its pictures under `assets/`.
    pub fn folder(self) -> &'static str {
        match self {
            Light::Soir => "soir",
            Light::Matin => "matin",
        }
    }
}

/// What the program tells of its theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Kaya, the default theme: the pictures are shown as they were approved.
    Kaya,
    /// Any other dark variant.
    Dark,
    /// Any light variant.
    Light,
}

impl Mode {
    pub fn light(self) -> Light {
        match self {
            Mode::Kaya | Mode::Dark => Light::Soir,
            Mode::Light => Light::Matin,
        }
    }

    /// How far a still moves toward the colour of the palette: none for kaya,
    /// more for dark themes than for light ones, whose morning is already pale.
    pub fn tint(self) -> f32 {
        match self {
            Mode::Kaya => 0.0,
            Mode::Dark => 0.35,
            Mode::Light => 0.15,
        }
    }
}

/// The amber of the approved pictures. Kaya's own accent is lavender; on this
/// design kaya takes amber for its lamps, links and main button.
pub const AMBER: [u8; 3] = [0xff, 0xb4, 0x69];

/// Moves each colour toward one colour of the palette, keeping its brightness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    colour: [f32; 3],
    amount: f32,
}

impl Tint {
    /// The tint of `mode` toward `colour`, a colour of its palette.
    pub fn new(mode: Mode, colour: [u8; 3]) -> Tint {
        Tint {
            colour: colour.map(|c| f32::from(c) / 255.0),
            amount: mode.tint(),
        }
    }

    /// A tint of `amount` toward `colour` whatever the theme: the red of a
    /// device that took the name of a known one.
    pub fn toward(colour: [u8; 3], amount: f32) -> Tint {
        Tint {
            colour: colour.map(|c| f32::from(c) / 255.0),
            amount: amount.clamp(0.0, 1.0),
        }
    }

    pub fn none() -> Tint {
        Tint {
            colour: [0.0; 3],
            amount: 0.0,
        }
    }

    /// The colour it moves toward, in display values from 0 to 1.
    pub fn colour(&self) -> [f32; 3] {
        self.colour
    }

    /// How far it moves, 0 to 1.
    pub fn amount(&self) -> f32 {
        self.amount
    }

    pub fn is_none(&self) -> bool {
        self.amount <= 0.0
    }

    /// One pixel, in display values from 0 to 1.
    pub fn apply(&self, px: [f32; 3]) -> [f32; 3] {
        if self.is_none() {
            return px;
        }
        let y = luma(px);
        let own = luma(self.colour);
        // A palette colour without brightness has no hue to give: grey then.
        let target = if own > 1e-3 {
            self.colour.map(|c| (c * y / own).min(1.0))
        } else {
            [y; 3]
        };
        [0, 1, 2].map(|i| px[i] + (target[i] - px[i]) * self.amount)
    }
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Share of a still's height where it starts to fade into the ground colour of
/// the palette. It is fully that colour at its lower edge, so nothing ends in a
/// hard line when the window is taller than the picture. At the size the
/// pictures were made for, the fade lies under the plates.
pub const FADE_FROM: f32 = 0.78;

/// How much of the ground colour covers the still at this height, 0 at the top
/// of the picture, 1 at its lower edge and below.
pub fn fade(y: f32) -> f32 {
    let t = ((y - FADE_FROM) / (1.0 - FADE_FROM)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_themes_take_the_evening_and_light_ones_the_morning() {
        assert_eq!(Mode::Kaya.light(), Light::Soir);
        assert_eq!(Mode::Dark.light(), Light::Soir);
        assert_eq!(Mode::Light.light(), Light::Matin);
    }

    #[test]
    fn kaya_is_not_tinted() {
        let tint = Tint::new(Mode::Kaya, [0x12, 0xc0, 0x40]);
        assert!(tint.is_none());
        for px in [
            [0.0, 0.0, 0.0],
            [0.9, 0.3, 0.1],
            [1.0, 1.0, 1.0],
            [0.2, 0.5, 0.7],
        ] {
            assert_eq!(tint.apply(px), px);
        }
    }

    #[test]
    fn a_tint_keeps_the_brightness_and_moves_the_colour() {
        let blue = [0x40, 0x80, 0xff];
        for (mode, amount) in [(Mode::Dark, 0.35), (Mode::Light, 0.15)] {
            let tint = Tint::new(mode, blue);
            let px = [0.8, 0.4, 0.2];
            let out = tint.apply(px);
            assert!((luma(out) - luma(px)).abs() < 0.01, "{mode:?}: {out:?}");
            // Blue rises and red falls, by about the share of the mode.
            assert!(out[2] > px[2] && out[0] < px[0], "{mode:?}: {out:?}");
            let full = Tint {
                colour: tint.colour,
                amount: 1.0,
            }
            .apply(px);
            assert!((out[2] - (px[2] + (full[2] - px[2]) * amount)).abs() < 1e-5);
        }
    }

    #[test]
    fn a_tint_toward_a_colour_is_the_same_in_every_theme() {
        let red = Tint::toward([0xe0, 0x30, 0x30], 0.5);
        assert!(!red.is_none());
        let out = red.apply([0.4, 0.4, 0.4]);
        assert!(out[0] > 0.4 && out[1] < 0.4, "{out:?}");
        assert!(Tint::toward([0xe0, 0x30, 0x30], 0.0).is_none());
    }

    #[test]
    fn a_black_palette_colour_tints_toward_grey() {
        let out = Tint::new(Mode::Dark, [0, 0, 0]).apply([1.0, 0.0, 0.0]);
        assert!(out[1] > 0.0 && out[2] > 0.0 && out[0] < 1.0);
    }

    #[test]
    fn the_fade_starts_at_its_line_and_ends_at_the_edge() {
        assert_eq!(fade(0.0), 0.0);
        assert_eq!(fade(FADE_FROM), 0.0);
        assert!(fade((FADE_FROM + 1.0) / 2.0) > 0.4 && fade((FADE_FROM + 1.0) / 2.0) < 0.6);
        assert_eq!(fade(1.0), 1.0);
        assert_eq!(fade(1.7), 1.0);
    }
}
