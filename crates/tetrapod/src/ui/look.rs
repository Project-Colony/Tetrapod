//! The colours and the sizes of one frame, worked out from the active palette,
//! the text size and the size of the window.

use colony_ui::theme::{
    ColorExt, ThemePalette, active_accent, active_palette, contrast_on, contrast_ratio,
    effective_accent, is_high_contrast, resolve,
};
use colony_ui::{Typography, is_dyslexia_font};
use iced::font::Weight;
use iced::{Color, Font, Size};
use tetrapod_scene::{AMBER, Mode};

/// The window the sizes below are written for: the one of the approved design.
pub const DRAWN_FOR: Size = Size::new(1100.0, 720.0);
/// The ink and the quiet words of the approved pictures.
const INK: Color = Color::from_rgb8(0xfb, 0xf3, 0xea);
const SOFT: Color = Color::from_rgb8(0xdc, 0xcf, 0xc6);
/// How much a larger window enlarges the texts.
const LARGEST_TEXT: f32 = 1.5;

/// The light weights of the titles and the big figures, in the Colony font.
pub const LIGHT_FONTS: [&[u8]; 2] = [
    include_bytes!("../../assets/fonts/JetBrainsMonoNerdFont-Light.ttf"),
    include_bytes!("../../assets/fonts/JetBrainsMonoNerdFont-ExtraLight.ttf"),
];

#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub typo: Typography,
    /// How much a large window enlarges the texts. Already in `typo`.
    pub zoom: f32,
    /// High contrast.
    pub strong: bool,

    /// What the texts below are on: the window, or a card.
    pub ground: Color,
    /// The inside of the centre.
    pub surface: Color,
    /// The innermost ring.
    pub disc: Color,
    /// The cards and the inside of the devices.
    pub body: Color,
    pub line: Color,
    /// Names and figures.
    pub heading: Color,
    pub text: Color,
    pub muted: Color,
    /// What cannot be pressed now.
    pub disabled: Color,
    pub accent: Color,
    pub error: Color,
    pub warning: Color,
    pub success: Color,
    /// The lamps of the plates and the marks of the scene: the accent, amber
    /// with kaya as in the approved pictures.
    pub lamp: Color,
    /// The night (or the morning) over the picture, under the texts.
    pub veil: Color,
    /// Which pictures of the scene, and how they are tinted.
    pub mode: Mode,
    /// The buttons are metal plates, as on the scene.
    pub metal: bool,
}

/// The cards were laid out for texts of 12 points; the side panel of the design
/// reads at 15.
pub const PANEL_TEXT: f32 = 1.25;

impl Look {
    pub fn current(window: Size) -> Self {
        let palette = active_palette();
        let strong = is_high_contrast();
        // The window is the darkest colour of a dark theme, the lightest one of
        // a light theme.
        let ground = if palette.bg_primary.is_light() {
            palette.bg_primary
        } else {
            palette.bg_sidebar
        };
        let mode = if palette.bg_primary.is_light() {
            Mode::Light
        } else if is_kaya(&palette) {
            Mode::Kaya
        } else {
            Mode::Dark
        };
        // The approved pictures are amber. A colour the user chose wins.
        let amber = Color::from_rgb8(AMBER[0], AMBER[1], AMBER[2]);
        let accent = match (mode, active_accent()) {
            (Mode::Kaya, None) => amber,
            _ => effective_accent(),
        };
        // Some themes give two of these the same colour, or one that stands out.
        let apart = |color: Color, part: f32| {
            if (1.04..1.9).contains(&contrast_ratio(color, ground)) {
                color
            } else {
                mix(ground, accent, part)
            }
        };
        let mut typo = typography();
        let zoom = (window.width / DRAWN_FOR.width).min(window.height / DRAWN_FOR.height);
        let zoom = zoom.clamp(1.0, LARGEST_TEXT);
        typo.scale *= zoom;

        Self {
            typo,
            zoom,
            strong,
            surface: apart(palette.bg_primary, 0.03),
            disc: apart(palette.bg_card, 0.07),
            // The plates of the approved pictures are gunmetal.
            body: if mode == Mode::Kaya && !strong {
                Color::from_rgb8(0x2a, 0x25, 0x29)
            } else {
                apart(palette.bg_selected, 0.13)
            },
            line: if strong {
                palette.text_muted
            } else {
                apart(palette.border_subtle, 0.2)
            },
            accent,
            lamp: accent,
            // The night of the design is darker than most grounds: a veil of
            // the ground itself would leave a bright sky under light letters.
            veil: if ground.is_light() {
                ground
            } else {
                mix(ground, Color::BLACK, 0.55)
            },
            mode,
            ..Self::texts(&palette, ground, typo, strong)
        }
    }

