use super::*;
use crate::motion::{Play, Story, Told};
use crate::{Mode, place};
use std::time::Duration;

/// The window of the approved pictures at 1.5 pixels a point, each scene
/// filling it.
fn stage(light: Light) -> Stage {
    let places = Places::get();
    let room = places.design_room();
    Stage {
        size: [1650.0, 1080.0],
        scale: 1.5,
        placed: Scene::ALL.map(
            |scene| match place(places.frame(scene), (1100.0, 720.0), room) {
                Placed::Picture(r) => Placed::Picture(r.scaled(1.5)),
                other => other,
            },
        ),
        light,
        tint: Tint::new(Mode::Kaya, [0x14, 0x0d, 0x13]),
        ground: [0.08, 0.05, 0.07],
        lamp: [1.0, 0.70, 0.41],
        photos: [Some(0.75), Some(1.33), None, Some(1.0), Some(0.75)],
        crates: 2,
    }
}

fn at(seconds: f32) -> Duration {
    Duration::from_secs_f32(seconds)
}

fn apply(m: [[f32; 3]; 3], [x, y]: [f32; 2]) -> [f32; 2] {
    let h = [x, y, 1.0];
    let q: [f32; 3] = std::array::from_fn(|i| (0..3).map(|k| m[i][k] * h[k]).sum());
    [q[0] / q[2], q[1] / q[2]]
}

#[test]
fn a_quad_reads_its_picture_from_corner_to_corner_even_in_perspective() {
    let quads = [
        [[0.0, 0.0], [100.0, 0.0], [100.0, 50.0], [0.0, 50.0]],
        [[10.0, 5.0], [90.0, 12.0], [95.0, 70.0], [3.0, 60.0]],
    ];
    for quad in quads {
        let m = to_uv(quad, [0.2, 0.1, 0.8, 0.9]);
        let want = [[0.2, 0.1], [0.8, 0.1], [0.8, 0.9], [0.2, 0.9]];
        for (corner, uv) in quad.iter().zip(want) {
            let got = apply(m, *corner);
            assert!(
                (got[0] - uv[0]).abs() < 1e-4 && (got[1] - uv[1]).abs() < 1e-4,
                "{quad:?}: {corner:?} reads {got:?}, not {uv:?}"
            );
        }
    }
}

/// The lights of the devices over a flight or an arrival lie over their still,
/// as the window draws them over the still without a graphics card.
#[test]
fn at_rest_a_scene_is_its_still_and_nothing_else() {
    for told in [Told::Home, Told::Ramp, Told::Landing, Told::Arrival] {
        let play = Play::new(at(0.0), Story::of(told));
        let frame = play.frame(at(1.0));
        let mut layers = layers(&frame, &stage(Light::Soir));
        layers.retain(|layer| layer.effect != Effect::Glow);
        assert_eq!(layers.len(), 2, "{told:?}: {layers:#?}");
        assert_eq!(layers[0].effect, Effect::Solid);
        assert_eq!(layers[1].texture, Texture::Named(told.scene().still()));
        assert!(layers[1].tinted && layers[1].fade[1] > 0.0);
    }
}

#[test]
fn the_waiting_view_is_its_still_with_its_crates() {
    let play = Play::new(at(0.0), Story::of(Told::Waiting));
    let layers = layers(&play.frame(at(1.0)), &stage(Light::Matin));
    let names = textures(&layers);
    assert_eq!(
        names,
        ["still-waiting", "waiting-crate-1", "waiting-crate-2"]
    );
}

#[test]
fn the_take_off_reads_the_ramp_the_jets_the_dust_then_the_flight() {
    let mut play = Play::new(
        at(0.0),
        Story {
            prints: 3,
            ..Story::of(Told::Asking)
        },
    );
    play.tell(
        at(1.0),
        Story {
            speed: 12.0,
            prints: 3,
            ..Story::of(Told::Flight)
        },
    );
    let stage = stage(Light::Soir);
    let lift = textures(&layers(&play.frame(at(2.2)), &stage));
    for name in [
        "ramp-ground",
        "ramp-closed",
        "ramp-fire",
        "jet",
        "dust-far",
        "dust-near",
    ] {
        assert!(lift.contains(&name), "{name} in {lift:?}");
    }
    let flight = layers(&play.frame(at(4.0)), &stage);
    let names = textures(&flight);
    for name in ["flight-ground", "flight-ship", "flight-shadow", "jet-above"] {
        assert!(names.contains(&name), "{name} in {names:?}");
    }
    assert!(
        !names.iter().any(|name| name.starts_with("ramp")),
        "{names:?}"
    );
    // The light of the device and the beads toward it.
    let glows = flight.iter().filter(|l| l.effect == Effect::Glow).count();
    assert!(glows >= 3 + 2, "{glows}");
    // Every picture it reads is needed by one of the two scenes.
    let mut needed = needs(Scene::Ramp);
    needed.extend(needs(Scene::Flight));
    for name in lift.iter().chain(&names) {
        assert!(needed.contains(name), "{name}");
    }
}

