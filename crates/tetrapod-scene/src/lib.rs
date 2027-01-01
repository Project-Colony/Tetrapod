//! The ship of Tetrapod and its world, as pictures rendered in advance.
//!
//! Each [`Scene`] of the window has a still: the whole picture at rest, drawn
//! when nothing moves, without a graphics card, with reduced motion and in high
//! contrast. Most scenes also have layers cut from the same render, which the
//! graphics card mixes when the scene moves. The pictures exist in two lights:
//! [`Light::Soir`] for dark themes and [`Light::Matin`] for light ones.
//!
//! This crate holds the pictures ([`assets`]), where each layer lies on its
//! picture ([`Places`]), where a picture goes in a window ([`place`]) and the
//! tint and fade of a still drawn on the processor ([`paint`]). It knows nothing
//! of iced. The pictures are made by the scripts in `art/` at the root of the
//! repository.

pub mod assets;
pub mod draw;
pub mod motion;
mod places;
mod room;
mod still;
mod theme;

pub use motion::{Frame, Play, Shown, Story, Told};
pub use places::{Places, View};
pub use room::{GROUND_BELOW, Placed, Rect, SHIP_SHARE, SKY_BELOW, place};
pub use still::{Error, Picture, paint};
pub use theme::{AMBER, FADE_FROM, Light, Mode, Tint, fade};

/// A view of the world, each with its own camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scene {
    /// The ship landed on its plates, nothing to send.
    Home,
    /// Files ready: the ramp is down, the files lie on the ground.
    Ramp,
    /// Parcels that wait for their device, as crates on the ground.
    Waiting,
    /// A device asks to send: its ship hovers over the plates.
    Landing,
    /// Files on their way: the ship seen from above, over the tidal flat.
    Flight,
    /// Every byte has left: the ship over the terrace of the device.
    Arrival,
}

impl Scene {
    pub const ALL: [Scene; 6] = [
        Scene::Home,
        Scene::Ramp,
        Scene::Waiting,
        Scene::Landing,
        Scene::Flight,
        Scene::Arrival,
    ];

    /// The name of the scene in `places.json`.
    pub fn key(self) -> &'static str {
        match self {
            Scene::Home => "home",
            Scene::Ramp => "ramp",
            Scene::Waiting => "waiting",
            Scene::Landing => "landing",
            Scene::Flight => "flight",
            Scene::Arrival => "arrival",
        }
    }

    /// The picture of the scene at rest.
    pub fn still(self) -> &'static str {
        match self {
            Scene::Home => "still-home",
            Scene::Ramp => "still-ramp",
            Scene::Waiting => "still-waiting",
            Scene::Landing => "still-landing",
            Scene::Flight => "still-flight",
            Scene::Arrival => "still-arrival",
        }
    }

    /// The layers on the graphics card while the scene rests. The waiting view
    /// is its still with one or two crates on it.
    pub fn layers(self) -> &'static [&'static str] {
        match self {
            Scene::Home => &[
                "home-ground",
                "home-lamps",
                "home-clear",
                "home-ship",
                "home-steam",
            ],
            Scene::Ramp => &[
                "ramp-ground",
                "ramp-lamps",
                "ramp-clear",
                "ramp-ship",
                "ramp-prints",
                "ramp-steam",
            ],
            Scene::Waiting => &["still-waiting", "waiting-crate-1", "waiting-crate-2"],
            Scene::Landing => &[
                "landing-ground",
                "landing-lamps",
                "landing-clear",
                "landing-ship-fire",
                "landing-steam",
                "jet",
            ],
            Scene::Flight => &[
                "flight-ground",
                "flight-creek",
                "flight-ship",
                "flight-shadow",
                "jet-above",
            ],
            Scene::Arrival => &[
                "flight-ground",
                "flight-creek",
                "flight-ship",
                "flight-shadow",
                "flight-terrace",
                "jet-above",
            ],
        }
    }
}

/// The changes of scene, with what each one needs on the graphics card on top
/// of the two scenes it joins. The take-off from the ramp lights the engines of
/// the ship with its ramp closed, then the dust closes the picture.
pub const CHANGES: &[(Scene, Scene, &[&str])] = &[
    (Scene::Home, Scene::Ramp, &[]),
    (Scene::Ramp, Scene::Home, &[]),
    (
        Scene::Ramp,
        Scene::Flight,
        &["ramp-closed", "ramp-fire", "jet", "dust-near", "dust-far"],
    ),
    (Scene::Flight, Scene::Arrival, &[]),
    (Scene::Arrival, Scene::Home, &[]),
    (
        Scene::Flight,
        Scene::Ramp,
        &["ramp-fire", "jet", "dust-near", "dust-far"],
    ),
    (Scene::Flight, Scene::Home, &[]),
    (Scene::Home, Scene::Landing, &["landing-ship"]),
    (Scene::Landing, Scene::Home, &["landing-ship"]),
    (Scene::Home, Scene::Waiting, &[]),
    (Scene::Waiting, Scene::Home, &[]),
    (Scene::Waiting, Scene::Ramp, &[]),
];

/// Bytes a layer takes once decoded on the graphics card. The shadow from above
/// is kept as one channel, the dust as grey and coverage.
pub fn channels(layer: &str) -> usize {
    match layer {
        "flight-shadow" => 1,
        "dust-near" | "dust-far" => 2,
        _ => 4,
    }
}
