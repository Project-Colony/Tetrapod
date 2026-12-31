//! The sign of the program, a body with four legs, drawn for the bar and for
//! the window in the colour of the theme.

use iced::Color;

/// `side` rows of `side` pixels as (red, green, blue, alpha).
fn pixels(side: u32, color: Color) -> impl Iterator<Item = [u8; 4]> {
    let [r, g, b, _] = color.into_rgba8();
    (0..side * side).map(move |index| {
        let at = |value: u32| (value as f32 + 0.5) / side as f32 * 2.0 - 1.0;
        let distance = distance(at(index % side), at(index / side));
        // One pixel wide, half on each side of the edge.
        let cover = (0.5 - distance * side as f32 / 2.0).clamp(0.0, 1.0);
        [r, g, b, (cover * 255.0).round() as u8]
    })
}

/// How far a point is outside of the sign, negative inside. The sign fills the
/// square from -1 to 1.
fn distance(x: f32, y: f32) -> f32 {
    const HALF: f32 = 0.085;
    let body = (x.hypot(y) - 0.52).abs() - HALF;
    // The four legs are one, seen from its corner of the square.
    let (x, y) = (x.abs(), y.abs());
    let along = (x + y) * std::f32::consts::FRAC_1_SQRT_2;
    let across = (x - y).abs() * std::f32::consts::FRAC_1_SQRT_2;
    let leg = bar(along - 0.76, across, 0.24, HALF);
    let foot = bar(along - 1.0, across, HALF, 0.26);
    body.min(leg).min(foot)
}

/// The distance to a rectangle around the origin.
fn bar(x: f32, y: f32, half_width: f32, half_height: f32) -> f32 {
    let (x, y) = (x.abs() - half_width, y.abs() - half_height);
    x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0)
}

pub fn rgba(side: u32, color: Color) -> Vec<u8> {
    pixels(side, color).flatten().collect()
}

/// As StatusNotifierItem wants it.
#[cfg(any(test, target_os = "linux"))]
pub fn argb(side: u32, color: Color) -> Vec<u8> {
    pixels(side, color)
        .flat_map(|[r, g, b, a]| [a, r, g, b])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_has_a_body_an_empty_middle_and_four_legs() {
        let side = 64;
        let picture = argb(side, Color::from_rgb8(1, 2, 3));
        assert_eq!(picture.len(), (side * side * 4) as usize);
        let alpha = |x: u32, y: u32| picture[((y * side + x) * 4) as usize];
        assert_eq!(alpha(32, 32), 0, "the middle is empty");
        assert_eq!(alpha(32, 32 - 17), 255, "the body");
        assert_eq!(alpha(32, 1), 0, "nothing above it");
        for (x, y) in [(9, 9), (54, 9), (9, 54), (54, 54)] {
            assert_eq!(alpha(x, y), 255, "a leg at {x}, {y}");
        }
        assert_eq!(picture[1..4], [1, 2, 3]);
    }
}
