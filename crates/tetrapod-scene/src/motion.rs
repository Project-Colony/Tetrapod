//! The scene in time. The program tells what happens ([`Story`]); [`Play`]
//! answers, for any moment, what the scene shows then ([`Frame`]) and when the
//! next picture is needed.
//!
//! `Play` has no clock: every time is given as the time since an origin the
//! program chooses. Each value glides between keys, and a new event starts
//! again from where each value is, never from the start. The times are those
//! of the research note of the scene, section 4; the movements those of its
//! section 5.

use std::time::Duration;

use crate::Scene;

/// What the program tells of itself, as far as the scene is concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Told {
    /// Nothing to send.
    Home,
    /// Files are ready on the ground.
    Ramp,
    /// Parcels that wait for their device.
    Waiting,
    /// A device was pressed: the files are in the hold, the ramp is closed,
    /// the other device is asked.
    Asking,
    /// Files on their way out.
    Flight,
    /// Every byte has left, or the files arrived.
    Arrival,
    /// A device asks to send: its ship hovers.
    Landing,
    /// Files come in: the visiting ship comes down.
    Settling,
}

impl Told {
    /// The picture the scene lies on.
    pub fn scene(self) -> Scene {
        match self {
            Told::Home => Scene::Home,
            Told::Ramp | Told::Asking => Scene::Ramp,
            Told::Waiting => Scene::Waiting,
            Told::Flight => Scene::Flight,
            Told::Arrival => Scene::Arrival,
            Told::Landing | Told::Settling => Scene::Landing,
        }
    }
}

/// What the scene is told, a few times a second at most.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Story {
    pub told: Told,
    /// Share of the bytes that arrived, 0 to 1, of the transfer the scene
    /// follows: the one begun last.
    pub done: f32,
    /// Its speed in MB/s, 0 when none is known.
    pub speed: f32,
    /// Nothing moved for a while.
    pub silent: bool,
    /// Files on the ground of the ramp, at most five are drawn.
    pub prints: u8,
    /// Ships in the air, one or two.
    pub ships: u8,
}

impl Story {
    pub fn of(told: Told) -> Story {
        Story {
            told,
            done: 0.0,
            speed: 0.0,
            silent: false,
            prints: 0,
            ships: 1,
        }
    }
}

/// How far the ground goes by in a second, in points of the window, at `mb`
/// MB/s: 129 at 12 MB/s, 200 at 100 MB/s, at most 240.
pub fn ground_speed(mb: f32) -> f32 {
    (40.0 + 80.0 * (1.0 + mb.max(0.0)).log10()).min(240.0)
}

/// The same as a share: 0 for the slowest ground, 1 for the fastest.
pub fn speed_share(points: f32) -> f32 {
    ((points - 40.0) / 200.0).clamp(0.0, 1.0)
}

/// A change draws up to 60 pictures a second, the rest 30.
pub const CHANGING: Duration = Duration::from_millis(16);
pub const MOVING: Duration = Duration::from_millis(33);

/// How long the vapour drifts after the last touch, then how long it slows.
pub const AWAKE: f32 = 10.0;
pub const SLOWING: f32 = 2.0;

/// Seconds the arrival and the hovering visitor stay alive before the still.
pub const ARRIVED: f32 = 3.0;
pub const HOVER: f32 = 10.0;

/// The times of the take-off, from the moment the files start moving: the
/// engines light, the ship lifts, the dust closes the picture over the end of
/// the lift, stays closed, then opens on the flight.
pub mod takeoff {
    pub const ENGINES: f32 = 0.35;
    pub const LIFT: f32 = 0.65;
    pub const DUST_FROM: f32 = ENGINES + LIFT - 0.20;
    pub const CLOSED: f32 = DUST_FROM + 0.45;
    pub const SWITCH: f32 = CLOSED + 0.05;
    pub const OPENS: f32 = CLOSED + 0.10;
    pub const END: f32 = OPENS + 0.55;
}

/// How far a point of a scene lies under the dust for the scene to change
/// there unseen.
const SHUT: f32 = 0.999;

const EPSILON: f32 = 1e-4;

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The integral of `ease` from 0 to `x`.
fn eased_area(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * x - x * x * x * x / 2.0
}

/// A value through time: keys (seconds, value), eased between them. Two keys at
/// the same time make a jump, used only under closed dust.
#[derive(Clone, Debug, PartialEq)]
struct Curve {
    keys: Vec<(f32, f32)>,
}

impl Curve {
    fn hold(value: f32) -> Curve {
        Curve {
            keys: vec![(0.0, value)],
        }
    }

