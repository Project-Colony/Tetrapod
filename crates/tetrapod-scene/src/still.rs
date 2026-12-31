//! A still drawn on the processor: decoded once, then scaled, tinted and faded
//! into the window's own pixels once per size and theme, so that the window
//! never scales a picture at each redraw.

use std::collections::BTreeMap;
use std::fmt;
use std::io::Cursor;

use crate::{Light, Placed, Scene, Tint, assets, fade};

/// A decoded picture: rows of red, green, blue, alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Why a picture could not be had.
#[derive(Debug)]
pub enum Error {
    /// No picture of that name in that light.
    Missing(String),
    /// The bytes are not a picture this decoder reads.
    Decode(image_webp::DecodingError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Missing(name) => write!(f, "no picture named {name}"),
            Error::Decode(e) => write!(f, "the picture could not be decoded: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<image_webp::DecodingError> for Error {
    fn from(e: image_webp::DecodingError) -> Error {
        Error::Decode(e)
    }
}

/// The largest picture decoded, in pixels: the pictures of the crate are far
/// below it, so anything larger is a mistake and not a reason to take memory.
const LARGEST: u64 = 4096 * 4096;

impl Picture {
    pub fn decode(bytes: &[u8]) -> Result<Picture, Error> {
        let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes))?;
        let (width, height) = decoder.dimensions();
        if u64::from(width) * u64::from(height) > LARGEST {
            return Err(Error::Decode(image_webp::DecodingError::ImageTooLarge));
        }
        let channels = if decoder.has_alpha() { 4 } else { 3 };
        let mut buf = vec![0; width as usize * height as usize * channels];
        decoder.read_image(&mut buf)?;
        let rgba = if channels == 4 {
            buf
        } else {
            buf.as_chunks::<3>()
                .0
                .iter()
                .flat_map(|&[r, g, b]| [r, g, b, 255])
                .collect()
        };
        Ok(Picture {
            width,
            height,
            rgba,
        })
    }

    /// The still of a scene in a light.
    pub fn still(scene: Scene, light: Light) -> Result<Picture, Error> {
        let name = scene.still();
        let bytes = assets::get(light, name).ok_or_else(|| Error::Missing(name.to_owned()))?;
        Picture::decode(bytes)
    }

    fn rgb(&self, x: usize, y: usize) -> [f32; 3] {
        let i = (y * self.width as usize + x) * 4;
        [0, 1, 2].map(|c| f32::from(self.rgba[i + c]) / 255.0)
    }
}

/// Weights of the source pixels for one pixel out: a triangle as wide as one
/// pixel out, or one pixel of the source when the picture is enlarged.
fn weights(centre: f32, scale: f32, len: u32) -> Vec<(usize, f32)> {
    let radius = (1.0 / scale).max(1.0);
    let first = (centre - radius).floor() as i64;
    let last = (centre + radius).ceil() as i64;
    let mut out: Vec<(usize, f32)> = Vec::new();
    for i in first..=last {
        let w = 1.0 - (i as f32 - centre).abs() / radius;
        if w <= 0.0 {
            continue;
        }
        let i = i.clamp(0, i64::from(len) - 1) as usize;
        match out.iter_mut().find(|(j, _)| *j == i) {
            Some((_, v)) => *v += w,
            None => out.push((i, w)),
        }
    }
    let sum: f32 = out.iter().map(|(_, w)| w).sum();
    for (_, w) in &mut out {
        *w /= sum;
    }
    out
}

