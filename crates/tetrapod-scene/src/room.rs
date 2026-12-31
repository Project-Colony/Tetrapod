//! Where a picture goes in a window of any size.
//!
//! At the size the pictures were made for (1100 by 720 points, with the room the
//! interface leaves the ship there), a picture fills the window exactly, as in
//! the approved pictures. Elsewhere:
//!
//! - the picture always covers the width of the window;
//! - the ship keeps its place in the room the interface leaves it. It stays
//!   inside the room sideways when it fits. A ship that has to shrink to fit
//!   moves toward the middle of the room;
//! - the ship takes at most [`SHIP_SHARE`] of the room's width. It is never
//!   drawn larger than at the design size unless covering the width asks for it;
//! - nothing is left above the picture; below it lies the ground colour;
//! - a room lower than [`SKY_BELOW`] shows only the band of the picture above
//!   the ship, enlarged until it fills the room. A room lower than
//!   [`GROUND_BELOW`] shows only the ground colour.

use crate::Frame;

/// A rectangle: left, top, width, height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    /// The part of this rectangle given in shares (left, top, right, bottom).
    pub fn part(&self, share: [f32; 4]) -> Rect {
        Rect {
            x: self.x + share[0] * self.w,
            y: self.y + share[1] * self.h,
            w: (share[2] - share[0]) * self.w,
            h: (share[3] - share[1]) * self.h,
        }
    }

    /// A point given in shares.
    pub fn at(&self, share: [f32; 2]) -> [f32; 2] {
        [self.x + share[0] * self.w, self.y + share[1] * self.h]
    }

    /// Multiplies every length, to go from points to pixels.
    pub fn scaled(&self, k: f32) -> Rect {
        Rect::new(self.x * k, self.y * k, self.w * k, self.h * k)
    }
}

/// What a window shows of a scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placed {
    /// The picture, drawn over this rectangle of the window.
    Picture(Rect),
    /// The room is too low for the ship: the picture is drawn over this
    /// rectangle so that only what lies above the ship shows in the room.
    Sky(Rect),
    /// The room is too low for anything: only the ground colour.
    Ground,
}

impl Placed {
    /// The rectangle of the picture, if any is drawn.
    pub fn rect(&self) -> Option<Rect> {
        match self {
            Placed::Picture(r) | Placed::Sky(r) => Some(*r),
            Placed::Ground => None,
        }
    }
}

/// The largest share of the room's width the ship may take. The approved small
/// window shows the ship over about two thirds of its width.
pub const SHIP_SHARE: f32 = 0.70;

/// Below this height of room, in points, the ship is not drawn.
pub const SKY_BELOW: f32 = 180.0;

/// Below this height of room, in points, no picture is drawn.
pub const GROUND_BELOW: f32 = 96.0;

/// Where the picture of `frame` goes in a window of `window` (width, height) in
/// points, when the interface leaves `room` free for the ship.
pub fn place(frame: &Frame, window: (f32, f32), room: Rect) -> Placed {
    let places = crate::Places::get();
    place_for(frame, window, room, places.design, places.design_room())
}