    fn at(&self, t: f32) -> f32 {
        let keys = &self.keys;
        if t < keys[0].0 {
            return keys[0].1;
        }
        let mut value = keys[0].1;
        for pair in keys.windows(2) {
            let ((t0, v0), (t1, v1)) = (pair[0], pair[1]);
            if t < t1 {
                let x = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
                return v0 + (v1 - v0) * ease(x);
            }
            value = v1;
        }
        value
    }

    /// Goes from where it is at `t` through `keys`, given as (seconds from
    /// `t`, value).
    fn go(&mut self, t: f32, keys: &[(f32, f32)]) {
        let now = self.at(t);
        self.keys = vec![(t, now)];
        for (dt, value) in keys {
            self.keys.push((t + dt.max(0.0), *value));
        }
    }

    /// To `value` in `seconds`, starting `after` seconds from `t`.
    fn glide(&mut self, t: f32, value: f32, seconds: f32, after: f32) {
        let now = self.at(t + after);
        let mut keys = vec![(after, now), (after + seconds, value)];
        if after <= 0.0 {
            keys.remove(0);
        }
        self.go(t, &keys);
    }

    /// Jumps to `value` at the time `at`, after what was planned until then.
    fn jump(&mut self, at: f32, value: f32) {
        let before = self.at(at);
        self.keys.retain(|(time, _)| *time <= at);
        if self.keys.is_empty() {
            self.keys.push((at, before));
        }
        self.keys.push((at, before));
        self.keys.push((at, value));
    }

    fn target(&self) -> f32 {
        self.keys[self.keys.len() - 1].1
    }

    /// Whether it still changes after `t`.
    fn changing(&self, t: f32) -> bool {
        self.keys
            .windows(2)
            .any(|pair| pair[1].0 > t && (pair[1].1 - pair[0].1).abs() > EPSILON)
    }

    /// The area under the curve from `from` to `to`.
    fn area(&self, from: f32, to: f32) -> f32 {
        if to <= from {
            return 0.0;
        }
        let keys = &self.keys;
        let mut sum = 0.0;
        // Before the first key.
        let first = keys[0].0;
        if from < first {
            sum += keys[0].1 * (to.min(first) - from);
        }
        for pair in keys.windows(2) {
            let ((t0, v0), (t1, v1)) = (pair[0], pair[1]);
            let (a, b) = (from.max(t0), to.min(t1));
            if b <= a || t1 <= t0 {
                continue;
            }
            let length = t1 - t0;
            let (xa, xb) = ((a - t0) / length, (b - t0) / length);
            sum += v0 * (b - a) + (v1 - v0) * length * (eased_area(xb) - eased_area(xa));
        }
        let last = keys[keys.len() - 1];
        if to > last.0 {
            sum += last.1 * (to - from.max(last.0));
        }
        sum
    }
}

fn seconds(time: Duration) -> f32 {
    time.as_secs_f32()
}

/// What the scene shows at one moment, and when it needs the next picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// Seconds since the origin, for what moves with the clock only.
    pub time: f32,
    /// The scenes that show, the one drawn first first, with their weight in
    /// a dissolve (which sums to 1) and how much of them is drawn from their
    /// layers rather than from their still.
    pub shown: Vec<Shown>,
    /// How much both pictures of a dissolve are enlarged, 0 to 1 for 3 %.
    pub grow: f32,
    /// How much the vapour drifts, 0 at rest.
    pub steam: f32,
    /// Vapour thrown up by the jets, over the usual.
    pub puff: f32,
    /// The ramp of the landed ship: 0 down, 1 closed.
    pub ramp: f32,
    /// Its engines: 0 off, 1 lit.
    pub fire: f32,
    /// How high it rose, 1 for out of sight.
    pub lift: f32,
    /// The dust of the take-off: 0 none, 1 the picture is closed.
    pub dust: f32,
    /// Each file on the ground: how far it arrived (0 to 1), and how far it
    /// went up the ramp into the hold (0 to 1).
    pub prints: [(f32, f32); 5],
    /// How many files lie on the ground.
    pub print_count: u8,
    /// Points the ground went by since the flight began.
    pub way: f32,
    /// Points a second it goes by now.
    pub speed: f32,
    /// The jets of the ship in the air: 0 off to 1 full. Their length follows
    /// `speed_share(speed)`.
    pub jets: f32,
    /// How far under its place the ship of the flight is, in shares of the
    /// picture's height, as it comes up out of the dust.
    pub climb: f32,
    /// Points between the nose of the ship and the light of the device, and
    /// the radius of that light.
    pub light: (f32, f32),
    /// How much of the beads shows.
    pub beads: f32,
    /// The terrace of the device, from out of sight (0) to its place (1).
    pub terrace: f32,
    /// The light of the device over its terrace, once there.
    pub lamp: f32,
    /// How far the visiting ship is from where its still has it, in shares of
    /// the picture's height: below it is positive.
    pub visitor: f32,
    /// Its jets.
    pub visitor_jets: f32,
    /// Ships in the air.
    pub ships: u8,
    /// The sway of the ship in the air, in points.
    pub sway: [f32; 2],
    pub next: Option<Duration>,
}