    /// The colour the sky is darkened with at the top. The design multiplies
    /// the evening sky of kaya by a mauve; laid over, this wine gives the same
    /// colours back (`ui::scene::DUSK_PART`). Other themes darken with their veil.
    pub fn dusk(&self) -> Color {
        if self.mode == Mode::Kaya && !self.strong {
            Color::from_rgb8(0x2e, 0x02, 0x0a)
        } else {
            self.veil
        }
    }

    /// The colour of the veil beside a side panel: the plum of the design with
    /// kaya, the veil elsewhere (`screens::panel::side`).
    pub fn side_veil(&self) -> Color {
        if self.mode == Mode::Kaya && !self.strong {
            Color::from_rgb8(0x23, 0x10, 0x1d)
        } else {
            self.veil
        }
    }

    /// The same for the texts that lie on the scene, under its veils: readable
    /// on a veil a little less dark than its colour, since the picture shows
    /// through.
    pub fn on_scene(self) -> Self {
        self.through(0.14, false)
    }

    /// Texts readable on a veil through which `part` of the picture shows.
    /// `lit`: the colours of links and lamps are measured against that too.
    fn through(self, part: f32, lit: bool) -> Self {
        let through = mix(self.veil, self.heading, part);
        let mut look = self.over(through);
        look.ground = if lit { through } else { self.veil };
        // The names are as light (or as dark) as the ink of the design.
        let end = if self.veil.is_light() {
            Color::BLACK
        } else {
            Color::WHITE
        };
        look.heading = mix(look.heading, end, 0.5);
        look
    }

    /// The same for the side panel, whose words lie on the scene: larger, and
    /// with metal buttons.
    pub fn panel(self) -> Self {
        // Its veil lets more of the picture through than the one of the head.
        let mut look = self.through(0.22, true);
        look.typo.scale *= PANEL_TEXT;
        look.metal = true;
        look
    }

    /// The same for what lies on `fill`: a card, a button.
    pub fn over(self, fill: Color) -> Self {
        let texts = Self::texts(&active_palette(), fill, self.typo, self.strong);
        Self {
            zoom: self.zoom,
            surface: self.surface,
            disc: self.disc,
            body: self.body,
            line: self.line,
            accent: self.accent,
            lamp: self.lamp,
            veil: self.veil,
            mode: self.mode,
            metal: self.metal,
            ..texts
        }
    }

    /// The colours of what lies on the innermost ring, whose own is drawn first.
    pub fn on_disc(self) -> Self {
        Self {
            ground: self.disc,
            ..self
        }
    }

    /// The same colours with texts of another size.
    pub fn with_text(self, typo: Typography) -> Self {
        Self { typo, ..self }
    }

