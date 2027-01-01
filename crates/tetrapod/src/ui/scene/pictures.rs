//! The pictures of the scene, read for the graphics card: colours multiplied
//! by their transparency, each with its smaller copies (mipmaps) so that a
//! picture drawn small does not shimmer. Reading them takes a few hundred
//! milliseconds, so it happens on another thread while the still is shown.

use std::sync::Arc;
use tetrapod_scene::{Light, Picture};

/// One picture and its smaller copies, the whole one first. RGBA, colours
/// multiplied by transparency.
#[derive(Debug, Clone, PartialEq)]
pub struct Mips {
    pub width: u32,
    pub height: u32,
    pub levels: Vec<Vec<u8>>,
}

impl Mips {
    /// From pixels with straight transparency.
    pub fn new(width: u32, height: u32, mut rgba: Vec<u8>) -> Mips {
        for px in rgba.as_chunks_mut::<4>().0 {
            let a = u16::from(px[3]);
            if a < 255 {
                for c in &mut px[..3] {
                    // Rounded, as the graphics card would.
                    *c = ((u16::from(*c) * a + 127) / 255) as u8;
                }
            }
        }
        let mut levels = vec![rgba];
        let (mut w, mut h) = (width as usize, height as usize);
        while w > 1 || h > 1 {
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let last = levels.last().map_or(&[][..], Vec::as_slice);
            let mut next = vec![0u8; nw * nh * 4];
            for y in 0..nh {
                for x in 0..nw {
                    for c in 0..4 {
                        let mut sum = 0u32;
                        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                            let (sx, sy) = ((2 * x + dx).min(w - 1), (2 * y + dy).min(h - 1));
                            sum += u32::from(last[(sy * w + sx) * 4 + c]);
                        }
                        next[(y * nw + x) * 4 + c] = ((sum + 2) / 4) as u8;
                    }
                }
            }
            levels.push(next);
            (w, h) = (nw, nh);
        }
        Mips {
            width,
            height,
            levels,
        }
    }

    /// Pixels taken as they are, one size only: the noise, whose four
    /// channels are four noises and not a colour.
    pub fn raw(width: u32, height: u32, rgba: Vec<u8>) -> Mips {
        Mips {
            width,
            height,
            levels: vec![rgba],
        }
    }

    /// Bytes it takes.
    pub fn bytes(&self) -> usize {
        self.levels.iter().map(Vec::len).sum()
    }
}

/// The pictures read for one light.
#[derive(Debug, Default, Clone)]
pub struct Pictures {
    pub light: Option<Light>,
    pub named: Vec<(&'static str, Arc<Mips>)>,
}

impl Pictures {
    pub fn get(&self, name: &str) -> Option<&Arc<Mips>> {
        self.named
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, mips)| mips)
    }

    pub fn has(&self, light: Light, names: &[&'static str]) -> bool {
        self.light == Some(light) && names.iter().all(|name| self.get(name).is_some())
    }

    /// The same, with `more` and without what is not `wanted` any more.
    pub fn with(
        &self,
        light: Light,
        more: Vec<(&'static str, Arc<Mips>)>,
        wanted: &[&'static str],
    ) -> Pictures {
        let mut named: Vec<(&'static str, Arc<Mips>)> = if self.light == Some(light) {
            self.named
                .iter()
                .filter(|(name, _)| wanted.contains(name))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        for (name, mips) in more {
            if wanted.contains(&name) && !named.iter().any(|(known, _)| *known == name) {
                named.push((name, mips));
            }
        }
        Pictures {
            light: Some(light),
            named,
        }
    }
}

/// Reads the pictures of `names` in `light`. Slow: not on the window's thread.
pub fn read(
    light: Light,
    names: &[&'static str],
) -> Result<Vec<(&'static str, Arc<Mips>)>, tetrapod_scene::Error> {
    names
        .iter()
        .map(|name| {
            let bytes = tetrapod_scene::assets::get(light, name)
                .ok_or_else(|| tetrapod_scene::Error::Missing((*name).to_owned()))?;
            let picture = Picture::decode(bytes)?;
            Ok((
                *name,
                Arc::new(Mips::new(picture.width, picture.height, picture.rgba)),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_multiplied_by_their_transparency_and_halved_down_to_one_pixel() {
        let rgba = vec![
            200, 100, 50, 255, 200, 100, 50, 0, //
            10, 20, 30, 128, 255, 255, 255, 255, //
            0, 0, 0, 255, 0, 0, 0, 255,
        ];
        let mips = Mips::new(2, 3, rgba);
        assert_eq!(&mips.levels[0][..8], &[200, 100, 50, 255, 0, 0, 0, 0]);
        assert_eq!(&mips.levels[0][8..12], &[5, 10, 15, 128]);
        // 2 x 3, then 1 x 1.
        assert_eq!(mips.levels.len(), 2);
        assert_eq!(mips.levels[1].len(), 4);
        // (255 + 0 + 128 + 255) / 4, rounded.
        assert_eq!(mips.levels[1][3], 160);
    }

    #[test]
    fn a_scene_is_read_in_both_lights() {
        for light in [Light::Soir, Light::Matin] {
            let read = read(light, &["home-ship", "jet"]).unwrap();
            assert_eq!(read.len(), 2);
            let pictures = Pictures::default().with(light, read, &["home-ship", "jet"]);
            assert!(pictures.has(light, &["home-ship", "jet"]));
            let fewer = pictures.with(light, Vec::new(), &["jet"]);
            assert!(fewer.get("home-ship").is_none() && fewer.get("jet").is_some());
            let other = if light == Light::Soir {
                Light::Matin
            } else {
                Light::Soir
            };
            assert!(
                !pictures
                    .with(other, Vec::new(), &["jet"])
                    .has(other, &["jet"])
            );
        }
        assert!(read(Light::Soir, &["nothing"]).is_err());
    }
}