/// One scene of a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub scene: Scene,
    pub weight: f32,
    pub live: f32,
}

impl Frame {
    /// The weight of `scene` in the dissolve.
    pub fn weight(&self, scene: Scene) -> f32 {
        self.shown
            .iter()
            .filter(|shown| shown.scene == scene)
            .map(|shown| shown.weight)
            .sum()
    }

    /// Whether everything is a still picture: nothing drawn from layers.
    pub fn is_still(&self) -> bool {
        self.shown.iter().all(|shown| shown.live <= 0.0)
    }
}

/// The scene, between what it was told.
#[derive(Clone, Debug, PartialEq)]
pub struct Play {
    story: Story,
    /// Scenes on the card, with their weight.
    shown: Vec<(Scene, Curve)>,
    live: [Curve; 6],
    grow: Curve,
    steam: Curve,
    puff: Curve,
    ramp: Curve,
    fire: Curve,
    lift: Curve,
    dust: Curve,
    arrive: [Curve; 5],
    up: [Curve; 5],
    speed: Curve,
    /// Points flown before `way_at`.
    way: f32,
    way_at: f32,
    jets: Curve,
    climb: Curve,
    light: Curve,
    size: Curve,
    beads: Curve,
    terrace: Curve,
    lamp: Curve,
    visitor: Curve,
    visitor_jets: Curve,
    /// When the clock motion of an arrival or a hovering visitor ends.
    calm_at: f32,
    touched: f32,
}

/// At home, at rest, from the origin of the clock.
impl Default for Play {
    fn default() -> Play {
        Play::new(Duration::ZERO, Story::of(Told::Home))
    }
}

fn index(scene: Scene) -> usize {
    Scene::ALL
        .iter()
        .position(|one| *one == scene)
        .unwrap_or_default()
}

fn zeros<const N: usize>() -> [Curve; N] {
    std::array::from_fn(|_| Curve::hold(0.0))
}

/// The light of the device: 160 points from the nose at the start, 30 at the
/// end; its radius grows from 4.6 to 9.
fn light_for(done: f32) -> (f32, f32) {
    let done = done.clamp(0.0, 1.0);
    (160.0 - 130.0 * done, 4.6 + 4.4 * done)
}

impl Play {
    /// The scene at rest in what `story` tells.
    pub fn new(now: Duration, story: Story) -> Play {
        let t = seconds(now);
        let scene = story.told.scene();
        let (light, size) = light_for(story.done);
        let mut play = Play {
            story,
            shown: vec![(scene, Curve::hold(1.0))],
            live: zeros(),
            grow: Curve::hold(0.0),
            steam: Curve::hold(0.0),
            puff: Curve::hold(0.0),
            ramp: Curve::hold(if story.told == Told::Asking { 1.0 } else { 0.0 }),
            fire: Curve::hold(0.0),
            lift: Curve::hold(0.0),
            dust: Curve::hold(0.0),
            arrive: std::array::from_fn(|i| {
                Curve::hold(if i < usize::from(story.prints) {
                    1.0
                } else {
                    0.0
                })
            }),
            up: std::array::from_fn(|_| {
                Curve::hold(if story.told == Told::Asking { 1.0 } else { 0.0 })
            }),
            speed: Curve::hold(0.0),
            way: 0.0,
            way_at: t,
            jets: Curve::hold(0.0),
            climb: Curve::hold(0.0),
            light: Curve::hold(light),
            size: Curve::hold(size),
            beads: Curve::hold(0.0),
            terrace: Curve::hold(1.0),
            lamp: Curve::hold(if story.told == Told::Arrival {
                1.0
            } else {
                0.0
            }),
            visitor: Curve::hold(0.0),
            visitor_jets: Curve::hold(0.0),
            calm_at: t,
            touched: f32::NEG_INFINITY,
        };
        // What moves of itself in that state starts moving.
        match story.told {
            Told::Asking => play.live[index(Scene::Ramp)] = Curve::hold(1.0),
            Told::Flight => {
                play.live[index(Scene::Flight)] = Curve::hold(1.0);
                play.terrace = Curve::hold(0.0);
                play.set_flight(t, story);
                play.speed = Curve::hold(play.speed.target());
                play.jets = Curve::hold(play.jets.target());
                play.beads = Curve::hold(play.beads.target());
                let flight = index(Scene::Flight);
                play.live[flight] = Curve::hold(play.live[flight].target());
            }
            // A visitor waits for the answer with its engines on, as in the
            // still: a touch draws it from its layers.
            Told::Landing => play.visitor_jets = Curve::hold(1.0),
            Told::Settling => {
                play.live[index(Scene::Landing)] = Curve::hold(1.0);
                play.visitor = Curve::hold(0.10 * story.done.clamp(0.0, 1.0));
                play.visitor_jets = Curve::hold(1.0);
                play.calm_at = t + HOVER;
            }
            _ => {}
        }
        play
    }

