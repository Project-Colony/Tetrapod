//! Every still painted at the size of the approved pictures, 1100 by 720 points,
//! at one and at 1.5 pixels per point (the scale of the mockups), in both
//! lights. With TETRAPOD_SCENE_STILLS set to a folder that exists, the pictures
//! are written there to be looked at beside the mockups.

use std::path::{Path, PathBuf};

use tetrapod_scene::{Light, Mode, Picture, Placed, Places, Scene, Tint, paint, place};

/// Ground colours of two palettes of colony-ui: kaya for the evening, enya for
/// the morning.
/// Each is also the colour its still is tinted toward.
const KAYA_GROUND: [u8; 3] = [0x1a, 0x16, 0x22];
const ENYA_GROUND: [u8; 3] = [0xee, 0xf0, 0xf3];

fn write(dir: &Path, name: &str, width: u32, height: u32, rgba: &[u8]) {
    let file = std::fs::File::create(dir.join(name)).unwrap();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(rgba)
        .unwrap();
}

#[test]
fn every_still_fills_the_window_of_the_mockups() {
    let dir = std::env::var_os("TETRAPOD_SCENE_STILLS").map(PathBuf::from);
    let places = Places::get();
    for (light, mode, ground) in [
        (Light::Soir, Mode::Kaya, KAYA_GROUND),
        (Light::Matin, Mode::Light, ENYA_GROUND),
    ] {
        assert_eq!(mode.light(), light);
        for scene in Scene::ALL {
            let still = Picture::still(scene, light).unwrap();
            let placed = place(places.frame(scene), (1100.0, 720.0), places.design_room());
            let Placed::Picture(rect) = placed else {
                panic!("{scene:?}: {placed:?}");
            };
            for (scale, suffix) in [(1.0, ""), (1.5, "@1.5")] {
                let (width, height) = ((1100.0 * scale) as u32, (720.0 * scale) as u32);
                let out = paint(
                    &still,
                    width,
                    height,
                    Placed::Picture(rect.scaled(scale)),
                    Tint::new(mode, ground),
                    ground,
                );
                assert_eq!(out.len(), (width * height * 4) as usize);
                // The top of the window is the picture, its bottom the ground colour.
                let top = &out[..4];
                let bottom = &out[out.len() - 4..];
                assert_eq!(
                    bottom,
                    &[ground[0], ground[1], ground[2], 255],
                    "{light:?} {scene:?}"
                );
                assert!(top[..3] != ground[..], "{light:?} {scene:?}");
                if let Some(dir) = &dir {
                    let name = format!("{}-{}{suffix}.png", light.folder(), scene.key());
                    write(dir, &name, width, height, &out);
                }
            }
        }
    }
}