    fn texts(palette: &ThemePalette, ground: Color, typo: Typography, strong: bool) -> Self {
        // Kaya keeps the warm ink of the approved pictures, as it keeps their
        // amber: its own letters are lavender.
        let palette = &if !strong && is_kaya(palette) {
            ThemePalette {
                text_primary: INK,
                text_muted: SOFT,
                text_dim: mix(SOFT, palette.bg_primary, 0.4),
                ..*palette
            }
        } else {
            *palette
        };
        let end = if ground.is_light() {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let heading = readable(mix(palette.text_primary, end, 0.6), ground, end, 7.0);
        let floor = |normal: f32, high: f32| if strong { high } else { normal };
        let shown = |color, normal, high| readable(color, ground, heading, floor(normal, high));
        Self {
            typo,
            zoom: 1.0,
            strong,
            ground,
            surface: ground,
            disc: ground,
            body: ground,
            line: ground,
            heading,
            text: shown(palette.text_primary, 4.5, 7.0),
            muted: shown(palette.text_muted, 4.5, 7.0),
            disabled: shown(palette.text_dim, 3.0, 4.5),
            accent: palette.accent_blue,
            error: shown(palette.error, 4.5, 7.0),
            warning: shown(palette.warning, 4.5, 7.0),
            success: shown(palette.success, 4.5, 7.0),
            lamp: palette.accent_blue,
            veil: ground,
            mode: Mode::Dark,
            metal: false,
        }
    }

    /// The thin font of the titles, `extra` for the big figures. OpenDyslexic
    /// has one weight, which it keeps.
    pub fn light(&self, extra: bool) -> Font {
        if is_dyslexia_font() {
            return self.typo.regular;
        }
        Font {
            weight: if extra {
                Weight::ExtraLight
            } else {
                Weight::Light
            },
            ..self.typo.regular
        }
    }

    /// A length that follows the text: whatever holds words.
    pub fn px(&self, length: f32) -> f32 {
        length * self.typo.scale
    }

    /// The accent as a colour of letters.
    pub fn accent_text(&self) -> Color {
        let floor = if self.strong { 4.5 } else { 3.0 };
        readable(self.accent, self.ground, self.heading, floor)
    }

    /// The colour of the lamps as a colour of letters, as readable as a text.
    pub fn lamp_text(&self) -> Color {
        let floor = if self.strong { 7.0 } else { 4.5 };
        readable(self.lamp, self.ground, self.heading, floor)
    }

    /// The ring around the control that the keyboard is on.
    pub fn ring(&self) -> Color {
        if contrast_ratio(self.heading, self.ground) >= 3.0 {
            self.heading
        } else {
            contrast_on(self.ground)
        }
    }
}

/// Kaya, the theme of the design, in which the scene keeps its amber.
fn is_kaya(palette: &ThemePalette) -> bool {
    let kaya = resolve("stellar_blade", "kaya");
    let kaya = if is_high_contrast() {
        kaya.with_high_contrast()
    } else {
        kaya
    };
    *palette == kaya
}

/// The fonts and the size that the user chose.
pub fn typography() -> Typography {
    let mut typo = Typography::current();
    if is_dyslexia_font() {
        // OpenDyslexic has one weight. Asked for a bold one, the text engine
        // takes another font.
        typo.bold = typo.regular;
        typo.medium = typo.regular;
    }
    typo
}

/// `color` mixed with a part of `other`, from 0 to 1.
pub fn mix(color: Color, other: Color, part: f32) -> Color {
    let blend = |a: f32, b: f32| a + (b - a) * part;
    Color {
        r: blend(color.r, other.r),
        g: blend(color.g, other.g),
        b: blend(color.b, other.b),
        a: blend(color.a, other.a),
    }
}

/// Some palettes have pale secondary colours. They move towards `strong` until
/// their contrast with the background reaches `floor`.
fn readable(color: Color, background: Color, strong: Color, floor: f32) -> Color {
    (0u8..=20)
        .map(|step| mix(color, strong, f32::from(step) / 20.0))
        .find(|color| contrast_ratio(*color, background) >= floor)
        .unwrap_or(strong)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;
    use colony_ui::theme::{THEME_FAMILIES, set_active_theme};

    #[test]
    fn every_theme_stays_readable_on_the_window_and_on_a_card() {
        with_globals(|| {
            for (family, variant) in THEME_FAMILIES
                .iter()
                .flat_map(|family| family.variants.iter().map(move |v| (family.key, v.key)))
            {
                set_active_theme(family, variant);
                let look = Look::current(DRAWN_FOR);
                for (look, place) in [(look, "window"), (look.over(look.body), "card")] {
                    let on = |color| contrast_ratio(color, look.ground);
                    let name = format!("{family} {variant}, {place}");
                    assert!(on(look.heading) >= 4.5, "{name}: names");
                    assert!(on(look.text) >= 4.5, "{name}: texts");
                    assert!(on(look.muted) >= 4.4, "{name}: sentences");
                    assert!(on(look.error) >= 4.4, "{name}: errors");
                    assert!(on(look.disabled) >= 2.9, "{name}: disabled");
                    assert!(on(look.accent_text()) >= 2.9, "{name}: accent");
                }
                let seen = |color| contrast_ratio(color, look.ground) >= 1.03;
                assert!(
                    seen(look.body) && seen(look.disc) && seen(look.line),
                    "{family} {variant}: the shapes are seen"
                );
            }
        });
    }
}