    pub fn story(&self) -> Story {
        self.story
    }

    /// A touch, a key or a move of the mouse over the window: the vapour
    /// drifts again for a while.
    pub fn touch(&mut self, now: Duration) {
        let t = seconds(now);
        self.touched = t;
        self.wake(t);
    }

    /// When the window was touched last, if ever.
    pub fn touched(&self) -> Option<Duration> {
        (self.touched.is_finite() && self.touched >= 0.0)
            .then(|| Duration::from_secs_f32(self.touched))
    }

    /// The vapour drifts for `AWAKE` seconds, then slows down to rest.
    fn wake(&mut self, t: f32) {
        let landed = matches!(
            self.story.told,
            Told::Home | Told::Ramp | Told::Asking | Told::Landing
        );
        if !landed {
            return;
        }
        self.steam
            .go(t, &[(0.5, 1.0), (AWAKE, 1.0), (AWAKE + SLOWING, 0.0)]);
        let told = self.story.told;
        let scene = told.scene();
        match told {
            // The closed ramp has no still: it stays drawn from its layers.
            Told::Asking => self.live(scene).glide(t, 1.0, 0.1, 0.0),
            Told::Landing => {
                self.calm_at = self.calm_at.max(t + HOVER);
                let calm = self.calm_at - t;
                self.live(scene)
                    .go(t, &[(0.1, 1.0), (calm, 1.0), (calm + 0.6, 0.0)]);
            }
            _ => {
                let end = AWAKE + SLOWING;
                self.live(scene)
                    .go(t, &[(0.3, 1.0), (end, 1.0), (end + 0.3, 0.0)]);
            }
        }
    }

    /// What the program tells now.
    pub fn tell(&mut self, now: Duration, story: Story) {
        let t = seconds(now);
        self.forget(t);
        let old = self.story;
        self.story = story;
        if old.told == story.told {
            self.carry_on(t, old, story);
        } else {
            self.change(t, old, story);
        }
    }

    /// Leaves out the scenes that no longer show.
    fn forget(&mut self, t: f32) {
        let last = self.shown.len().saturating_sub(1);
        let mut at = 0;
        self.shown.retain(|(_, weight)| {
            let keep = at == last || weight.at(t) > EPSILON || weight.changing(t);
            at += 1;
            keep
        });
    }

    /// The same state, with new numbers.
    fn carry_on(&mut self, t: f32, old: Story, story: Story) {
        match story.told {
            Told::Flight => self.set_flight(t, story),
            Told::Settling => {
                self.visitor
                    .glide(t, 0.10 * story.done.clamp(0.0, 1.0), 0.6, 0.0);
                if story.done >= 1.0 {
                    self.visitor_jets.glide(t, 0.0, 0.4, 0.6);
                    self.calm_at = t + 1.0;
                } else {
                    self.calm_at = self.calm_at.max(t + 1.0);
                }
            }
            Told::Ramp if story.prints > old.prints => self.arrive_from(t, old.prints, 0.0),
            Told::Ramp if story.prints < old.prints => {
                for arrive in self.arrive.iter_mut().skip(usize::from(story.prints)) {
                    arrive.glide(t, 0.0, 0.25, 0.0);
                }
            }
            _ => {}
        }
    }

    /// The speed, the jets, the light and the beads of a flight.
    fn set_flight(&mut self, t: f32, story: Story) {
        let target = if story.silent {
            0.0
        } else {
            ground_speed(story.speed)
        };
        let seconds = if story.silent { 1.2 } else { 0.8 };
        if (self.speed.target() - target).abs() > EPSILON {
            self.way = self.way_at(t);
            self.way_at = t;
            self.speed.glide(t, target, seconds, 0.0);
        }
        let jets = if story.silent {
            0.55
        } else {
            0.55 + 0.45 * speed_share(target).max(0.3)
        };
        if (self.jets.target() - jets).abs() > EPSILON {
            self.jets.glide(t, jets, seconds, 0.0);
        }
        let beads = if story.silent { 0.0 } else { 1.0 };
        if (self.beads.target() - beads).abs() > EPSILON {
            self.beads.glide(t, beads, seconds, 0.0);
        }
        // At rest the flight is its still again.
        let flight = &mut self.live[index(Scene::Flight)];
        if (flight.target() - beads).abs() > EPSILON {
            flight.glide(t, beads, seconds, 0.0);
        }
        let (light, size) = light_for(story.done);
        // It follows the bytes with 0.6 s of delay, and goes back when a file
        // is taken again.
        if (self.light.target() - light).abs() > 0.01 {
            self.light.glide(t, light, 0.6, 0.0);
            self.size.glide(t, size, 0.6, 0.0);
        }
    }

