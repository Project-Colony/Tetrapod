//! Where things lie on each picture: `assets/places.json`, written by
//! `art/cut.py` from the renders.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::Scene;

/// Every place of every scene. Places are shares of the picture, from its upper
/// left corner: 0 to 1 across, 0 to 1 down.
#[derive(Debug, Deserialize)]
pub struct Places {
    /// The window, in points, that the pictures were framed for.
    pub design: [f32; 2],
    /// The room the interface left the ship in that window: left, top, width,
    /// height, in points.
    pub room: [f32; 4],
    scenes: BTreeMap<String, Frame>,
}

/// The picture of one scene.
#[derive(Debug, Deserialize)]
pub struct Frame {
    /// Pixels of the whole render; the still and every layer are cut from it.
    pub size: [u32; 2],
    /// Points of the ship and of the scene: nose, canopy, centre, stern, door,
    /// the four pods (FL, FR, RL, RR) and their nozzles (FL_jet...), the drop
    /// ring (drop_c), the light of the device in flight (light). In the flight,
    /// `ship0.` names the same points on the layer of the ship at heading 0.
    pub anchors: BTreeMap<String, [f32; 2]>,
    /// Boxes, left, top, right, bottom: the ship, the drop ring, the crates.
    pub boxes: BTreeMap<String, [f32; 4]>,
    /// Where each picture of the scene lies, left, top, right, bottom.
    pub layers: BTreeMap<String, [f32; 4]>,
    /// The four corners of each card that waits on the ramp.
    #[serde(default)]
    pub quads: BTreeMap<String, [[f32; 2]; 4]>,
    /// The horizon, the metres across the picture and the sizes of the tiles
    /// that repeat in the flight.
    #[serde(default)]
    pub numbers: BTreeMap<String, f32>,
}

impl Places {
    /// The places shipped with the pictures. A test reads them, so a broken
    /// file never leaves the repository.
    pub fn get() -> &'static Places {
        static PLACES: OnceLock<Places> = OnceLock::new();
        PLACES.get_or_init(|| {
            serde_json::from_str(include_str!("../assets/places.json"))
                .expect("assets/places.json is checked by the tests")
        })
    }

    pub fn frame(&self, scene: Scene) -> &Frame {
        &self.scenes[scene.key()]
    }

    /// The design room as a rectangle.
    pub fn design_room(&self) -> crate::Rect {
        let [x, y, w, h] = self.room;
        crate::Rect { x, y, w, h }
    }
}

impl Frame {
    /// Height over width.
    pub fn aspect(&self) -> f32 {
        self.size[1] as f32 / self.size[0] as f32
    }

    /// The box of the ship.
    pub fn ship(&self) -> [f32; 4] {
        self.boxes["ship"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_has_its_frame_its_ship_and_its_still() {
        let places = Places::get();
        assert_eq!(places.design, [1100.0, 720.0]);
        for scene in Scene::ALL {
            let frame = places.frame(scene);
            assert!(frame.size[0] > 1000 && frame.size[1] > 600, "{scene:?}");
            let [x0, y0, x1, y1] = frame.ship();
            assert!(0.0 <= x0 && x0 < x1 && x1 <= 1.0, "{scene:?}");
            assert!(0.0 <= y0 && y0 < y1 && y1 <= 1.0, "{scene:?}");
            assert_eq!(frame.layers[scene.still()], [0.0, 0.0, 1.0, 1.0]);
            for name in ["nose", "centre", "stern", "FL", "FR", "RL", "RR"] {
                let [x, y] = frame.anchors[name];
                assert!(
                    (-0.2..=1.2).contains(&x) && (-0.2..=1.2).contains(&y),
                    "{scene:?} {name}"
                );
            }
        }
    }

    #[test]
    fn every_layer_of_a_scene_has_its_place() {
        let places = Places::get();
        for scene in Scene::ALL {
            let frame = places.frame(scene);
            for layer in scene.layers() {
                if crate::assets::SHARED.iter().any(|a| a.name == *layer) {
                    continue;
                }
                // The arrival flies over the layers of the flight.
                let place = frame
                    .layers
                    .get(*layer)
                    .or_else(|| places.frame(Scene::Flight).layers.get(*layer));
                let Some([x0, y0, x1, y1]) = place.copied() else {
                    panic!("{scene:?}: {layer} has no place");
                };
                assert!(x0 < x1 && y0 < y1, "{scene:?} {layer}");
            }
        }
    }
}
