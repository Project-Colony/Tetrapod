//! What the graphics card draws for one [`Frame`]: a list of layers, each a
//! picture (or a glow) laid on four corners of the window, in order. One small
//! shader, `shader/scene.wgsl`, draws any of them; this module decides where
//! they go.
//!
//! Every length here is in pixels of the window, from its upper left corner.
//! A layer maps the window to its picture through a 3 by 3 matrix, so a photo
//! lying on the ground is drawn in perspective and a tile of ground repeats.

use crate::motion::speed_share;
use crate::{Frame, Light, Placed, Places, Rect, Scene, Tint, View};

/// The shader that draws the layers, in WGSL.
pub const SHADER: &str = include_str!("../shader/scene.wgsl");

/// Where the scene is drawn and in which colours.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    /// Pixels of the window.
    pub size: [f32; 2],
    /// Pixels a point.
    pub scale: f32,
    /// Where the picture of each scene lies, in pixels, in the order of
    /// [`Scene::ALL`].
    pub placed: [Placed; 6],
    pub light: Light,
    pub tint: Tint,
    /// The ground colour of the palette, under and below the picture.
    pub ground: [f32; 3],
    /// The colour of the lamps, the beads and the light of a device.
    pub lamp: [f32; 3],
    /// The user's photos on the ground: width over height of each, or `None`
    /// for a file that has no picture, whose card the window draws.
    pub photos: [Option<f32>; 5],
    /// Crates of the waiting view.
    pub crates: u8,
}

impl Stage {
    fn picture(&self, scene: Scene) -> Option<Rect> {
        let at = Scene::ALL.iter().position(|one| *one == scene)?;
        self.placed[at].rect()
    }
}

/// The picture a layer reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Texture {
    /// A picture of the crate, by name.
    Named(&'static str),
    /// One of the user's photos on the ground.
    Photo(usize),
    /// Nothing: the layer is drawn by the shader alone.
    None,
}

/// How a layer lies over what is under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Blend {
    /// Colours already multiplied by their transparency.
    Over,
    /// Light added as a "screen": jets, glows.
    Screen,
    /// Darkens: shadows.
    Multiply,
}

/// What the shader does with the picture of a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    Plain = 0,
    /// Vapour pulled along a flow; `params`: drift 0 to 1, time.
    Steam = 1,
    /// A jet that flickers; `params`: strength, time.
    Jet = 2,
    /// Dust, grey and coverage, coloured between `more` (dark) and `colour`.
    Dust = 3,
    /// A round glow, no picture; `params.x`: how fast it falls off.
    Glow = 4,
    /// A photo in a white card; `params.x`: the edge as a share.
    Photo = 5,
    /// A shadow of one channel.
    Shade = 6,
    /// One colour.
    Solid = 7,
    /// The ground from above, brought to the colours of the still: `colour`
    /// is the gain, `params` the haze at the top, `more` at the bottom.
    Sand = 8,
}

/// One draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub texture: Texture,
    pub blend: Blend,
    pub effect: Effect,
    /// Its corners in the window: upper left, upper right, lower right, lower
    /// left.
    pub quad: [[f32; 2]; 4],
    /// From the window to the picture: `(u, v, w) = to_uv * (x, y, 1)`.
    pub to_uv: [[f32; 3]; 3],
    /// Multiplies the picture; its fourth value is the opacity.
    pub colour: [f32; 4],
    pub params: [f32; 4],
    pub more: [f32; 4],
    /// Top and height, in pixels, of the picture the layer belongs to: it
    /// fades into the ground colour as the still does. A height of 0 for none.
    pub fade: [f32; 2],
    /// Tinted toward the palette, as the still.
    pub tinted: bool,
    /// The picture repeats.
    pub repeat: bool,
}

impl Layer {
    fn new(texture: Texture, quad: [[f32; 2]; 4], uv: [f32; 4]) -> Layer {
        Layer {
            texture,
            blend: Blend::Over,
            effect: Effect::Plain,
            quad,
            to_uv: to_uv(quad, uv),
            colour: [1.0; 4],
            params: [0.0; 4],
            more: [0.0; 4],
            fade: [0.0; 2],
            tinted: false,
            repeat: false,
        }
    }

    /// A picture of the scene over `rect`: tinted and faded as its still.
    fn scene(name: &'static str, rect: Rect, picture: Rect) -> Layer {
        Layer {
            tinted: true,
            fade: [picture.y, picture.h],
            ..Layer::new(Texture::Named(name), corners(rect), [0.0, 0.0, 1.0, 1.0])
        }
    }

    fn opacity(mut self, opacity: f32) -> Layer {
        self.colour[3] *= opacity.clamp(0.0, 1.0);
        self
    }

    fn effect(mut self, effect: Effect, params: [f32; 4]) -> Layer {
        self.effect = effect;
        self.params = params;
        self
    }

    fn blend(mut self, blend: Blend) -> Layer {
        self.blend = blend;
        self
    }