    /// Points flown at `t`.
    fn way_at(&self, t: f32) -> f32 {
        self.way + self.speed.area(self.way_at, t)
    }

    /// Files arrive on the ground one after the other, from the one numbered
    /// `from`, starting `after` seconds from `t`.
    fn arrive_from(&mut self, t: f32, from: u8, after: f32) {
        for i in usize::from(from)..usize::from(self.story.prints.min(5)) {
            let start = after + 0.09 * (i - usize::from(from)) as f32;
            self.arrive[i].go(t, &[(start, 0.0), (start + 0.42, 1.0)]);
            self.up[i].glide(t, 0.0, 0.01, 0.0);
        }
    }

    /// The weight of `scene` goes to 1 over `seconds`, starting `after`, and
    /// the others to 0.
    fn dissolve(&mut self, t: f32, scene: Scene, seconds: f32, after: f32) {
        if !self.shown.iter().any(|(one, _)| *one == scene) {
            self.shown.push((scene, Curve::hold(0.0)));
        }
        for (one, weight) in &mut self.shown {
            let to = if *one == scene { 1.0 } else { 0.0 };
            weight.glide(t, to, seconds, after);
        }
    }

    /// Both places grow a little while they dissolve.
    fn bump(&mut self, t: f32, seconds: f32, after: f32) {
        let now = self.grow.at(t + after);
        self.grow.go(
            t,
            &[
                (after, now),
                (after + seconds / 2.0, 1.0),
                (after + seconds, 0.0),
            ],
        );
    }

    /// A scene changes at once, under closed dust.
    fn cut(&mut self, t: f32, scene: Scene, after: f32) {
        if !self.shown.iter().any(|(one, _)| *one == scene) {
            self.shown.push((scene, Curve::hold(0.0)));
        }
        for (one, weight) in &mut self.shown {
            let to = if *one == scene { 1.0 } else { 0.0 };
            weight.jump(t + after, to);
        }
    }

    /// The ship as it stands landed, ramp down, engines off: for a scene that
    /// is not seen yet.
    fn land(&mut self, at: f32) {
        self.ramp.jump(at, 0.0);
        self.fire.jump(at, 0.0);
        self.lift.jump(at, 0.0);
        for up in &mut self.up {
            up.jump(at, 0.0);
        }
    }

    fn live(&mut self, scene: Scene) -> &mut Curve {
        &mut self.live[index(scene)]
    }

    /// The scene that shows most at `t`.
    fn main(&self, t: f32) -> Scene {
        self.shown
            .iter()
            .max_by(|a, b| a.1.at(t).total_cmp(&b.1.at(t)))
            .map_or(Scene::Home, |(scene, _)| *scene)
    }