fn place_for(
    frame: &Frame,
    window: (f32, f32),
    room: Rect,
    design: [f32; 2],
    design_room: Rect,
) -> Placed {
    if room.h < GROUND_BELOW || room.w <= 0.0 || window.0 <= 0.0 {
        return Placed::Ground;
    }
    let width = design[0];
    let height = width * frame.aspect();
    let [sx0, sy0, sx1, sy1] = frame.ship();
    let (cx, cy) = ((sx0 + sx1) / 2.0, (sy0 + sy1) / 2.0);
    // Where the ship's middle sits in the room the pictures were framed for.
    let u = (cx * width - design_room.x) / design_room.w;
    let v = (cy * height - design_room.y) / design_room.h;

    let cover = window.0 / width;
    let fit = (room.w * SHIP_SHARE / ((sx1 - sx0) * width)).min(room.h / ((sy1 - sy0) * height));
    let k = cover.max(fit.min(1.0));
    let (w, h) = (width * k, height * k);

    // A ship that had to shrink to fit its room moves to the room's middle, as
    // in the approved small window; at 80 % of its design size it is there.
    let u = u + (0.5 - u) * ((1.0 - k) / 0.2).clamp(0.0, 1.0);
    let mut x = room.x + u * room.w - cx * w;
    let (left, right) = (x + sx0 * w, x + sx1 * w);
    if right - left <= room.w {
        if left < room.x {
            x += room.x - left;
        } else if right > room.x + room.w {
            x -= right - (room.x + room.w);
        }
    }
    // max then min, not clamp: rounding may put window.0 - w a hair above 0.
    let x = x.max(window.0 - w).min(0.0);

    if room.h < SKY_BELOW {
        // Large enough for the band above the ship to reach the room's lower edge.
        let k = k.max((room.y + room.h) / (sy0 * height));
        let (w, h) = (width * k, height * k);
        let x = ((window.0 - w) / 2.0).min(0.0);
        let y = (room.y + room.h - sy0 * h).min(0.0);
        return Placed::Sky(Rect::new(x, y, w, h));
    }
    let y = (room.y + v * room.h - cy * h).min(0.0);
    Placed::Picture(Rect::new(x, y, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Places, Scene};

    fn design_room() -> Rect {
        Places::get().design_room()
    }

    fn ship_in(frame: &Frame, r: Rect) -> Rect {
        r.part(frame.ship())
    }

    /// The window of the approved pictures: each picture fills it exactly.
    #[test]
    fn at_the_design_size_a_picture_fills_the_window() {
        for scene in Scene::ALL {
            let frame = Places::get().frame(scene);
            let Placed::Picture(r) = place(frame, (1100.0, 720.0), design_room()) else {
                panic!("{scene:?}");
            };
            assert!(r.x.abs() < 0.5 && r.y.abs() < 0.5, "{scene:?} {r:?}");
            assert!((r.w - 1100.0).abs() < 0.5, "{scene:?} {r:?}");
            assert!((r.h - 720.0).abs() < 1.5, "{scene:?} {r:?}");
        }
    }

    /// Every window of the placement table: the picture covers the width. Nothing
    /// is left above it. The ship lies in its room.
    #[test]
    fn the_ship_stays_in_its_room_in_every_window() {
        // window, room the interface leaves (text at 100 %, then at 200 %)
        let windows = [
            ((1160.0, 560.0), Rect::new(0.0, 100.0, 1160.0, 260.0)),
            ((1100.0, 720.0), Rect::new(0.0, 100.0, 1100.0, 420.0)),
            ((1100.0, 720.0), Rect::new(0.0, 150.0, 1100.0, 250.0)),
            ((760.0, 900.0), Rect::new(0.0, 100.0, 760.0, 520.0)),
            ((480.0, 640.0), Rect::new(0.0, 110.0, 480.0, 246.0)),
            ((1920.0, 1080.0), Rect::new(0.0, 110.0, 1920.0, 700.0)),
            ((3440.0, 1440.0), Rect::new(0.0, 110.0, 3440.0, 1000.0)),
            ((3840.0, 2160.0), Rect::new(0.0, 110.0, 3840.0, 1650.0)),
        ];
        for scene in Scene::ALL {
            let frame = Places::get().frame(scene);
            for (window, room) in windows {
                let Placed::Picture(r) = place(frame, window, room) else {
                    panic!("{scene:?} {window:?}");
                };
                assert!(
                    r.x <= 0.01 && r.x + r.w >= window.0 - 0.01,
                    "{scene:?} {window:?} {r:?}"
                );
                assert!(r.y <= 0.01, "{scene:?} {window:?} {r:?}");
                let ship = ship_in(frame, r);
                assert!(
                    ship.x >= room.x - 0.5 && ship.x + ship.w <= room.x + room.w + 0.5,
                    "{scene:?} {window:?} {ship:?}"
                );
                // Covering the width may enlarge the ship past its share, nothing else may.
                assert!(
                    ship.w <= room.w * SHIP_SHARE + 0.5 || (r.w - window.0).abs() < 0.5,
                    "{scene:?} {window:?} {ship:?}"
                );
                let mid = ship.y + ship.h / 2.0;
                assert!(
                    mid > room.y && mid < room.y + room.h,
                    "{scene:?} {window:?} {ship:?}"
                );
            }
        }
    }

    /// The small window centres the ship and gives it two thirds of the width, as
    /// in the approved small window.
    #[test]
    fn a_small_window_centres_the_ship() {
        let frame = Places::get().frame(Scene::Home);
        let room = Rect::new(0.0, 110.0, 480.0, 246.0);
        let Placed::Picture(r) = place(frame, (480.0, 640.0), room) else {
            panic!();
        };
        let ship = ship_in(frame, r);
        assert!((ship.x + ship.w / 2.0 - 240.0).abs() < 2.0, "{ship:?}");
        assert!((ship.w / 480.0 - SHIP_SHARE).abs() < 0.01, "{ship:?}");
    }

    /// Very wide windows: the picture is enlarged to cover the width, so the sky
    /// and the near ground are cut.
    #[test]
    fn a_wide_window_enlarges_the_picture_and_cuts_sky_and_ground() {
        for scene in Scene::ALL {
            let frame = Places::get().frame(scene);
            let room = Rect::new(0.0, 110.0, 3440.0, 1000.0);
            let Placed::Picture(r) = place(frame, (3440.0, 1440.0), room) else {
                panic!();
            };
            assert!((r.w - 3440.0).abs() < 0.5, "{scene:?} {r:?}");
            assert!(r.y < 0.0 && r.y + r.h > 1440.0, "{scene:?} {r:?}");
        }
    }

    /// Large text leaves little room: first only the sky, then nothing.
    #[test]
    fn a_low_room_shows_the_sky_then_the_ground() {
        let frame = Places::get().frame(Scene::Home);
        let sky = place(frame, (1100.0, 720.0), Rect::new(0.0, 200.0, 1100.0, 150.0));
        let Placed::Sky(r) = sky else {
            panic!("{sky:?}")
        };
        let ship = ship_in(frame, r);
        assert!(ship.y >= 200.0 + 150.0 - 0.5, "{ship:?}");
        assert!(r.y <= 0.0 && r.x <= 0.0 && r.x + r.w >= 1100.0, "{r:?}");
        assert_eq!(
            place(frame, (1100.0, 720.0), Rect::new(0.0, 200.0, 1100.0, 90.0)),
            Placed::Ground
        );
    }

    /// The anchors of the ship land where they were in the approved pictures:
    /// tests/mockups.json holds the places the mockup renders wrote.
    #[test]
    fn the_ship_lands_where_the_mockups_put_it() {
        let mockups: serde_json::Value =
            serde_json::from_str(include_str!("../tests/mockups.json")).unwrap();
        let mut seen = 0;
        for scene in Scene::ALL {
            let frame = Places::get().frame(scene);
            let Placed::Picture(r) = place(frame, (1100.0, 720.0), design_room()) else {
                panic!();
            };
            let Some(points) = mockups[scene.key()].as_object() else {
                panic!("{scene:?} missing from tests/mockups.json");
            };
            for (name, want) in points {
                let want = [
                    want[0].as_f64().unwrap() as f32,
                    want[1].as_f64().unwrap() as f32,
                ];
                let got = r.at(frame.anchors[name.as_str()]);
                assert!(
                    (got[0] / 1100.0 - want[0]).abs() <= 0.03,
                    "{scene:?} {name}: {got:?} {want:?}"
                );
                assert!(
                    (got[1] / 720.0 - want[1]).abs() <= 0.03,
                    "{scene:?} {name}: {got:?} {want:?}"
                );
                seen += 1;
            }
        }
        assert!(seen >= 6 * 9, "{seen} anchors compared");
    }
}
