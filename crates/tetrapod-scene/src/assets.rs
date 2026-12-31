//! The pictures, built into the program. Each light has the same names.

use crate::Light;

/// One picture: WebP, transparent unless it is a ground, a shade, a still or a
/// jet.
pub struct Asset {
    pub name: &'static str,
    pub bytes: &'static [u8],
}

macro_rules! light {
    ($folder:literal: $($name:literal),* $(,)?) => {
        &[$(Asset { name: $name, bytes: include_bytes!(concat!("../assets/", $folder, "/", $name, ".webp")) }),*]
    };
}

macro_rules! names {
    ($($name:literal),* $(,)?) => {
        /// The pictures of the evening.
        pub static SOIR: &[Asset] = light!("soir": $($name),*);
        /// The same pictures in the morning.
        pub static MATIN: &[Asset] = light!("matin": $($name),*);
    };
}

names!(
    "still-home",
    "home-ground",
    "home-lamps",
    "home-clear",
    "home-ship",
    "home-steam",
    "still-ramp",
    "ramp-ground",
    "ramp-lamps",
    "ramp-clear",
    "ramp-ship",
    "ramp-closed",
    "ramp-fire",
    "ramp-prints",
    "ramp-steam",
    "still-waiting",
    "waiting-crate-1",
    "waiting-crate-2",
    "still-landing",
    "landing-ground",
    "landing-lamps",
    "landing-clear",
    "landing-ship",
    "landing-ship-fire",
    "landing-steam",
    "still-flight",
    "flight-ground",
    "flight-creek",
    "flight-ship",
    "flight-shadow",
    "still-arrival",
    "flight-terrace",
);

/// The pictures that look the same in both lights: the jets, drawn as light,
/// and the dust, which takes its colour when it is drawn.
pub static SHARED: &[Asset] = &[
    Asset {
        name: "jet",
        bytes: include_bytes!("../assets/jet.webp"),
    },
    Asset {
        name: "jet-above",
        bytes: include_bytes!("../assets/jet-above.webp"),
    },
    Asset {
        name: "dust-near",
        bytes: include_bytes!("../assets/dust-near.webp"),
    },
    Asset {
        name: "dust-far",
        bytes: include_bytes!("../assets/dust-far.webp"),
    },
];

/// The pictures of one light.
pub fn of(light: Light) -> &'static [Asset] {
    match light {
        Light::Soir => SOIR,
        Light::Matin => MATIN,
    }
}

/// A picture by name, in this light or among the shared ones.
pub fn get(light: Light, name: &str) -> Option<&'static [u8]> {
    of(light)
        .iter()
        .chain(SHARED)
        .find(|a| a.name == name)
        .map(|a| a.bytes)
}

/// Width and height of a picture, read from its header only.
pub fn size(bytes: &[u8]) -> Result<(u32, u32), image_webp::DecodingError> {
    Ok(image_webp::WebPDecoder::new(std::io::Cursor::new(bytes))?.dimensions())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CHANGES, Places, Scene, channels};
    use std::collections::BTreeSet;

    const MB: usize = 1_000_000;

    fn memory(light: Light, layers: &BTreeSet<&str>) -> usize {
        layers
            .iter()
            .map(|name| {
                let bytes = get(light, name).unwrap_or_else(|| panic!("no picture {name}"));
                let (w, h) = size(bytes).unwrap();
                w as usize * h as usize * channels(name)
            })
            .sum()
    }

    #[test]
    fn all_pictures_weigh_less_than_8_mb() {
        let total: usize = SOIR
            .iter()
            .chain(MATIN)
            .chain(SHARED)
            .map(|a| a.bytes.len())
            .sum();
        assert!(total < 8 * MB, "{:.2} MB", total as f64 / MB as f64);
    }

    #[test]
    fn every_picture_is_a_webp_and_both_lights_match() {
        assert_eq!(SOIR.len(), MATIN.len());
        for (soir, matin) in SOIR.iter().zip(MATIN) {
            assert_eq!(soir.name, matin.name);
            let a = size(soir.bytes).unwrap();
            let b = size(matin.bytes).unwrap();
            assert!(a.0 > 0 && a.1 > 0, "{}", soir.name);
            // The two lights come from the same cameras; crops may differ.
            assert!(
                a.0.abs_diff(b.0) * 2 <= a.0.max(b.0),
                "{}: {a:?} {b:?}",
                soir.name
            );
        }
        for a in SHARED {
            size(a.bytes).unwrap();
        }
    }

    #[test]
    fn a_scene_at_rest_holds_less_than_45_mb() {
        for light in [Light::Soir, Light::Matin] {
            for scene in Scene::ALL {
                let layers = scene.layers().iter().copied().collect();
                let used = memory(light, &layers);
                assert!(
                    used < 45 * MB,
                    "{light:?} {scene:?}: {:.1} MB",
                    used as f64 / MB as f64
                );
            }
        }
    }

    #[test]
    fn a_change_of_scene_holds_less_than_80_mb() {
        for light in [Light::Soir, Light::Matin] {
            for (from, to, more) in CHANGES {
                let layers: BTreeSet<&str> = from
                    .layers()
                    .iter()
                    .chain(to.layers())
                    .chain(more.iter())
                    .copied()
                    .collect();
                let used = memory(light, &layers);
                assert!(
                    used < 80 * MB,
                    "{light:?} {from:?} to {to:?}: {:.1} MB",
                    used as f64 / MB as f64
                );
            }
        }
    }

    #[test]
    fn every_picture_has_a_place_or_is_shared() {
        let places = Places::get();
        for asset in SOIR {
            let found = Scene::ALL
                .iter()
                .any(|s| places.frame(*s).layers.contains_key(asset.name));
            assert!(found, "{} has no place", asset.name);
        }
    }
}
