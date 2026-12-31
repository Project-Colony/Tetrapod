//! The colours and the sizes of one frame, worked out from the active palette,
//! the text size and the size of the window.

use colony_ui::theme::{
    ColorExt, ThemePalette, active_palette, contrast_on, contrast_ratio, effective_accent,
    is_high_contrast,
};
use colony_ui::{Typography, is_dyslexia_font};
use iced::{Color, Size};

/// The window the sizes below are written for.
pub const DRAWN_FOR: Size = Size::new(1160.0, 560.0);
/// How much a larger window enlarges the texts. The radar has no limit.
const LARGEST_TEXT: f32 = 1.5;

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
}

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
        let accent = effective_accent();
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
            body: apart(palette.bg_selected, 0.13),
            line: if strong {
                palette.text_muted
            } else {
                apart(palette.border_subtle, 0.2)
            },
            accent,
            ..Self::texts(&palette, ground, typo, strong)
        }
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

    /// The ring around the control that the keyboard is on.
    pub fn ring(&self) -> Color {
        if contrast_ratio(self.heading, self.ground) >= 3.0 {
            self.heading
        } else {
            contrast_on(self.ground)
        }
    }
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