    /// What the shader reads for this layer: ten groups of four numbers.
    pub fn uniform(&self) -> [f32; 40] {
        let mut out = [0.0; 40];
        let q = self.quad;
        let rows = self.to_uv;
        let blend = match self.blend {
            Blend::Over => 0.0,
            Blend::Screen => 1.0,
            Blend::Multiply => 2.0,
        };
        let groups: [[f32; 4]; 10] = [
            [q[0][0], q[0][1], q[1][0], q[1][1]],
            [q[2][0], q[2][1], q[3][0], q[3][1]],
            [rows[0][0], rows[0][1], rows[0][2], 0.0],
            [rows[1][0], rows[1][1], rows[1][2], 0.0],
            [rows[2][0], rows[2][1], rows[2][2], 0.0],
            self.colour,
            self.params,
            self.more,
            [
                self.effect as u8 as f32,
                f32::from(u8::from(self.tinted)),
                f32::from(u8::from(self.repeat)),
                blend,
            ],
            [self.fade[0], self.fade[1], 0.0, 0.0],
        ];
        for (i, group) in groups.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(group);
        }
        out
    }
}

/// What the shader reads for the whole frame: eight numbers in two groups.
pub fn globals(stage: &Stage, frame: &Frame) -> [f32; 16] {
    let tint = stage.tint;
    let own = luma(tint.colour());
    let [r, g, b] = stage.ground;
    let [tr, tg, tb] = tint.colour();
    [
        stage.size[0],
        stage.size[1],
        frame.time,
        0.0,
        r,
        g,
        b,
        1.0,
        tr,
        tg,
        tb,
        tint.amount(),
        own,
        0.0,
        0.0,
        0.0,
    ]
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn corners(r: Rect) -> [[f32; 2]; 4] {
    [
        [r.x, r.y],
        [r.x + r.w, r.y],
        [r.x + r.w, r.y + r.h],
        [r.x, r.y + r.h],
    ]
}

/// The corners of `r` turned by `angle` around `about`.
fn turned(r: Rect, about: [f32; 2], angle: f32) -> [[f32; 2]; 4] {
    let (sin, cos) = angle.sin_cos();
    corners(r).map(|[x, y]| {
        let (dx, dy) = (x - about[0], y - about[1]);
        [
            about[0] + dx * cos - dy * sin,
            about[1] + dx * sin + dy * cos,
        ]
    })
}

/// The matrix from the unit square to a quad (Heckbert's).
fn square_to_quad(q: [[f32; 2]; 4]) -> [[f32; 3]; 3] {
    let ([x0, y0], [x1, y1], [x2, y2], [x3, y3]) = (q[0], q[1], q[2], q[3]);
    let (dx3, dy3) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
    if dx3.abs() < 1e-6 && dy3.abs() < 1e-6 {
        return [
            [x1 - x0, x3 - x0, x0],
            [y1 - y0, y3 - y0, y0],
            [0.0, 0.0, 1.0],
        ];
    }
    let (dx1, dy1, dx2, dy2) = (x1 - x2, y1 - y2, x3 - x2, y3 - y2);
    let den = dx1 * dy2 - dx2 * dy1;
    let g = (dx3 * dy2 - dx2 * dy3) / den;
    let h = (dx1 * dy3 - dx3 * dy1) / den;
    [
        [x1 - x0 + g * x1, x3 - x0 + h * x3, x0],
        [y1 - y0 + g * y1, y3 - y0 + h * y3, y0],
        [g, h, 1.0],
    ]
}

fn invert(m: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let [[a, b, c], [d, e, f], [g, h, i]] = m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    let k = if det.abs() < 1e-12 { 0.0 } else { 1.0 / det };
    [
        [
            (e * i - f * h) * k,
            (c * h - b * i) * k,
            (b * f - c * e) * k,
        ],
        [
            (f * g - d * i) * k,
            (a * i - c * g) * k,
            (c * d - a * f) * k,
        ],
        [
            (d * h - e * g) * k,
            (b * g - a * h) * k,
            (a * e - b * d) * k,
        ],
    ]
}

fn times(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

/// From the window to the picture, for a quad that shows the part `uv` (left,
/// top, right, bottom) of its picture.
fn to_uv(quad: [[f32; 2]; 4], uv: [f32; 4]) -> [[f32; 3]; 3] {
    let [u0, v0, u1, v1] = uv;
    let range = [[u1 - u0, 0.0, u0], [0.0, v1 - v0, v0], [0.0, 0.0, 1.0]];
    times(range, invert(square_to_quad(quad)))
}

/// The place of the picture of a scene while it grows, by `grow` from 0 to 1
/// for 3 %.
fn grown(r: Rect, grow: f32) -> Rect {
    let k = 1.0 + 0.03 * grow;
    let (w, h) = (r.w * k, r.h * k);
    Rect::new(r.x - (w - r.w) / 2.0, r.y - (h - r.h) / 2.0, w, h)
}

/// Its own place for each layer of a scene, in shares of its picture.
fn place(view: &View, name: &str) -> [f32; 4] {
    view.layers
        .get(name)
        .copied()
        .unwrap_or([0.0, 0.0, 1.0, 1.0])
}

fn anchor(view: &View, name: &str) -> Option<[f32; 2]> {
    view.anchors.get(name).copied()
}

/// How the ground from above is brought to the colours of the still: gain,
/// haze at the top, haze at the bottom (measured on the stills of both lights).
fn sand(light: Light) -> ([f32; 3], [f32; 3], [f32; 3]) {
    match light {
        Light::Soir => (
            [1.192, 1.333, 1.574],
            [0.0186, 0.0299, 0.0309],
            [-0.036, -0.0304, -0.0565],
        ),
        Light::Matin => (
            [1.026, 1.083, 1.14],
            [-0.0007, -0.0168, -0.0467],
            [-0.0101, -0.039, -0.0714],
        ),
    }
}

/// The second ship of a flight, in shares of the flight picture: the light of
/// its device and its nose, then the middle and the rear legs of both ships
/// (the renders of the approved "En route", `tetrapod-ship/pc/out/route.json`).
pub const SECOND_LIGHT: ([f32; 2], [f32; 2]) = ([0.831, 0.1444], [0.7830, 0.3785]);
pub const FIRST_SHIP: ([f32; 2], [f32; 2], [f32; 2]) =
    ([0.3484, 0.4030], [0.2249, 0.4866], [0.4337, 0.5673]);
pub const SECOND_SHIP: ([f32; 2], [f32; 2], [f32; 2]) =
    ([0.7550, 0.4750], [0.6573, 0.5316], [0.7803, 0.6443]);

/// The white of a jet at its nozzle.
const HOT: [f32; 3] = [1.0, 0.94, 0.98];
const NOZZLES: [&str; 4] = ["FL_jet", "FR_jet", "RL_jet", "RR_jet"];
const PRINTS: [&str; 5] = ["mer", "chemin", "facade", "champ", "tasse"];

/// Everything the card draws for `frame` on `stage`, in order.
pub fn layers(frame: &Frame, stage: &Stage) -> Vec<Layer> {
    let places = Places::get();
    let mut out = Vec::new();
    // The ground colour under everything, as below a still.
    let window = Rect::new(0.0, 0.0, stage.size[0], stage.size[1]);
    let [r, g, b] = stage.ground;
    out.push(
        Layer::new(Texture::None, corners(window), [0.0, 0.0, 1.0, 1.0])
            .effect(Effect::Solid, [0.0; 4])
            .colour_of([r, g, b, 1.0]),
    );
    let mut drawn = 0.0;
    for shown in &frame.shown {
        drawn += shown.weight;
        let opacity = if drawn > 0.0 {
            shown.weight / drawn
        } else {
            1.0
        };
        let Some(picture) = stage.picture(shown.scene) else {
            continue;
        };
        let picture = grown(picture, frame.grow);
        let view = places.frame(shown.scene);
        if shown.live < 1.0 {
            out.push(Layer::scene(shown.scene.still(), picture, picture).opacity(opacity));
        }
        if shown.live > 0.0 {
            let live = opacity * shown.live;
            let start = out.len();
            match shown.scene {
                Scene::Home | Scene::Landing => {
                    landed(&mut out, frame, stage, shown.scene, view, picture)
                }
                Scene::Ramp => landed(&mut out, frame, stage, Scene::Ramp, view, picture),
                Scene::Flight | Scene::Arrival => {
                    from_above(&mut out, frame, stage, shown.scene, picture)
                }
                Scene::Waiting => {}
            }
            for layer in &mut out[start..] {
                layer.colour[3] *= live;
            }
        }
        // What lies over the still as well as over the layers.
        let start = out.len();
        match shown.scene {
            Scene::Ramp => photos(&mut out, frame, stage, view, picture),
            Scene::Waiting => crates(&mut out, stage, view, picture),
            Scene::Flight if frame.ships > 1 && shown.live < 1.0 => {
                let start = out.len();
                second_ship(&mut out, frame, stage, picture, false);
                for layer in &mut out[start..] {
                    layer.colour[3] *= 1.0 - shown.live;
                }
            }
            _ => {}
        }
        for layer in &mut out[start..] {
            layer.colour[3] *= opacity;
        }
    }
    flying(&mut out, frame, stage);
    lights(&mut out, frame, stage);
    dust(&mut out, frame, stage);
    out
}

impl Layer {
    fn colour_of(mut self, colour: [f32; 4]) -> Layer {
        self.colour = colour;
        self
    }

    fn tint(mut self) -> Layer {
        self.tinted = true;
        self
    }
}

/// A scene seen from the ground: ground, the ground without the ship as it
/// leaves, lamps, the ship, its jets, the files, the vapour.
fn landed(out: &mut Vec<Layer>, frame: &Frame, stage: &Stage, scene: Scene, view: &View, p: Rect) {
    let key = scene.key();
    let names: &[&'static str] = scene.layers();
    let name = |suffix: &str| names.iter().copied().find(|n| n.ends_with(suffix));
    if let Some(ground) = name("-ground") {
        out.push(Layer::scene(ground, p.part(place(view, ground)), p));
    }
    // The ship rises with the lift (ramp) or hangs where the visitor is.
    let (rise, jets, clear) = match scene {
        Scene::Ramp => {
            let lift = frame.lift;
            (-lift * lift * 0.75 * p.h, frame.fire, (lift * 2.0).min(1.0))
        }
        Scene::Landing => (
            frame.visitor * p.h,
            frame.visitor_jets,
            (-frame.visitor / 0.3).clamp(0.0, 1.0),
        ),
        _ => (0.0, 0.0, 0.0),
    };
    if let Some(clear_name) = name("-clear")
        && clear > 0.0
    {
        out.push(Layer::scene(clear_name, p.part(place(view, clear_name)), p).opacity(clear));
    }
    if let Some(lamps) = name("-lamps") {
        out.push(Layer::scene(lamps, p.part(place(view, lamps)), p));
    }
    let moved = |share: [f32; 4]| {
        let r = p.part(share);
        Rect::new(r.x, r.y + rise, r.w, r.h)
    };
    // Jets first: the pods hide where they start.
    if jets > 0.0 {
        // The take-off throws longer, whiter jets than the hovering visitor,
        // with a hot core at each nozzle, as in the approved film.
        let (width, reach, strength) = match scene {
            Scene::Ramp => (0.068, 0.12, 2.1),
            _ => (0.05, 0.075, 1.0),
        };
        let width = width * p.w;
        let length = reach * p.w * (0.6 + 0.4 * jets);
        let jets = jets * strength;
        for nozzle in NOZZLES {
            if let Some([x, y]) = anchor(view, nozzle) {
                let at = [p.x + x * p.w, p.y + y * p.h + rise];
                out.push(jet(
                    "jet",
                    at,
                    [0.0, 1.0],
                    width,
                    length,
                    jets,
                    frame.time,
                    p,
                ));
                if scene == Scene::Ramp {
                    let core = [at[0], at[1] + width * 0.4];
                    out.push(glow(core, width * 0.55, HOT, 0.55 * jets));
                }
            }
        }
    }
    match scene {
        Scene::Ramp => {
            let ramp = frame.ramp;
            let fire = frame.fire;
            // The closed ship under the open one, which fades: the ramp goes,
            // the hull stays whole.
            if ramp > 0.0 {
                let closed = place(view, "ramp-closed");
                out.push(Layer::scene("ramp-closed", moved(closed), p));
            }
            if ramp < 1.0 {
                let open = place(view, "ramp-ship");
                out.push(Layer::scene("ramp-ship", moved(open), p).opacity(1.0 - ramp));
            }
            if fire > 0.0 {
                let lit = place(view, "ramp-fire");
                out.push(Layer::scene("ramp-fire", moved(lit), p).opacity(fire));
            }
            // The cards on the ground leave with the photos.
            let up = frame.prints.iter().map(|(_, up)| *up).fold(0.0, f32::max);
            if up < 1.0 {
                let prints = place(view, "ramp-prints");
                out.push(Layer::scene("ramp-prints", p.part(prints), p).opacity(1.0 - up));
            }
        }
        Scene::Landing => {
            let ship = place(view, "landing-ship-fire");
            out.push(Layer::scene("landing-ship-fire", moved(ship), p));
        }
        _ => {
            let ship_name = format!("{key}-ship");
            if let Some(ship) = names.iter().copied().find(|n| **n == ship_name) {
                out.push(Layer::scene(ship, p.part(place(view, ship)), p));
            }
        }
    }
    if let Some(steam) = name("-steam") {
        let thick = 1.0 + 1.4 * frame.puff;
        out.push(
            Layer::scene(steam, p.part(place(view, steam)), p)
                .effect(Effect::Steam, [frame.steam, frame.time, thick, 0.0]),
        );
    }
    let _ = stage;
}

/// One jet from `at` along `direction`, drawn as light.
#[allow(clippy::too_many_arguments)]
fn jet(
    name: &'static str,
    at: [f32; 2],
    direction: [f32; 2],
    width: f32,
    length: f32,
    strength: f32,
    time: f32,
    picture: Rect,
) -> Layer {
    let [dx, dy] = direction;
    let (nx, ny) = (-dy, dx);
    let (hw, back) = (width / 2.0, length * 0.04);
    let top = [at[0] - dx * back, at[1] - dy * back];
    let quad = [
        [top[0] - nx * hw, top[1] - ny * hw],
        [top[0] + nx * hw, top[1] + ny * hw],
        [
            top[0] + nx * hw + dx * length,
            top[1] + ny * hw + dy * length,
        ],
        [
            top[0] - nx * hw + dx * length,
            top[1] - ny * hw + dy * length,
        ],
    ];
    Layer {
        fade: [picture.y, picture.h],
        ..Layer::new(Texture::Named(name), quad, [0.0, 0.0, 1.0, 1.0])
    }
    .blend(Blend::Screen)
    .effect(Effect::Jet, [strength, time, at[0] * 0.013, 0.0])
}

/// The ship from above and what it flies over: the ground going by, the creek,
/// the shadow, the jets, the ship; for the arrival also the terrace coming in.
fn from_above(out: &mut Vec<Layer>, frame: &Frame, stage: &Stage, scene: Scene, p: Rect) {
    let places = Places::get();
    let flight = places.frame(Scene::Flight);
    let metres = flight
        .numbers
        .get("metres_per_width")
        .copied()
        .unwrap_or(58.45);
    let tile = flight.numbers.get("tile_metres").copied().unwrap_or(60.0);
    let (gain, top, bottom) = sand(stage.light);
    // Tiles across the picture, and how far the ground went by, in tiles.
    let across = metres / tile;
    let down = across * p.h / p.w;
    let way = frame.way * stage.scale / p.w * across;
    let mut ground = Layer::scene("flight-ground", p, p);
    ground.to_uv = to_uv(corners(p), [0.0, -way, across, down - way]);
    ground.repeat = true;
    ground.effect = Effect::Sand;
    ground.colour = [gain[0], gain[1], gain[2], 1.0];
    ground.params = [top[0], top[1], top[2], 0.0];
    ground.more = [bottom[0], bottom[1], bottom[2], 0.0];
    out.push(ground);
    // The creek goes by with the ground, once every two and a half pictures.
    // The terrace of the arrival lies away from it.
    let [_, c0, _, c1] = place(flight, "flight-creek");
    let period = 2.5;
    let shift = (frame.way * stage.scale / p.h) % period;
    let band_top = c0 + shift - if c0 + shift > 1.2 { period } else { 0.0 };
    let band = Rect::new(p.x, p.y + band_top * p.h, p.w, (c1 - c0) * p.h);
    let creek_shows = scene == Scene::Flight && band.y < p.y + p.h && band.y + band.h > p.y;
    if creek_shows {
        let mut creek = Layer::scene("flight-creek", band, p);
        let creek_metres = flight.numbers.get("creek_metres").copied().unwrap_or(60.0);
        creek.to_uv = to_uv(corners(band), [0.0, 0.0, metres / creek_metres, 1.0]);
        creek.repeat = true;
        creek.effect = Effect::Sand;
        creek.colour = [gain[0], gain[1], gain[2], 1.0];
        creek.params = [top[0], top[1], top[2], 0.0];
        creek.more = [bottom[0], bottom[1], bottom[2], 0.0];
        out.push(creek);
    }
    if scene == Scene::Arrival {
        let arrival = places.frame(Scene::Arrival);
        let [x0, y0, x1, y1] = place(arrival, "flight-terrace");
        let gone = (1.0 - frame.terrace) * y1.max(0.3) * 1.1;
        let r = p.part([x0, y0 - gone, x1, y1 - gone]);
        out.push(Layer::scene("flight-terrace", r, p));
    }
}

/// The ships in the air, drawn once over the flight and the arrival while
/// they dissolve, so that the ship moves from one place to the other.
fn flying(out: &mut Vec<Layer>, frame: &Frame, stage: &Stage) {
    let alive = |scene: Scene| {
        frame
            .shown
            .iter()
            .filter(|shown| shown.scene == scene)
            .map(|shown| shown.weight * shown.live)
            .sum::<f32>()
    };
    let (flight, arrival) = (alive(Scene::Flight), alive(Scene::Arrival));
    let strength = (flight + arrival).min(1.0);
    let Some(p) = stage
        .picture(Scene::Flight)
        .or_else(|| stage.picture(Scene::Arrival))
        .filter(|_| strength > 0.0)
    else {
        return;
    };
    let p = grown(p, frame.grow);
    let start = out.len();
    let toward = if frame.weight(Scene::Arrival) > 0.0 {
        frame.terrace
    } else {
        0.0
    };
    ship_from_above(out, frame, stage, p, toward, 1.0, true);
    for layer in &mut out[start..] {
        layer.colour[3] *= strength;
    }
    if frame.ships > 1 && flight > 0.0 {
        let start = out.len();
        second_ship(out, frame, stage, p, true);
        for layer in &mut out[start..] {
            layer.colour[3] *= flight;
        }
    }
}

/// The turn of the ship of a view against its picture at heading 0, its
/// middle and its size against the flight's.
fn heading(view: &View) -> Option<(f32, [f32; 2])> {
    let [w, h] = [view.size[0] as f32, view.size[1] as f32];
    let angle = |nose: [f32; 2], stern: [f32; 2]| {
        ((stern[1] - nose[1]) * h).atan2((stern[0] - nose[0]) * w)
    };
    let flight = Places::get().frame(Scene::Flight);
    let zero = angle(
        anchor(flight, "ship0.nose")?,
        anchor(flight, "ship0.stern")?,
    );
    let now = angle(anchor(view, "nose")?, anchor(view, "stern")?);
    Some((now - zero, anchor(view, "centre")?))
}

/// The ship from above, its shadow and its jets. `toward` goes from the place
/// of the flight (0) to that of the arrival (1).
fn ship_from_above(
    out: &mut Vec<Layer>,
    frame: &Frame,
    stage: &Stage,
    p: Rect,
    toward: f32,
    size: f32,
    jets_on: bool,
) {
    let places = Places::get();
    let flight = places.frame(Scene::Flight);
    let arrival = places.frame(Scene::Arrival);
    let (Some((turn0, centre0)), Some((turn1, centre1))) = (heading(flight), heading(arrival))
    else {
        return;
    };
    let mix = |a: f32, b: f32| a + (b - a) * toward;
    let turn = mix(turn0, turn1);
    let metres = |view: &View| {
        view.numbers
            .get("metres_per_width")
            .copied()
            .unwrap_or(58.45)
    };
    let scale = size * mix(1.0, metres(flight) / metres(arrival));
    let centre = [mix(centre0[0], centre1[0]), mix(centre0[1], centre1[1])];
    let sway = [frame.sway[0] * stage.scale, frame.sway[1] * stage.scale];
    let middle = [
        p.x + centre[0] * p.w + sway[0],
        p.y + centre[1] * p.h + sway[1] + frame.climb * p.h,
    ];
    let jets = if jets_on { frame.jets } else { 0.0 };
    draw_ship(out, frame, p, middle, centre0, turn, scale, jets, 0.0);
}

/// The second ship: the first one drawn again, smaller and turned, with its
/// own shadow and jets.
fn second_ship(out: &mut Vec<Layer>, frame: &Frame, stage: &Stage, p: Rect, jets_on: bool) {
    let flight = Places::get().frame(Scene::Flight);
    let Some((turn0, centre0)) = heading(flight) else {
        return;
    };
    let at = |[x, y]: [f32; 2]| [x * flight.size[0] as f32, y * flight.size[1] as f32];
    let (_, a, b) = FIRST_SHIP;
    let (two, c, d) = SECOND_SHIP;
    let (a, b, c, d) = (at(a), at(b), at(c), at(d));
    let length = |u: [f32; 2], v: [f32; 2]| (v[0] - u[0]).hypot(v[1] - u[1]);
    let scale = length(c, d) / length(a, b);
    let extra = (d[1] - c[1]).atan2(d[0] - c[0]) - (b[1] - a[1]).atan2(b[0] - a[0]);
    let sway = [
        frame.sway[1] * stage.scale * 0.8,
        frame.sway[0] * stage.scale * 0.8,
    ];
    let middle = [
        p.x + two[0] * p.w + sway[0],
        p.y + two[1] * p.h + sway[1] + frame.climb * p.h,
    ];
    let jets = if jets_on { frame.jets } else { 0.0 };
    draw_ship(
        out,
        frame,
        p,
        middle,
        centre0,
        turn0 + extra,
        scale,
        jets,
        0.7,
    );
}

/// The ship of the flight layer at heading 0, turned by `turn` and scaled by
/// `scale` around its middle, which lands on `middle`.
#[allow(clippy::too_many_arguments)]
fn draw_ship(
    out: &mut Vec<Layer>,
    frame: &Frame,
    p: Rect,
    middle: [f32; 2],
    centre0: [f32; 2],
    turn: f32,
    scale: f32,
    jets: f32,
    phase: f32,
) {
    let flight = Places::get().frame(Scene::Flight);
    // A rectangle given in shares of the flight picture, moved so that the
    // ship's middle lands on `middle`, then scaled and turned around it.
    let lay = |share: [f32; 4]| {
        let r = p.part(share);
        let c = [p.x + centre0[0] * p.w, p.y + centre0[1] * p.h];
        let x = middle[0] + (r.x - c[0]) * scale;
        let y = middle[1] + (r.y - c[1]) * scale;
        Rect::new(x, y, r.w * scale, r.h * scale)
    };
    let (sin, cos) = turn.sin_cos();
    let point = |share: [f32; 2]| {
        let c = [p.x + centre0[0] * p.w, p.y + centre0[1] * p.h];
        let (dx, dy) = (
            (p.x + share[0] * p.w - c[0]) * scale,
            (p.y + share[1] * p.h - c[1]) * scale,
        );
        [
            middle[0] + dx * cos - dy * sin,
            middle[1] + dx * sin + dy * cos,
        ]
    };
    let shadow = lay(place(flight, "flight-shadow"));
    let mut shade = Layer::scene("flight-shadow", shadow, p).blend(Blend::Multiply);
    shade.effect = Effect::Shade;
    // The shadow lies on the ground: it does not climb with the ship.
    let down = frame.climb * p.h;
    shade.quad = turned(shadow, middle, turn).map(|[x, y]| [x, y - down]);
    shade.to_uv = to_uv(shade.quad, [0.0, 0.0, 1.0, 1.0]);
    shade.tinted = false;
    out.push(shade.opacity(1.0 - (frame.climb / 0.6).clamp(0.0, 1.0)));
    if jets > 0.0 {
        let share = speed_share(frame.speed);
        let (Some(nose), Some(stern)) =
            (anchor(flight, "ship0.nose"), anchor(flight, "ship0.stern"))
        else {
            return;
        };
        let (n, s) = (point(nose), point(stern));
        let len = (s[0] - n[0]).hypot(s[1] - n[1]).max(1.0);
        let along = [(s[0] - n[0]) / len, (s[1] - n[1]) / len];
        for (i, nozzle) in NOZZLES.iter().enumerate() {
            let Some(at) = anchor(flight, &format!("ship0.{nozzle}")) else {
                continue;
            };
            let rear = i >= 2;
            let base = if rear { 0.11 } else { 0.07 };
            let length = base * p.w * scale * (0.55 + 0.55 * share);
            let width = 0.040 * p.w * scale;
            out.push(jet(
                "jet-above",
                point(at),
                along,
                width,
                length,
                jets,
                frame.time + phase,
                p,
            ));
        }
    }
    let ship = lay(place(flight, "flight-ship"));
    let mut layer = Layer::scene("flight-ship", ship, p);
    layer.quad = turned(ship, middle, turn);
    layer.to_uv = to_uv(layer.quad, [0.0, 0.0, 1.0, 1.0]);
    out.push(layer);
}

/// The user's photos in their white cards, lying on the prints of the ramp,
/// then going up the ramp into the hold.
fn photos(out: &mut Vec<Layer>, frame: &Frame, stage: &Stage, view: &View, p: Rect) {
    let door = anchor(view, "door").unwrap_or([0.44, 0.35]);
    let door = [p.x + door[0] * p.w, p.y + door[1] * p.h];
    let float = 2.0 * stage.scale * frame.steam * (frame.time * 1.3).sin();
    for (i, name) in PRINTS
        .iter()
        .enumerate()
        .take(usize::from(frame.print_count))
    {
        let Some(aspect) = stage.photos[i] else {
            continue;
        };
        let Some(quad) = view.quads.get(*name) else {
            continue;
        };
        let (arrived, up) = frame.prints[i];
        if arrived <= 0.0 || up >= 1.0 {
            continue;
        }
        let mut quad = quad.map(|[x, y]| [p.x + x * p.w, p.y + y * p.h]);
        let middle = [
            quad.iter().map(|c| c[0]).sum::<f32>() / 4.0,
            quad.iter().map(|c| c[1]).sum::<f32>() / 4.0,
        ];
        // It falls in from a little above, larger; it goes to the door,
        // smaller.
        let drop = (1.0 - arrived) * 0.06 * p.h;
        let grow = 1.0 + 0.15 * (1.0 - arrived) - 0.7 * up;
        let to = [
            middle[0] + (door[0] - middle[0]) * up,
            middle[1] + (door[1] - middle[1]) * up - drop + float * (1.0 - up),
        ];
        for corner in &mut quad {
            corner[0] = to[0] + (corner[0] - middle[0]) * grow;
            corner[1] = to[1] + (corner[1] - middle[1]) * grow;
        }
        let layer = Layer {
            fade: [p.y, p.h],
            ..Layer::new(Texture::Photo(i), quad, [0.0, 0.0, 1.0, 1.0])
        }
        .effect(Effect::Photo, [0.045, aspect, 0.75, 0.0])
        .opacity(arrived * (1.0 - up));
        out.push(layer);
    }
}

/// One crate for one parcel that waits, two for more.
fn crates(out: &mut Vec<Layer>, stage: &Stage, view: &View, p: Rect) {
    let names: &[&'static str] = match stage.crates {
        0 => &[],
        1 => &["waiting-crate-1"],
        _ => &["waiting-crate-1", "waiting-crate-2"],
    };
    for name in names {
        out.push(Layer::scene(name, p.part(place(view, name)), p));
    }
}

/// The lights of the devices and the beads toward them, in flight; the light
/// over the terrace in the arrival.
fn lights(out: &mut Vec<Layer>, frame: &Frame, stage: &Stage) {
    let places = Places::get();
    let lamp = stage.lamp;
    let k = stage.scale;
    for scene in [Scene::Flight, Scene::Arrival] {
        let weight = frame.weight(scene);
        let Some(p) = stage.picture(scene).filter(|_| weight > 0.0) else {
            continue;
        };
        let p = grown(p, frame.grow);
        let view = places.frame(scene);
        let mut pairs = Vec::new();
        if let (Some(light), Some(nose)) = (anchor(view, "light"), anchor(view, "nose")) {
            pairs.push((light, nose, true));
        }
        if scene == Scene::Flight && frame.ships > 1 {
            pairs.push((SECOND_LIGHT.0, SECOND_LIGHT.1, false));
        }
        for (light, nose, followed) in pairs {
            let at = |[x, y]: [f32; 2]| [p.x + x * p.w, p.y + y * p.h];
            let (light, nose) = (at(light), at(nose));
            let way = [light[0] - nose[0], light[1] - nose[1]];
            let still = way[0].hypot(way[1]).max(1.0);
            // In the arrival the light stands over the terrace. A still has
            // its light where the picture was rendered.
            let live = frame
                .shown
                .iter()
                .find(|shown| shown.scene == scene)
                .map_or(0.0, |shown| shown.live);
            // Only the light of the transfer the scene follows comes nearer.
            // The window draws the lights of a flight over its veils; here
            // are their beads, and the light over the terrace.
            let (reach, beads) = if scene == Scene::Flight {
                let reach = if followed {
                    still + (frame.light.0 * k - still) * live
                } else {
                    still
                };
                (reach, frame.beads)
            } else {
                let radius = (4.6 + 4.4 * frame.lamp) * k;
                let spot = [nose[0] + way[0], nose[1] + way[1]];
                for (r, strength) in [(62.0 * k, 0.45), (17.0 * k, 0.7), (radius, 2.0)] {
                    out.push(glow(spot, r, lamp, strength * weight));
                }
                (still, 0.0)
            };
            let dir = [way[0] / still, way[1] / still];
            // Beads every 18 points along what is left of the way, none under 40.
            if beads > 0.0 && reach > 40.0 * k {
                let step = 18.0 * k;
                let count = (reach / step).floor() as usize;
                let phase = (frame.way * 0.6 / 18.0).fract();
                for i in 0..count {
                    let part = (i as f32 + phase) / count as f32;
                    let on = (part / 0.15).min((1.0 - part) / 0.12).clamp(0.0, 1.0);
                    if on <= 0.0 {
                        continue;
                    }
                    let place = [
                        nose[0] + dir[0] * reach * part,
                        nose[1] + dir[1] * reach * part,
                    ];
                    let size = (1.7 + 1.3 * part) * k;
                    out.push(glow(place, size * 2.2, lamp, 1.6 * on * beads * weight));
                }
            }
        }
    }
}

/// A round glow of `colour`.
fn glow(at: [f32; 2], radius: f32, colour: [f32; 3], strength: f32) -> Layer {
    let side = radius * 2.6;
    let r = Rect::new(at[0] - side, at[1] - side, side * 2.0, side * 2.0);
    Layer::new(Texture::None, corners(r), [0.0, 0.0, 1.0, 1.0])
        .effect(Effect::Glow, [2.6, 0.0, 0.0, 0.0])
        .blend(Blend::Screen)
        .colour_of([colour[0], colour[1], colour[2], strength.clamp(0.0, 4.0)])
}

/// The dust of a take-off: rolls of it rise from the bottom, row over row,
/// until they close the window.
fn dust(out: &mut Vec<Layer>, frame: &Frame, stage: &Stage) {
    let dust = frame.dust;
    if dust <= 0.0 {
        return;
    }
    let [w, h] = stage.size;
    // A little darker than the dust of the film, so that the quiet words of
    // the journey stay readable over it (measured in app::shots).
    let light = [0.80, 0.69, 0.67];
    let dark = [0.36, 0.22, 0.24];
    let base = [0.58, 0.45, 0.44];
    // Rows of rolls, the lowest first, each a little higher than the one
    // before; at full dust the last one is over the top of the window.
    let rows = 6;
    let band = h * 0.42;
    let rise = dust * (h + band * 1.2);
    let mut lowest_middle = h;
    let start = out.len();
    for row in 0..rows {
        let top = h - rise + row as f32 * band * 0.55;
        if top >= h {
            continue;
        }
        let (name, speed) = if row % 2 == 0 {
            ("dust-near", -0.035)
        } else {
            ("dust-far", 0.02)
        };
        let r = Rect::new(0.0, top, w, band);
        let across = w / (band * 1024.0 / 233.0);
        let shift = frame.time * speed + row as f32 * 0.37;
        let mut layer = Layer::new(
            Texture::Named(name),
            corners(r),
            [shift, 0.0, shift + across, 1.0],
        );
        layer.repeat = true;
        layer.effect = Effect::Dust;
        layer.colour = [light[0], light[1], light[2], 1.0];
        layer.more = [dark[0], dark[1], dark[2], 0.0];
        layer.tinted = true;
        out.push(layer);
        lowest_middle = lowest_middle.min(top + band * 0.55);
    }
    // Under the rolls the dust is whole.
    if lowest_middle < h {
        let below = Rect::new(0.0, lowest_middle, w, h - lowest_middle);
        out.insert(
            start,
            Layer::new(Texture::None, corners(below), [0.0, 0.0, 1.0, 1.0])
                .effect(Effect::Solid, [0.0; 4])
                .colour_of([base[0], base[1], base[2], 1.0])
                .tint(),
        );
    }
}

/// Four smooth noises that repeat, 256 by 256, one in each channel: what the
/// shader pulls the vapour and shakes the jets with. Made the same way each
/// time, with no picture to carry.
pub fn noise() -> (u32, u32, Vec<u8>) {
    let n = 256usize;
    let mut out = vec![0u8; n * n * 4];
    for channel in 0..4 {
        let mut field = vec![0f32; n * n];
        let mut seed = 77 + channel as u32 * 1013;
        for (cells, gain) in [(8usize, 1.0f32), (16, 0.5), (32, 0.25), (64, 0.12)] {
            let grid: Vec<f32> = (0..cells * cells)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    (seed % 10_000) as f32 / 1e4
                })
                .collect();
            let at = |i: usize, j: usize| grid[(j % cells) * cells + i % cells];
            let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
            for y in 0..n {
                for x in 0..n {
                    let u = x as f32 * cells as f32 / n as f32;
                    let v = y as f32 * cells as f32 / n as f32;
                    let (i, j) = (u as usize, v as usize);
                    let (a, b) = (smooth(u.fract()), smooth(v.fract()));
                    let top = at(i, j) * (1.0 - a) + at(i + 1, j) * a;
                    let bottom = at(i, j + 1) * (1.0 - a) + at(i + 1, j + 1) * a;
                    field[y * n + x] += gain * (top * (1.0 - b) + bottom * b);
                }
            }
        }
        let (low, high) = field
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        for (i, v) in field.iter().enumerate() {
            out[i * 4 + channel] = ((v - low) / (high - low).max(1e-6) * 255.0) as u8;
        }
    }
    (n as u32, n as u32, out)
}

/// The pictures a frame reads, to have them on the card in time.
pub fn textures(layers: &[Layer]) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = Vec::new();
    for layer in layers {
        if let Texture::Named(name) = layer.texture
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    names
}

/// The pictures a scene may read while it is alive, beyond its still.
pub fn needs(scene: Scene) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = scene.layers().to_vec();
    match scene {
        Scene::Ramp => names.extend(["ramp-closed", "ramp-fire", "jet", "dust-near", "dust-far"]),
        Scene::Landing => names.push("jet"),
        Scene::Arrival => names.push("jet-above"),
        _ => {}
    }
    names.push(scene.still());
    names.retain(|name| *name != "still-waiting" || scene == Scene::Waiting);
    names
}

#[cfg(test)]
mod tests;