    /// A change of state.
    fn change(&mut self, t: f32, old: Story, story: Story) {
        let mut after = 0.0;
        // A transfer that ends before the dust closed does not take off: the
        // jets go out and the ship settles.
        if old.told == Told::Flight && self.main(t) == Scene::Ramp && self.dust.at(t) < SHUT {
            self.settle(t);
            after = 0.4;
            if matches!(story.told, Told::Ramp | Told::Asking) {
                self.dissolve(t, Scene::Ramp, 0.01, 0.0);
                if story.told == Told::Ramp {
                    self.open_ramp(t, after);
                }
                self.wake(t);
                return;
            }
        }
        let from = if after > 0.0 { Told::Ramp } else { old.told };
        match (from, story.told) {
            (Told::Home | Told::Waiting, Told::Ramp) => {
                self.land(t + after);
                self.dissolve(t, Scene::Ramp, 0.35, after);
                self.bump(t, 0.35, after);
                self.arrive_from(t, 0, after);
            }
            (Told::Ramp, Told::Home) => {
                self.dissolve(t, Scene::Home, 0.35, after);
                self.bump(t, 0.35, after);
                for arrive in &mut self.arrive {
                    arrive.glide(t, 0.0, 0.2, after);
                }
            }
            (Told::Ramp, Told::Asking) => self.close_ramp(t, after),
            (Told::Home | Told::Waiting, Told::Asking) => {
                self.land(t + after);
                self.dissolve(t, Scene::Ramp, 0.35, after);
                self.close_ramp(t, after + 0.35);
            }
            (Told::Asking, Told::Ramp) => self.open_ramp(t, after),
            (Told::Asking | Told::Ramp, Told::Flight) => {
                if from == Told::Ramp {
                    self.close_ramp(t, after);
                    after += 0.5;
                }
                self.take_off(t, after, story);
            }
            (Told::Home | Told::Waiting, Told::Flight) => {
                self.land(t + after);
                self.dissolve(t, Scene::Ramp, 0.35, after);
                self.close_ramp(t, after + 0.35);
                self.take_off(t, after + 0.85, story);
            }
            (Told::Flight, Told::Arrival) => {
                let arrival = Scene::Arrival;
                self.dissolve(t, arrival, 0.9, after);
                self.terrace.go(t, &[(after, 0.0), (after + 0.9, 1.0)]);
                self.beads.glide(t, 0.0, 0.5, after);
                self.lamp.glide(t, 1.0, 0.9, after);
                self.jets.glide(t, 0.5, 0.9, after);
                self.calm_at = t + after + 0.9 + ARRIVED;
                let calm = after + 0.9 + ARRIVED;
                self.live(arrival).jump(t + after, 1.0);
                self.live(arrival).keys.push((t + calm, 1.0));
                self.live(arrival).keys.push((t + calm + 0.6, 0.0));
            }
            (Told::Flight, Told::Ramp | Told::Asking) => {
                // Cut or refused: dust, and the ship is on the ground again
                // with what is left to send.
                self.dust_over(t, after, 0.45, 0.65);
                let under = after + 0.5;
                self.cut(t, Scene::Ramp, under);
                let ramp = if story.told == Told::Asking { 1.0 } else { 0.0 };
                let at = t + under;
                self.ramp.jump(at, ramp);
                self.lift.jump(at, 0.0);
                self.fire.jump(at, 1.0);
                self.fire.keys.push((at + 0.65, 0.0));
                for i in 0..5 {
                    let arrived = if i < usize::from(story.prints) {
                        1.0
                    } else {
                        0.0
                    };
                    self.up[i].jump(at, ramp);
                    self.arrive[i].jump(at, arrived);
                }
                self.live(Scene::Ramp).jump(at, 1.0);
                self.live(Scene::Flight).jump(at + 0.01, 0.0);
            }
            (Told::Flight, Told::Home) => {
                self.dust_over(t, after, 0.35, 0.45);
                self.cut(t, Scene::Home, after + 0.4);
                self.live(Scene::Flight).jump(t + after + 0.41, 0.0);
            }
            (_, Told::Landing) => {
                let landing = Scene::Landing;
                self.visitor_comes(t, after, 0.0);
                let calm = after + 1.25 + HOVER;
                self.live(landing).jump(t + after, 1.0);
                self.live(landing).keys.push((t + calm, 1.0));
                self.live(landing).keys.push((t + calm + 0.6, 0.0));
                self.dissolve(t, landing, 0.35, after);
                self.calm_at = t + calm;
            }
            (Told::Landing, Told::Settling) => {
                self.visitor
                    .glide(t, 0.10 * story.done.clamp(0.0, 1.0), 0.6, after);
                self.visitor_jets.glide(t, 1.0, 0.2, after);
                self.live(Scene::Landing).glide(t, 1.0, 0.1, after);
                self.calm_at = t + after + 1.0;
            }
            (_, Told::Settling) => {
                self.visitor_comes(t, after, 0.10 * story.done.clamp(0.0, 1.0));
                self.live(Scene::Landing).jump(t + after, 1.0);
                self.dissolve(t, Scene::Landing, 0.35, after);
                self.calm_at = t + after + 1.0;
            }
            (Told::Settling, Told::Home) => {
                self.visitor_jets.glide(t, 0.0, 0.2, after);
                self.puff
                    .go(t, &[(after, 0.0), (after + 0.15, 1.0), (after + 0.5, 0.0)]);
                self.dissolve(t, Scene::Home, 0.4, after + 0.1);
            }
            (Told::Landing, Told::Home) => {
                // Refused: the visitor rises out of the picture.
                self.visitor_jets.glide(t, 1.0, 0.1, after);
                self.visitor.glide(t, -0.6, 0.9, after);
                self.live(Scene::Landing).glide(t, 1.0, 0.05, after);
                self.dissolve(t, Scene::Home, 0.4, after + 0.5);
            }
            (_, told) => {
                let scene = told.scene();
                if told == Told::Ramp {
                    self.land(t + after);
                    self.arrive_from(t, 0, after);
                }
                self.dissolve(t, scene, 0.4, after);
                if told == Told::Arrival {
                    self.lamp.jump(t + after, 1.0);
                    self.terrace.jump(t + after, 1.0);
                    self.calm_at = t;
                }
            }
        }
        self.wake(t + after);
    }