/// The window's pixels, `width` by `height`, opaque: the picture drawn where
/// `placed` says (in pixels), tinted, faded into `ground` toward its lower edge,
/// and `ground` wherever the picture is not.
pub fn paint(
    picture: &Picture,
    width: u32,
    height: u32,
    placed: Placed,
    tint: Tint,
    ground: [u8; 3],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(width as usize * height as usize * 4);
    let Some(r) = placed.rect().filter(|r| r.w > 0.0 && r.h > 0.0) else {
        for _ in 0..width as usize * height as usize {
            out.extend_from_slice(&[ground[0], ground[1], ground[2], 255]);
        }
        return out;
    };
    let g = ground.map(|c| f32::from(c) / 255.0);
    let (sx, sy) = (r.w / picture.width as f32, r.h / picture.height as f32);
    let columns: Vec<Option<Vec<(usize, f32)>>> = (0..width)
        .map(|x| {
            let at = x as f32 + 0.5 - r.x;
            (0.0..=r.w)
                .contains(&at)
                .then(|| weights(at / sx - 0.5, sx, picture.width))
        })
        .collect();
    // Source rows scaled across, kept while the rows out still need them.
    let mut rows: BTreeMap<usize, Vec<[f32; 3]>> = BTreeMap::new();
    for y in 0..height {
        let share = (y as f32 + 0.5 - r.y) / r.h;
        let cover = fade(share);
        if cover >= 1.0 {
            for _ in 0..width {
                out.extend_from_slice(&[ground[0], ground[1], ground[2], 255]);
            }
            continue;
        }
        let taps = weights(share * picture.height as f32 - 0.5, sy, picture.height);
        let lowest = taps.iter().map(|(i, _)| *i).min().unwrap_or(0);
        rows.retain(|i, _| *i >= lowest);
        for (i, _) in &taps {
            rows.entry(*i).or_insert_with(|| {
                columns
                    .iter()
                    .map(|c| match c {
                        Some(c) => c.iter().fold([0.0; 3], |acc, (x, w)| {
                            let p = picture.rgb(*x, *i);
                            [acc[0] + p[0] * w, acc[1] + p[1] * w, acc[2] + p[2] * w]
                        }),
                        None => g,
                    })
                    .collect()
            });
        }
        for x in 0..width as usize {
            let mut p = [0.0; 3];
            for (i, w) in &taps {
                let q = rows[i][x];
                p = [p[0] + q[0] * w, p[1] + q[1] * w, p[2] + q[2] * w];
            }
            let p = if columns[x].is_some() {
                tint.apply(p)
            } else {
                g
            };
            let p = [0, 1, 2].map(|c| p[c] + (g[c] - p[c]) * cover);
            let [r8, g8, b8] = p.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
            out.extend_from_slice(&[r8, g8, b8, 255]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mode, Places, Rect, place};

    fn bands() -> Picture {
        // 40 by 30: red on top, green in the middle, blue below.
        let mut rgba = Vec::new();
        for y in 0..30 {
            for _ in 0..40 {
                let c = match y / 10 {
                    0 => [200, 20, 20],
                    1 => [20, 200, 20],
                    _ => [20, 20, 200],
                };
                rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        Picture {
            width: 40,
            height: 30,
            rgba,
        }
    }

    fn px(out: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * width + x) * 4) as usize;
        [out[i], out[i + 1], out[i + 2]]
    }

    #[test]
    fn the_still_is_drawn_where_it_is_placed_and_the_ground_below() {
        let ground = [9, 8, 7];
        let out = paint(
            &bands(),
            80,
            100,
            Placed::Picture(Rect::new(0.0, 0.0, 80.0, 60.0)),
            Tint::none(),
            ground,
        );
        assert_eq!(out.len(), 80 * 100 * 4);
        assert_eq!(px(&out, 80, 40, 5), [200, 20, 20]);
        assert_eq!(px(&out, 80, 40, 30), [20, 200, 20]);
        // The fade reaches the ground colour at the picture's lower edge.
        let last = px(&out, 80, 40, 59);
        assert!((0..3).all(|c| last[c].abs_diff(ground[c]) <= 2), "{last:?}");
        for y in 60..100 {
            assert_eq!(px(&out, 80, 3, y), ground);
        }
        // Half way through the fade, half of each.
        let mid = ((crate::FADE_FROM + 1.0) / 2.0 * 60.0) as u32;
        let p = px(&out, 80, 40, mid);
        assert!(p[2] > 60 && p[2] < 150, "{p:?}");
    }

    #[test]
    fn kaya_paints_the_still_as_it_is() {
        let still = bands();
        let placed = Placed::Picture(Rect::new(-3.0, 0.0, 61.0, 45.0));
        let plain = paint(&still, 50, 40, placed, Tint::none(), [0, 0, 0]);
        let kaya = paint(
            &still,
            50,
            40,
            placed,
            Tint::new(Mode::Kaya, [10, 200, 30]),
            [0, 0, 0],
        );
        assert_eq!(plain, kaya);
        let dark = paint(
            &still,
            50,
            40,
            placed,
            Tint::new(Mode::Dark, [10, 200, 30]),
            [0, 0, 0],
        );
        assert_ne!(plain, dark);
    }

    #[test]
    fn no_picture_leaves_only_the_ground() {
        let out = paint(&bands(), 4, 3, Placed::Ground, Tint::none(), [1, 2, 3]);
        assert!(out.chunks(4).all(|p| p == [1, 2, 3, 255]));
    }

    #[test]
    fn a_shrunk_still_averages_its_pixels() {
        // Stripes one pixel wide, drawn at a quarter of their size, give grey.
        let mut rgba = Vec::new();
        for _ in 0..8 {
            for x in 0..64 {
                let v = if x % 2 == 0 { 0 } else { 255 };
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let stripes = Picture {
            width: 64,
            height: 8,
            rgba,
        };
        let out = paint(
            &stripes,
            16,
            2,
            Placed::Picture(Rect::new(0.0, 0.0, 16.0, 8.0)),
            Tint::none(),
            [0, 0, 0],
        );
        let p = px(&out, 16, 8, 0);
        assert!(p[0].abs_diff(128) < 12, "{p:?}");
    }

    #[test]
    fn every_still_decodes_at_the_size_of_its_frame() {
        for light in [Light::Soir, Light::Matin] {
            for scene in Scene::ALL {
                let still = Picture::still(scene, light).unwrap();
                let frame = Places::get().frame(scene);
                let a = still.height as f32 / still.width as f32;
                assert!((a - frame.aspect()).abs() < 0.005, "{light:?} {scene:?}");
                assert!(still.width >= 1600, "{light:?} {scene:?}");
            }
        }
    }

    #[test]
    fn a_still_painted_at_the_design_size_keeps_its_pixels() {
        let still = Picture::still(Scene::Home, Light::Soir).unwrap();
        let frame = Places::get().frame(Scene::Home);
        let placed = place(frame, (1100.0, 720.0), Places::get().design_room());
        let out = paint(&still, 1100, 720, placed, Tint::none(), [0, 0, 0]);
        // A point of the sky, far from the fade, against the still itself.
        let (x, y) = (550, 100);
        let sx = ((x as f32 + 0.5) / 1100.0 * still.width as f32) as usize;
        let sy = ((y as f32 + 0.5) / 720.0 * still.height as f32) as usize;
        let want = still.rgb(sx, sy).map(|c| (c * 255.0) as i32);
        let got = px(&out, 1100, x, y);
        for c in 0..3 {
            assert!((i32::from(got[c]) - want[c]).abs() <= 6, "{got:?} {want:?}");
        }
    }

    #[test]
    fn a_damaged_picture_is_an_error() {
        assert!(matches!(
            Picture::decode(b"RIFF....WEBPVP8 "),
            Err(Error::Decode(_))
        ));
        assert!(Error::Missing("x".into()).to_string().contains('x'));
    }
}
