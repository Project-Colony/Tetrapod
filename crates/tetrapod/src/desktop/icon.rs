//! The icon of the program, for its window, its notifications and its entry in the
//! session; `build.rs` gives it to the Windows program. And its sign for the bar, a
//! body with four legs in the colour of the theme: the icon is too fine there.

#[cfg(any(test, target_os = "linux"))]
use iced::Color;
use iced::window;
use std::path::{Path, PathBuf};

/// The name of the entry that Colony writes in the menu of the desktop. On Wayland a
/// window brings no icon: the desktop takes the one of the entry of this name.
#[cfg(target_os = "linux")]
pub const DESKTOP_ENTRY: &str = "colony-tetrapod";

const PNG: &[u8] = include_bytes!("../../../../assets/icons/icon.png");

/// What Windows and X11 show for the window. It opens without one all the same.
pub fn of_the_window() -> Option<window::Icon> {
    let mut image = png::Decoder::new(std::io::Cursor::new(PNG))
        .read_info()
        .ok()?;
    let mut pixels = vec![0; image.output_buffer_size()?];
    let size = image.next_frame(&mut pixels).ok()?;
    window::icon::from_rgba(pixels, size.width, size.height).ok()
}

/// The icon as a file in the data folder, for what reads it from there. `None` when
/// it cannot be written.
pub fn file() -> Option<PathBuf> {
    let folder = colony_ui::paths::data_dir(crate::NAME).ok()?;
    written_in(&folder)
}

fn written_in(folder: &Path) -> Option<PathBuf> {
    let path = folder.join("icon.png");
    if std::fs::read(&path).is_ok_and(|old| old == PNG) {
        return Some(path);
    }
    match std::fs::write(&path, PNG) {
        Ok(()) => Some(path),
        Err(error) => {
            tracing::warn!("cannot write the icon: {error}");
            None
        }
    }
}

/// `side` rows of `side` pixels as (red, green, blue, alpha).
#[cfg(any(test, target_os = "linux"))]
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
#[cfg(any(test, target_os = "linux"))]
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
#[cfg(any(test, target_os = "linux"))]
fn bar(x: f32, y: f32, half_width: f32, half_height: f32) -> f32 {
    let (x, y) = (x.abs() - half_width, y.abs() - half_height);
    x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0)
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

    /// The file has to be one that [`of_the_window`] can read, with four colours of 8
    /// bits.
    #[test]
    fn the_window_has_the_icon_of_the_program() {
        let (pixels, size) = of_the_window().unwrap().into_raw();
        assert_eq!((size.width, size.height), (512, 512));
        let opacity = |x: u32, y: u32| pixels[((y * size.width + x) * 4 + 3) as usize];
        assert_eq!(opacity(0, 0), 0, "nothing in the corner");
        assert_eq!(opacity(256, 256), 255);
    }

    #[test]
    fn the_file_of_the_icon_is_the_one_of_this_version() {
        let folder = tempfile::tempdir().unwrap();
        for _ in 0..2 {
            let path = written_in(folder.path()).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), PNG);
            std::fs::write(&path, "an older one").unwrap();
        }
        assert_eq!(written_in(&folder.path().join("none")), None);
    }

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