    /// The visitor comes down to `height` under its still's place: from above
    /// the picture when it is not seen yet, else from where it is.
    fn visitor_comes(&mut self, t: f32, after: f32, height: f32) {
        let seen = self
            .shown
            .iter()
            .any(|(scene, weight)| *scene == Scene::Landing && weight.at(t) > EPSILON);
        if seen {
            self.visitor.glide(t, height, 0.9, after);
            self.visitor_jets.glide(t, 1.0, 0.2, after);
        } else {
            self.visitor.jump(t + after, -0.45);
            self.visitor.keys.push((t + after + 0.35, -0.45));
            self.visitor.keys.push((t + after + 1.25, height));
            self.visitor_jets.jump(t + after, 1.0);
        }
    }

    /// Photos up the ramp one after the other, then the ramp closes.
    fn close_ramp(&mut self, t: f32, after: f32) {
        self.live(Scene::Ramp).glide(t, 1.0, 0.1, after);
        for (i, up) in self.up.iter_mut().enumerate() {
            let start = after + 0.05 * i as f32;
            let now = up.at(t + start);
            up.go(t, &[(start, now), (start + 0.25, 1.0)]);
        }
        self.ramp.glide(t, 1.0, 0.2, after + 0.3);
    }

    /// The ramp goes down again, the photos come back on the ground.
    fn open_ramp(&mut self, t: f32, after: f32) {
        self.live(Scene::Ramp).glide(t, 1.0, 0.1, after);
        self.ramp.glide(t, 0.0, 0.35, after);
        for up in &mut self.up {
            up.glide(t, 0.0, 0.3, after + 0.1);
        }
        self.fire.glide(t, 0.0, 0.3, after);
        self.lift.glide(t, 0.0, 0.4, after);
    }

    /// The take-off, `after` seconds from `t`.
    fn take_off(&mut self, t: f32, after: f32, story: Story) {
        use takeoff::*;
        let ramp = Scene::Ramp;
        let flight = Scene::Flight;
        self.live(ramp).glide(t, 1.0, 0.1, after);
        self.fire.go(
            t,
            &[(after, self.fire.at(t + after)), (after + ENGINES, 1.0)],
        );
        self.lift.go(
            t,
            &[
                (after + ENGINES, self.lift.at(t + after)),
                (after + ENGINES + LIFT, 1.0),
            ],
        );
        self.puff.go(
            t,
            &[
                (after + 0.2, 0.0),
                (after + 0.6, 1.0),
                (after + CLOSED, 0.6),
            ],
        );
        self.dust.go(
            t,
            &[
                (after + DUST_FROM, self.dust.at(t + after + DUST_FROM)),
                (after + CLOSED, 1.0),
                (after + OPENS, 1.0),
                (after + END, 0.0),
            ],
        );
        // Under the closed dust the flight takes the place of the ramp.
        self.cut(t, flight, after + SWITCH);
        self.live(flight).go(t, &[(after + SWITCH, 1.0)]);
        self.climb.go(
            t,
            &[
                (after + SWITCH, 0.6),
                (after + OPENS, 0.6),
                (after + END, 0.0),
            ],
        );
        // The flight starts from rest.
        let start = after + SWITCH;
        self.way = 0.0;
        self.way_at = t + start;
        let target = if story.silent {
            0.0
        } else {
            ground_speed(story.speed)
        };
        self.speed.go(
            t,
            &[(start, 0.0), (start, 40.0), (after + END + 0.4, target)],
        );
        let jets = 0.55 + 0.45 * speed_share(target).max(0.3);
        self.jets.go(t, &[(start, 1.0), (after + END + 0.4, jets)]);
        self.beads.go(
            t,
            &[(start, 0.0), (after + END, 0.0), (after + END + 0.5, 1.0)],
        );
        let (light, size) = light_for(story.done);
        self.light.go(t, &[(start, light)]);
        self.size.go(t, &[(start, size)]);
        self.terrace.jump(t + start, 0.0);
        self.lamp.jump(t + start, 0.0);
        // The ramp is left as it stood landed, unseen, for a way back.
        self.land(t + after + END);
        self.live(ramp).jump(t + after + END, 0.0);
        self.steam.jump(t + after + SWITCH, 0.0);
    }

    /// The jets go out, the ship comes down, the dust falls.
    fn settle(&mut self, t: f32) {
        self.fire.glide(t, 0.0, 0.4, 0.0);
        self.lift.glide(t, 0.0, 0.4, 0.0);
        self.dust.glide(t, 0.0, 0.4, 0.0);
        self.puff.glide(t, 0.0, 0.4, 0.0);
        for (scene, weight) in &mut self.shown {
            let to = if *scene == Scene::Ramp { 1.0 } else { 0.0 };
            weight.glide(t, to, 0.01, 0.0);
        }
        self.live[index(Scene::Flight)].glide(t, 0.0, 0.01, 0.0);
        self.speed.glide(t, 0.0, 0.01, 0.0);
        self.climb.glide(t, 0.0, 0.01, 0.0);
    }