#[test]
fn photos_lie_on_the_prints_and_files_without_a_picture_are_left_to_the_window() {
    let play = Play::new(
        at(0.0),
        Story {
            prints: 5,
            ..Story::of(Told::Ramp)
        },
    );
    let layers = layers(&play.frame(at(1.0)), &stage(Light::Soir));
    let photos: Vec<_> = layers
        .iter()
        .filter_map(|l| match l.texture {
            Texture::Photo(i) => Some(i),
            _ => None,
        })
        .collect();
    assert_eq!(photos, [0, 1, 3, 4]);
}

#[test]
fn two_ships_fly_with_their_own_jets_and_shadows() {
    let play = Play::new(
        at(0.0),
        Story {
            speed: 12.0,
            ships: 2,
            ..Story::of(Told::Flight)
        },
    );
    let layers = layers(&play.frame(at(3.0)), &stage(Light::Soir));
    let count = |name: &'static str| {
        layers
            .iter()
            .filter(|l| l.texture == Texture::Named(name))
            .count()
    };
    assert_eq!(count("flight-ship"), 2);
    assert_eq!(count("flight-shadow"), 2);
    assert_eq!(count("jet-above"), 8);
}

/// In flight the window draws the lights of the devices over its veils: the
/// card draws their beads only. Only the light of the transfer the scene
/// follows comes nearer; the beads of the second ship go up to its still light.
#[test]
fn the_lights_of_a_flight_are_left_to_the_window_with_their_beads() {
    let stage = stage(Light::Soir);
    let story = Story {
        speed: 12.0,
        ships: 2,
        done: 0.9,
        ..Story::of(Told::Flight)
    };
    let play = Play::new(at(0.0), story);
    let frame = play.frame(at(3.0));
    let all = layers(&frame, &stage);
    let glows: Vec<&Layer> = all.iter().filter(|l| l.effect == Effect::Glow).collect();
    let side = |l: &Layer| l.quad[1][0] - l.quad[0][0];
    let middle = |l: &Layer| {
        [
            (l.quad[0][0] + l.quad[2][0]) / 2.0,
            (l.quad[0][1] + l.quad[2][1]) / 2.0,
        ]
    };
    assert!(
        glows.iter().all(|l| side(l) < 80.0),
        "no light spot in flight"
    );
    let Some(p) = stage.picture(Scene::Flight) else {
        panic!("the flight is placed")
    };
    let on = |[x, y]: [f32; 2]| [p.x + x * p.w, p.y + y * p.h];
    let (light, nose) = (on(SECOND_LIGHT.0), on(SECOND_LIGHT.1));
    let still = (light[0] - nose[0]).hypot(light[1] - nose[1]);
    let second: Vec<f32> = glows
        .iter()
        .map(|l| middle(l))
        .filter(|m| m[0] > p.x + 0.6 * p.w)
        .map(|m| (m[0] - nose[0]).hypot(m[1] - nose[1]))
        .collect();
    let farthest = second.iter().copied().fold(0.0, f32::max);
    assert!(
        !second.is_empty() && farthest > 0.7 * still,
        "{farthest} of {still}"
    );
    // The arrival keeps the light over the terrace.
    let arrived = Play::new(at(0.0), Story::of(Told::Arrival));
    let spots = layers(&arrived.frame(at(1.0)), &stage)
        .into_iter()
        .filter(|l| l.effect == Effect::Glow && side(l) > 80.0)
        .count();
    assert!(spots > 0);
}

#[test]
fn every_layer_fits_in_the_uniform_the_shader_reads() {
    let play = Play::new(at(0.0), Story::of(Told::Flight));
    for layer in layers(&play.frame(at(1.0)), &stage(Light::Soir)) {
        let u = layer.uniform();
        assert!(u.iter().all(|v| v.is_finite()), "{layer:?}");
    }
    assert_eq!(std::mem::size_of::<[f32; 40]>(), 160);
    assert_eq!(globals(&stage(Light::Soir), &play.frame(at(1.0))).len(), 16);
}

/// The shader is valid WGSL, so a broken one never waits for a graphics card
/// to be found.
#[test]
fn the_shader_is_valid() {
    let module = naga::front::wgsl::parse_str(SHADER).expect("the shader parses");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("the shader is valid");
}