    /// Dust closes over the picture in `close` seconds, then opens in `open`.
    fn dust_over(&mut self, t: f32, after: f32, close: f32, open: f32) {
        let now = self.dust.at(t + after);
        self.dust.go(
            t,
            &[
                (after, now),
                (after + close, 1.0),
                (after + close + 0.1, 1.0),
                (after + close + 0.1 + open, 0.0),
            ],
        );
        self.jets.glide(t, 0.0, close, after);
        self.beads.glide(t, 0.0, close * 0.5, after);
    }

    /// What shows at `now`.
    pub fn frame(&self, now: Duration) -> Frame {
        let t = seconds(now);
        let mut shown: Vec<Shown> = self
            .shown
            .iter()
            .map(|(scene, weight)| Shown {
                scene: *scene,
                weight: weight.at(t).clamp(0.0, 1.0),
                live: self.live[index(*scene)].at(t).clamp(0.0, 1.0),
            })
            .filter(|shown| shown.weight > EPSILON)
            .collect();
        let sum: f32 = shown.iter().map(|shown| shown.weight).sum();
        if sum > EPSILON {
            for one in &mut shown {
                one.weight /= sum;
            }
        } else if let Some((scene, _)) = self.shown.last() {
            shown = vec![Shown {
                scene: *scene,
                weight: 1.0,
                live: self.live[index(*scene)].at(t).clamp(0.0, 1.0),
            }];
        }
        let speed = self.speed.at(t).max(0.0);
        let moving = speed_share(speed.max(40.0)).max(speed / 40.0).min(1.0);
        let sway = if speed > 0.5 {
            [
                2.0 * moving * (t * 0.9).sin(),
                2.0 * moving * (t * 0.63 + 1.0).sin(),
            ]
        } else {
            [0.0, 0.0]
        };
        let curves = [
            &self.grow,
            &self.steam,
            &self.puff,
            &self.ramp,
            &self.fire,
            &self.lift,
            &self.dust,
            &self.speed,
            &self.jets,
            &self.climb,
            &self.light,
            &self.size,
            &self.beads,
            &self.terrace,
            &self.lamp,
            &self.visitor,
            &self.visitor_jets,
        ];
        let changing = curves.iter().any(|curve| curve.changing(t))
            || self.live.iter().any(|curve| curve.changing(t))
            || self
                .arrive
                .iter()
                .chain(&self.up)
                .any(|curve| curve.changing(t))
            || self.shown.iter().any(|(_, weight)| weight.changing(t));
        let main = self.story.told;
        let steams = self.steam.at(t) > EPSILON;
        let flies = main == Told::Flight && (speed > 0.5 || self.beads.at(t) > EPSILON);
        let hovers =
            matches!(main, Told::Landing | Told::Settling | Told::Arrival) && t < self.calm_at;
        let next = if changing {
            Some(CHANGING)
        } else if steams || flies || hovers {
            Some(MOVING)
        } else {
            None
        };
        let (light, size) = (self.light.at(t), self.size.at(t));
        Frame {
            time: t,
            shown,
            grow: self.grow.at(t),
            steam: self.steam.at(t).clamp(0.0, 1.0),
            puff: self.puff.at(t).max(0.0),
            ramp: self.ramp.at(t).clamp(0.0, 1.0),
            fire: self.fire.at(t).clamp(0.0, 1.0),
            lift: self.lift.at(t).max(0.0),
            dust: self.dust.at(t).clamp(0.0, 1.0),
            prints: std::array::from_fn(|i| {
                (
                    self.arrive[i].at(t).clamp(0.0, 1.0),
                    self.up[i].at(t).clamp(0.0, 1.0),
                )
            }),
            print_count: self.story.prints.min(5),
            way: self.way_at(t),
            speed,
            jets: self.jets.at(t).max(0.0),
            climb: self.climb.at(t),
            light: (light, size),
            beads: self.beads.at(t).clamp(0.0, 1.0),
            terrace: self.terrace.at(t).clamp(0.0, 1.0),
            lamp: self.lamp.at(t).clamp(0.0, 1.0),
            visitor: self.visitor.at(t),
            visitor_jets: self.visitor_jets.at(t).clamp(0.0, 1.0),
            ships: self.story.ships.clamp(1, 2),
            sway,
            next,
        }
    }
}

#[cfg(test)]
mod tests;
