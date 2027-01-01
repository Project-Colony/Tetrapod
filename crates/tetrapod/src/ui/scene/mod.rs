//! The scene under the interface: the picture of the ship and its world. The
//! graphics card draws it from its layers and moves it ([`card`]); without one,
//! with reduced motion and in high contrast it is a still, painted once for
//! each size of the window and each theme. Here also the veils that keep the
//! words readable, and what lies on the ground (the shadows of the plates, the
//! ring of light, the user's own files).

pub mod card;
mod either;
pub mod pictures;

pub use either::either;

use super::deck::{Deck, Head};
use super::icons::{self, Icon};
use super::look::{Look, mix};
use colony_ui::theme::active_palette;
use iced::widget::canvas::{self, Frame, Geometry, Path};
use iced::widget::image::Handle;
use iced::widget::{container, image, space};
use iced::{
    Color, ContentFit, Element, Length, Point, Radians, Rectangle, Renderer, Size, Theme, Vector,
    border, gradient, mouse,
};
use std::sync::{Arc, Mutex, PoisonError};
use tetrapod_scene::{Light, Picture, Placed, Scene, Tint};

/// What a painted still depends on.
#[derive(Debug, Clone, PartialEq)]
struct Key {
    scene: Scene,
    light: Light,
    width: u32,
    height: u32,
    tint: Tint,
    ground: [u8; 3],
    placed: Placed,
    bare: bool,
}

/// The stills painted last, for a window that goes from one scene to another.
static PAINTED: Mutex<Vec<(Key, Handle)>> = Mutex::new(Vec::new());
const KEPT: usize = 3;

/// A picture once decoded, about 9 MB, and which one it is.
type Decoded = ((Scene, Light, bool), Arc<Picture>);

static DECODED: Mutex<Vec<Decoded>> = Mutex::new(Vec::new());

fn bytes(color: Color) -> [u8; 3] {
    let [r, g, b, _] = color.into_rgba8();
    [r, g, b]
}

/// How a still is shown: as it is, without its ship, or without its ship and
/// in red.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shade {
    #[default]
    Plain,
    /// The terrace of a device, seen from above, with no ship over it.
    Bare,
    /// The same in red: a device took the name of a known one.
    Alarm,
}

impl Shade {
    fn is_bare(self) -> bool {
        self != Shade::Plain
    }
}

/// The layers that make the terrace without the ship: the ground seen from
/// above, the creek over it, the terrace.
const TERRACE: [&str; 3] = ["flight-ground", "flight-creek", "flight-terrace"];

fn picture(scene: Scene, light: Light, bare: bool) -> Option<Arc<Picture>> {
    // Only the arrival has its ship apart from its ground.
    let bare = bare && scene == Scene::Arrival;
    let mut decoded = DECODED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, picture)) = decoded.iter().find(|(key, _)| *key == (scene, light, bare)) {
        return Some(picture.clone());
    }
    let made = if bare {
        terrace(light)
    } else {
        Picture::still(scene, light)
    };
    match made {
        Ok(picture) => {
            let picture = Arc::new(picture);
            decoded.push(((scene, light, bare), picture.clone()));
            Some(picture)
        }
        Err(error) => {
            // The window still works on the plain ground colour.
            tracing::warn!("the picture of the scene could not be read: {error}");
            None
        }
    }
}

/// The terrace of the arrival without the ship, put together from its layers
/// as the graphics card does: each over the one before, at its place.
fn terrace(light: Light) -> Result<Picture, tetrapod_scene::Error> {
    let frame = tetrapod_scene::Places::get().frame(Scene::Arrival);
    let layer = |name: &str| -> Result<(Picture, [f32; 4]), tetrapod_scene::Error> {
        let bytes = tetrapod_scene::assets::get(light, name)
            .ok_or_else(|| tetrapod_scene::Error::Missing(name.to_owned()))?;
        let place = frame
            .layers
            .get(name)
            .copied()
            .unwrap_or([0.0, 0.0, 1.0, 1.0]);
        Ok((Picture::decode(bytes)?, place))
    };
    let (mut under, _) = layer(TERRACE[0])?;
    let (width, height) = (under.width as usize, under.height as usize);
    for name in &TERRACE[1..] {
        let (over, [x0, y0, x1, y1]) = layer(name)?;
        let (left, top) = (x0 * width as f32, y0 * height as f32);
        let (w, h) = ((x1 - x0) * width as f32, (y1 - y0) * height as f32);
        let first_row = top.max(0.0) as usize;
        let last_row = ((top + h).ceil() as usize).min(height);
        let first_column = left.max(0.0) as usize;
        let last_column = ((left + w).ceil() as usize).min(width);
        for y in first_row..last_row {
            let v = ((y as f32 + 0.5 - top) / h * over.height as f32) as usize;
            let v = v.min(over.height as usize - 1);
            for x in first_column..last_column {
                let u = ((x as f32 + 0.5 - left) / w * over.width as f32) as usize;
                let u = u.min(over.width as usize - 1);
                let from = (v * over.width as usize + u) * 4;
                let alpha = f32::from(over.rgba[from + 3]) / 255.0;
                if alpha <= 0.0 {
                    continue;
                }
                let to = (y * width + x) * 4;
                for c in 0..3 {
                    let a = f32::from(under.rgba[to + c]);
                    let b = f32::from(over.rgba[from + c]);
                    under.rgba[to + c] = (a + (b - a) * alpha).round() as u8;
                }
            }
        }
    }
    Ok(under)
}

/// The tint of the stills in this theme, or the red of a device that took the
/// name of a known one.
pub fn tint(look: &Look, shade: Shade) -> Tint {
    if shade == Shade::Alarm && !look.strong {
        Tint::toward(bytes(look.error), 0.55)
    } else {
        Tint::new(look.mode, bytes(active_palette().bg_primary))
    }
}

/// The still of `scene` at the size of the window in pixels, `scale` pixels a
/// point, in red for `alarm`. `None` when there is only the ground colour to
/// show.
pub fn painted(look: &Look, deck: &Deck, scene: Scene, scale: f32, shade: Shade) -> Option<Handle> {
    let placed = deck.place(scene);
    if placed == Placed::Ground {
        return None;
    }
    let placed = match placed {
        Placed::Picture(rect) => Placed::Picture(rect.scaled(scale)),
        Placed::Sky(rect) => Placed::Sky(rect.scaled(scale)),
        Placed::Ground => Placed::Ground,
    };
    let light = look.mode.light();
    let key = Key {
        scene,
        light,
        width: (deck.window.width * scale).round().max(1.0) as u32,
        height: (deck.window.height * scale).round().max(1.0) as u32,
        tint: tint(look, shade),
        ground: bytes(look.ground),
        placed,
        bare: shade.is_bare(),
    };
    let mut painted = PAINTED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(at) = painted.iter().position(|(known, _)| *known == key) {
        let found = painted.remove(at);
        let handle = found.1.clone();
        painted.push(found);
        return Some(handle);
    }
    let picture = picture(scene, light, key.bare)?;
    let pixels = tetrapod_scene::paint(
        &picture, key.width, key.height, key.placed, key.tint, key.ground,
    );
    let handle = Handle::from_rgba(key.width, key.height, pixels);
    if painted.len() >= KEPT {
        painted.remove(0);
    }
    painted.push((key, handle.clone()));
    Some(handle)
}

/// The still over the whole window, or nothing over the ground colour.
pub fn still<'a, Message: 'a>(
    look: &Look,
    deck: &Deck,
    scene: Scene,
    scale: f32,
    shade: Shade,
) -> Element<'a, Message> {
    match painted(look, deck, scene, scale, shade) {
        Some(handle) => image(handle)
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Fill)
            .into(),
        None => space().width(Length::Fill).height(Length::Fill).into(),
    }
}

/// A layer cut from a render, tinted as the still under it, and where it lies
/// on its picture, in shares.
type Patch = ((&'static str, Light, Tint, [u8; 3]), Handle);

static PATCHES: Mutex<Vec<Patch>> = Mutex::new(Vec::new());
const KEPT_PATCHES: usize = 6;

/// The picture of `layer` of `scene`, tinted and faded as the still would be at
/// its place, with the rectangle of the window it covers. It lies over the
/// still as it lay over the render.
pub fn patch(
    look: &Look,
    deck: &Deck,
    scene: Scene,
    layer: &'static str,
) -> Option<(Rectangle, Handle)> {
    let Placed::Picture(picture) = deck.place(scene) else {
        return None;
    };
    let frame = tetrapod_scene::Places::get().frame(scene);
    let [x0, y0, x1, y1] = *frame.layers.get(layer)?;
    let [left, top] = picture.at([x0, y0]);
    let [right, bottom] = picture.at([x1, y1]);
    let rect = Rectangle::new(Point::new(left, top), Size::new(right - left, bottom - top));
    let light = look.mode.light();
    let key = (layer, light, tint(look, Shade::Plain), bytes(look.ground));
    let mut patches = PATCHES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, handle)) = patches.iter().find(|(known, _)| *known == key) {
        return Some((rect, handle.clone()));
    }
    let bytes = tetrapod_scene::assets::get(light, layer)?;
    let decoded = match Picture::decode(bytes) {
        Ok(decoded) => decoded,
        Err(error) => {
            tracing::warn!("a layer of the scene could not be read: {error}");
            return None;
        }
    };
    let (_, tint, ground) = (key.0, key.2, key.3);
    let ground = ground.map(|c| f32::from(c) / 255.0);
    let (width, height) = (decoded.width as usize, decoded.height as usize);
    let mut rgba = decoded.rgba;
    for y in 0..height {
        // Its share of the height of the picture, for the fade at the bottom.
        let share = y0 + (y as f32 + 0.5) / height as f32 * (y1 - y0);
        let cover = tetrapod_scene::fade(share);
        for x in 0..width {
            let at = (y * width + x) * 4;
            let p = [0, 1, 2].map(|c| f32::from(rgba[at + c]) / 255.0);
            let p = tint.apply(p);
            for c in 0..3 {
                let v = p[c] + (ground[c] - p[c]) * cover;
                rgba[at + c] = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    let handle = Handle::from_rgba(decoded.width, decoded.height, rgba);
    if patches.len() >= KEPT_PATCHES {
        patches.remove(0);
    }
    patches.push((key, handle.clone()));
    Some((rect, handle))
}

/// The crates of the waiting view: one for one parcel, two for more.
pub fn crates(look: &Look, deck: &Deck, parcels: usize) -> Vec<(Rectangle, Handle)> {
    let names: &[&'static str] = match parcels {
        0 => &[],
        1 => &["waiting-crate-1"],
        _ => &["waiting-crate-1", "waiting-crate-2"],
    };
    names
        .iter()
        .filter_map(|name| patch(look, deck, Scene::Waiting, name))
        .collect()
}

/// The light of the second device of a flight and the nose of its ship, in
/// shares of the flight picture. The still has one ship; the renders of the
/// approved "En route" put the second one here (`light2`, `nose2` of
/// `tetrapod-ship/pc/out/route.json`).
pub use tetrapod_scene::draw::SECOND_LIGHT;
use tetrapod_scene::draw::{FIRST_SHIP, SECOND_SHIP};

/// A picture drawn turned around its middle.
#[derive(Debug, Clone)]
pub struct Turned {
    pub rect: Rectangle,
    pub turn: f32,
    pub handle: Handle,
}

impl Turned {
    pub fn draw(&self, frame: &mut Frame) {
        let image = canvas::Image::new(self.handle.clone()).rotation(Radians(self.turn));
        frame.draw_image(self.rect, image);
    }
}

/// The second ship of a flight: the picture of the first one, smaller and
/// turned, where the approved picture has it. Without its jets, which the
/// still has only for the first one.
pub fn second_ship(look: &Look, deck: &Deck) -> Option<Turned> {
    let (rect, handle) = patch(look, deck, Scene::Flight, "flight-ship")?;
    let Placed::Picture(picture) = deck.place(Scene::Flight) else {
        return None;
    };
    let at = |share: [f32; 2]| {
        let [x, y] = picture.at(share);
        Point::new(x, y)
    };
    let (one, one_left, one_right) = FIRST_SHIP;
    let (two, two_left, two_right) = SECOND_SHIP;
    let (one, two) = (at(one), at(two));
    let (a, b) = (at(one_left), at(one_right));
    let (c, d) = (at(two_left), at(two_right));
    let scale = c.distance(d) / a.distance(b);
    let turn = (d.y - c.y).atan2(d.x - c.x) - (b.y - a.y).atan2(b.x - a.x);
    // The middle of the picture of the ship, from the middle of the ship.
    let middle = rect.center();
    let (dx, dy) = ((middle.x - one.x) * scale, (middle.y - one.y) * scale);
    let (sin, cos) = turn.sin_cos();
    let centre = Point::new(two.x + dx * cos - dy * sin, two.y + dx * sin + dy * cos);
    let size = Size::new(rect.width * scale, rect.height * scale);
    Some(Turned {
        rect: Rectangle::new(
            Point::new(centre.x - size.width / 2.0, centre.y - size.height / 2.0),
            size,
        ),
        turn,
        handle,
    })
}

/// How much of the veil colour lies over the picture at `y`, by the stops of a
/// veil (place in points, part), straight between them.
#[cfg(test)]
pub fn alpha(stops: &[(f32, f32)], y: f32) -> f32 {
    let Some(&(first, start)) = stops.first() else {
        return 0.0;
    };
    if y <= first {
        return start;
    }
    for pair in stops.windows(2) {
        let ((a, from), (b, to)) = (pair[0], pair[1]);
        if y <= b {
            let part = if b > a { (y - a) / (b - a) } else { 1.0 };
            return from + (to - from) * part;
        }
    }
    stops.last().map_or(0.0, |(_, last)| *last)
}

/// The darkening behind the name or the headline, at the top.
pub fn top(deck: &Deck, head: Head) -> Vec<(f32, f32)> {
    let height = deck.px(match head {
        Head::Name => 132.0,
        Head::News => 168.0,
    });
    // The small window has the sun of the wide picture behind its first lines.
    let strength = match (head, deck.small) {
        (_, true) => 0.66,
        (Head::Name, false) => 0.45,
        (Head::News, false) => 0.5,
    };
    [
        (0.0, 1.0),
        (0.45, 0.97),
        (0.65, 0.72),
        (0.85, 0.22),
        (1.0, 0.0),
    ]
    .map(|(at, part)| (at * height, part * strength))
    .to_vec()
}

/// The night under the plates and the footer, at the bottom.
pub fn bottom(deck: &Deck) -> Vec<(f32, f32)> {
    let from = deck.veil_from;
    let length = deck.window.height - from;
    let stops: [(f32, f32); 5] = if deck.small {
        [
            (0.0, 0.0),
            (0.157, 0.45),
            (0.371, 0.80),
            (0.6, 0.90),
            (1.0, 0.96),
        ]
    } else {
        [
            (0.0, 0.0),
            (0.233, 0.36),
            (0.433, 0.72),
            (0.733, 0.90),
            (1.0, 0.96),
        ]
    };
    stops.map(|(at, part)| (from + at * length, part)).to_vec()
}

/// A veil over the part of the window from `from` to `to`.
fn veil<'a, Message: 'a>(color: Color, stops: &[(f32, f32)]) -> Option<Element<'a, Message>> {
    let (&(from, _), &(to, _)) = (stops.first()?, stops.last()?);
    let length = (to - from).max(1.0);
    let mut line = gradient::Linear::new(Radians(std::f32::consts::PI));
    for (at, part) in stops {
        line = line.add_stop((at - from) / length, Color { a: *part, ..color });
    }
    let shade = container(space().width(Length::Fill).height(length)).style(move |_theme| {
        container::Style {
            background: Some(iced::Background::Gradient(line.into())),
            ..container::Style::default()
        }
    });
    Some(iced::widget::pin(shade).y(from).width(Length::Fill).into())
}

/// What keeps the words readable over the picture: a darkening from the top,
/// one from the bottom, one from the left to the right edge, each by its stops.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Veils {
    pub top: Vec<(f32, f32)>,
    pub bottom: Vec<(f32, f32)>,
    pub side: Vec<(f32, f32)>,
    /// The lamps of a scene where nobody answers are dimmed.
    pub quiet: bool,
}

/// The same, drawn.
pub fn veils<'a, Message: 'a>(look: &Look, veils: &Veils) -> Vec<Element<'a, Message>> {
    let color = look.veil;
    let whole = |part: f32| -> Element<'a, Message> {
        container(space().width(Length::Fill).height(Length::Fill))
            .style(move |_theme| container::Style {
                background: Some(Color { a: part, ..color }.into()),
                ..container::Style::default()
            })
            .into()
    };
    let mut drawn = Vec::new();
    if look.strong {
        drawn.push(whole(0.88));
        return drawn;
    }
    if veils.quiet {
        drawn.push(whole(0.3));
    }
    drawn.extend(veil(color, &veils.top));
    drawn.extend(veil(color, &veils.bottom));
    drawn.extend(across(color, &veils.side));
    drawn
}

/// A veil from the left to the right.
fn across<'a, Message: 'a>(color: Color, stops: &[(f32, f32)]) -> Option<Element<'a, Message>> {
    let (&(from, _), &(to, _)) = (stops.first()?, stops.last()?);
    let length = (to - from).max(1.0);
    let mut line = gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_2));
    for (at, part) in stops {
        line = line.add_stop((at - from) / length, Color { a: *part, ..color });
    }
    let shade = container(space().width(length).height(Length::Fill)).style(move |_theme| {
        container::Style {
            background: Some(iced::Background::Gradient(line.into())),
            ..container::Style::default()
        }
    });
    Some(iced::widget::pin(shade).x(from).height(Length::Fill).into())
}

/// One of the user's files on the ground, before it leaves: its picture, or
/// the drawing of its kind.
#[derive(Debug, Clone)]
pub struct Print {
    pub centre: Point,
    pub size: Size,
    pub turn: f32,
    pub picture: Option<Handle>,
    pub icon: Icon,
}

/// The places of the files on the ground of the ramp, the front ones first.
const PRINTS: [&str; 5] = ["mer", "chemin", "facade", "champ", "tasse"];

/// Where the files lie on the ground of `scene`, in the window: up to five.
pub fn prints(deck: &Deck, scene: Scene) -> Vec<(Point, Size, f32)> {
    let frame = tetrapod_scene::Places::get().frame(scene);
    let Placed::Picture(picture) = deck.place(scene) else {
        return Vec::new();
    };
    let point = |[x, y]: [f32; 2]| {
        let [x, y] = picture.at([x, y]);
        Point::new(x, y)
    };
    PRINTS
        .iter()
        .filter_map(|name| frame.quads.get(*name))
        .map(|quad| {
            let [a, b, c, d] = quad.map(point);
            let centre = Point::new((a.x + b.x + c.x + d.x) / 4.0, (a.y + b.y + c.y + d.y) / 4.0);
            let width = f32::midpoint(a.distance(b), d.distance(c));
            let height = f32::midpoint(a.distance(d), b.distance(c));
            let turn = (b.y - a.y).atan2(b.x - a.x);
            (centre, Size::new(width, height), turn)
        })
        .collect()
}

/// What lies on the ground under the interface.
pub struct Ground {
    pub look: Look,
    /// The plates, with those that glow.
    pub plates: Vec<(Rectangle, bool)>,
    pub ring: Option<Point>,
    /// The darkening behind the head.
    pub head: Option<(Point, Size)>,
    pub prints: Vec<Print>,
    /// Pictures cut from the renders, over the still: the crates.
    pub patches: Vec<(Rectangle, Handle)>,
    /// The graphics card may draw the scene: on it, the photos and the crates
    /// are its own, in their places on the ground.
    pub card: bool,
}

impl<Message> canvas::Program<Message> for Ground {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let look = &self.look;
        let on_card = self.card && matches!(renderer, Renderer::Primary(_));
        if !on_card {
            for (rect, handle) in &self.patches {
                frame.draw_image(*rect, canvas::Image::new(handle.clone()));
            }
        }
        let light = look.ground.r + look.ground.g + look.ground.b > 1.5;
        for (plate, hot) in &self.plates {
            shadow(&mut frame, look, *plate, *hot, light);
        }
        if let Some((middle, half)) = self.head.filter(|_| !look.strong) {
            calm(&mut frame, look.veil, middle, half, HEAD_CALM);
        }
        if let Some(ring) = self.ring {
            calm(
                &mut frame,
                look.veil,
                ring,
                Size::new(126.0, 38.0),
                RING_CALM,
            );
        }
        for print in &self.prints {
            if on_card && print.picture.is_some() {
                continue;
            }
            lay(&mut frame, look, print);
        }
        vec![frame.into_geometry()]
    }
}

/// The soft shadow of a plate on the ground, warm under one that glows.
fn shadow(frame: &mut Frame, look: &Look, plate: Rectangle, hot: bool, light: bool) {
    let (color, strength) = if hot {
        (look.lamp, 0.45)
    } else if light {
        (mix(look.ground, Color::BLACK, 0.6), 0.25)
    } else {
        (Color::BLACK, 0.6)
    };
    let steps = 6u8;
    for step in 0..steps {
        let grow = f32::from(step) * 3.0;
        let at = Point::new(plate.x + 10.0 - grow, plate.y + 12.0 - grow * 0.6);
        let size = Size::new(
            plate.width - 20.0 + 2.0 * grow,
            plate.height - 8.0 + 1.6 * grow,
        );
        let shape = Path::rounded_rectangle(at, size, border::radius(20.0 + grow));
        let color = Color {
            a: strength / f32::from(steps),
            ..color
        };
        frame.fill(&shape, color);
    }
}

/// How many ellipses make a darkening, and how much each adds for `total` in
/// the middle.
const RINGS: u8 = 8;

fn each(total: f32) -> f32 {
    1.0 - (1.0 - total).powf(1.0 / f32::from(RINGS))
}

/// The darkening behind the words of the ring, and behind the name and the
/// headline, strongest in the middle.
pub const RING_CALM: f32 = 0.78;
pub const HEAD_CALM: f32 = 0.6;

/// Where the darkening behind the head is, and its half size.
pub fn head_calm(deck: &Deck) -> (Point, Size) {
    let k = deck.px(1.0);
    (Point::new(0.0, 20.0 * k), Size::new(640.0 * k, 132.0 * k))
}

/// A darkening around words that lie on bright ground, `total` in the middle.
pub fn calm(frame: &mut Frame, color: Color, middle: Point, half: Size, total: f32) {
    let rings = RINGS;
    for ring in 0..rings {
        let part = 1.0 - f32::from(ring) / f32::from(rings);
        let path = Path::new(|path| {
            path.ellipse(canvas::path::arc::Elliptical {
                center: middle,
                radii: Vector::new(half.width * part, half.height * part),
                rotation: Radians(0.0),
                start_angle: Radians(0.0),
                end_angle: Radians(std::f32::consts::TAU),
            });
        });
        frame.fill(
            &path,
            Color {
                a: each(total),
                ..color
            },
        );
    }
}

/// A file on the ground: a print with a white edge, or a dark card with the
/// drawing of its kind.
fn lay(frame: &mut Frame, look: &Look, print: &Print) {
    let Print {
        centre, size, turn, ..
    } = *print;
    frame.with_save(|frame| {
        frame.translate(Vector::new(centre.x, centre.y));
        frame.rotate(turn);
        let corner = Point::new(-size.width / 2.0, -size.height / 2.0);
        for (offset, alpha) in [(5.0, 0.18), (3.0, 0.22), (1.5, 0.25)] {
            let shade = Path::rounded_rectangle(
                Point::new(corner.x + offset * 0.4, corner.y + offset),
                size,
                border::radius(4.0),
            );
            frame.fill(&shade, Color::from_rgba(0.0, 0.0, 0.0, alpha));
        }
        let card = Path::rounded_rectangle(corner, size, border::radius(3.5));
        match &print.picture {
            Some(picture) => {
                frame.fill(&card, Color::from_rgb8(0xf4, 0xec, 0xe4));
                let edge = (size.width * 0.04).clamp(1.5, 4.0);
                let inside = Rectangle::new(
                    Point::new(corner.x + edge, corner.y + edge),
                    Size::new(size.width - 2.0 * edge, size.height - 2.0 * edge),
                );
                frame.draw_image(inside, canvas::Image::new(picture.clone()));
            }
            None => {
                frame.fill(&card, mix(look.body, Color::BLACK, 0.2));
                let side = (size.width.min(size.height) * 0.42).max(8.0);
                let ink = mix(look.body, Color::WHITE, 0.7);
                icons::draw(frame, print.icon, Point::ORIGIN, side, ink, 1.6);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;
    use crate::i18n::t;
    use crate::ui::deck::{ASCENT, BIG, BODY, HEAD, MID, TITLE};
    use crate::ui::fit::measure;
    use colony_ui::theme::{THEME_FAMILIES, set_active_theme, set_high_contrast};

    #[test]
    fn a_veil_goes_straight_between_its_stops() {
        let stops = [(100.0, 0.0), (200.0, 0.5), (300.0, 1.0)];
        assert_eq!(alpha(&stops, 50.0), 0.0);
        assert!((alpha(&stops, 150.0) - 0.25).abs() < 1e-6);
        assert!((alpha(&stops, 250.0) - 0.75).abs() < 1e-6);
        assert_eq!(alpha(&stops, 400.0), 1.0);
    }

    /// What lies under the texts of a window: the still, then the veils in the
    /// order they are drawn, `scale` pixels a point.
    struct Under {
        pixels: Vec<[f32; 3]>,
        width: usize,
        height: usize,
        scale: f32,
        veil: [f32; 3],
        strong: bool,
        veils: Veils,
        calms: Vec<((Point, Size), f32)>,
    }

    impl Under {
        fn new(look: &Look, deck: &Deck, scene: Scene, head: Head, quiet: bool) -> Self {
            let mut calms = vec![(head_calm(deck), HEAD_CALM)];
            if let Some(ring) = deck.ring(scene).filter(|_| !quiet) {
                calms.push(((ring, Size::new(126.0, 38.0)), RING_CALM));
            }
            let veils = Veils {
                top: super::top(deck, head),
                bottom: super::bottom(deck),
                side: Vec::new(),
                quiet,
            };
            Self::with(look, deck, scene, Shade::Plain, veils, calms, 1.0)
        }

        fn with(
            look: &Look,
            deck: &Deck,
            scene: Scene,
            shade: Shade,
            veils: Veils,
            calms: Vec<((Point, Size), f32)>,
            scale: f32,
        ) -> Self {
            let width = (deck.window.width * scale).round() as usize;
            let height = (deck.window.height * scale).round() as usize;
            let pixels = match painted(look, deck, scene, scale, shade) {
                Some(Handle::Rgba { pixels, .. }) => pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| [0, 1, 2].map(|c| f32::from(p[c]) / 255.0))
                    .collect(),
                _ => vec![[look.ground.r, look.ground.g, look.ground.b]; width * height],
            };
            Self {
                pixels,
                width,
                height,
                scale,
                veil: [look.veil.r, look.veil.g, look.veil.b],
                strong: look.strong,
                veils,
                calms,
            }
        }

        /// What lies at the point `x`, `y` of the window.
        fn at(&self, x: usize, y: usize) -> Option<[f32; 3]> {
            let (px, py) = (
                ((x as f32 + 0.5) * self.scale) as usize,
                ((y as f32 + 0.5) * self.scale) as usize,
            );
            if px >= self.width || py >= self.height {
                return None;
            }
            let mut pixel = *self.pixels.get(py * self.width + px)?;
            let over = |pixel: &mut [f32; 3], part: f32| {
                for c in 0..3 {
                    pixel[c] += (self.veil[c] - pixel[c]) * part;
                }
            };
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            if self.strong {
                over(&mut pixel, 0.88);
                return Some(pixel);
            }
            let veils = &self.veils;
            if veils.quiet {
                over(&mut pixel, 0.3);
            }
            if let (Some(first), Some(last)) = (veils.top.first(), veils.top.last())
                && (first.0..=last.0).contains(&y)
            {
                over(&mut pixel, alpha(&veils.top, y));
            }
            if veils.bottom.first().is_some_and(|first| y >= first.0) {
                over(&mut pixel, alpha(&veils.bottom, y));
            }
            if veils.side.first().is_some_and(|first| x >= first.0) {
                over(&mut pixel, alpha(&veils.side, x));
            }
            for ((middle, half), total) in &self.calms {
                let far = ((x - middle.x) / half.width).hypot((y - middle.y) / half.height);
                for step in 0..RINGS {
                    if far <= 1.0 - f32::from(step) / f32::from(RINGS) {
                        over(&mut pixel, each(*total));
                    }
                }
            }
            Some(pixel)
        }
    }

    fn luminance(c: [f32; 3]) -> f32 {
        let lin = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    }

    /// The contrast of `color` with the most hostile twentieth of what lies
    /// behind a text whose baseline starts at `at`, as the design measured it.
    fn contrast(ground: &Under, at: Point, size: f32, long: f32, color: Color) -> f32 {
        let (x0, x1) = (
            at.x.max(0.0) as usize,
            (at.x + long).min(ground.width as f32 / ground.scale - 1.0) as usize,
        );
        let (y0, y1) = (
            (at.y - 0.74 * size).max(0.0) as usize,
            (at.y + 0.2 * size) as usize,
        );
        let mut under: Vec<f32> = (y0..=y1)
            .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
            .filter_map(|(x, y)| ground.at(x, y).map(luminance))
            .collect();
        under.sort_by(f32::total_cmp);
        if under.is_empty() {
            return f32::MAX;
        }
        let text = luminance([color.r, color.g, color.b]);
        let ratio = |v: f32| (text.max(v) + 0.05) / (text.min(v) + 0.05);
        let at = |part: f32| under[((under.len() - 1) as f32 * part) as usize];
        ratio(at(0.05)).min(ratio(at(0.95)))
    }

    #[test]
    fn every_text_over_the_scene_is_read_in_every_theme() {
        with_globals(|| {
            let mut worst: Vec<(f32, String)> = Vec::new();
            for strong in [false, true] {
                set_high_contrast(strong);
                for (family, variant) in THEME_FAMILIES
                    .iter()
                    .flat_map(|family| family.variants.iter().map(move |v| (family.key, v.key)))
                {
                    set_active_theme(family, variant);
                    let floor = if strong { 7.0 } else { 4.5 };
                    for (width, height, scene, head, empty) in [
                        (1100.0, 720.0, Scene::Home, Head::Name, false),
                        (1100.0, 720.0, Scene::Ramp, Head::News, false),
                        (480.0, 640.0, Scene::Home, Head::Name, false),
                        (480.0, 640.0, Scene::Home, Head::News, true),
                    ] {
                        let window = Size::new(width, height);
                        let look = Look::current(window);
                        let words = look.on_scene();
                        let deck = Deck::new(window, &look);
                        let deck = if empty { deck.empty() } else { deck };
                        let ground = Under::new(&look, &deck, scene, head, empty);
                        let wide =
                            |text: &str, size: f32, font| measure(text, font, size, f32::MAX).width;
                        let mut texts: Vec<(Point, f32, f32, Color, &str)> = Vec::new();
                        let name = if empty { MID } else { TITLE };
                        texts.push((
                            deck.name,
                            name,
                            wide("Tetrapod", name, look.light(false)),
                            words.heading,
                            "name",
                        ));
                        match head {
                            Head::Name => texts.push((
                                deck.line,
                                BODY,
                                wide(t("ready_line"), BODY, look.typo.regular),
                                words.heading,
                                "state",
                            )),
                            Head::News => {
                                let title = if empty {
                                    t("nobody_title")
                                } else {
                                    "5 fichiers"
                                };
                                let long = wide(title, HEAD, look.light(false))
                                    .min(width - deck.headline.x - 20.0);
                                texts.push((deck.headline, HEAD, long, words.heading, "headline"));
                                if !empty {
                                    texts.push((
                                        deck.under_headline,
                                        BODY,
                                        wide("96 Mo", BODY, look.typo.regular),
                                        words.heading,
                                        "size",
                                    ));
                                }
                            }
                        }
                        if let Some(ring) = deck.ring(scene) {
                            let line = t(if scene == Scene::Ramp {
                                "ring_later"
                            } else {
                                "ring_drop"
                            });
                            let long = wide(line, BODY, look.typo.medium);
                            let at = Point::new(ring.x - 6.0 - long / 2.0, ring.y + 0.4);
                            texts.push((at, BODY, long, words.heading, "ring"));
                        }
                        if empty {
                            let at = Point::new(deck.left + 28.0, deck.steps);
                            texts.push((
                                at,
                                BODY,
                                width - deck.left - 60.0,
                                words.heading,
                                "steps",
                            ));
                            let report = Point::new(deck.left, deck.footer);
                            texts.push((
                                report,
                                BODY,
                                wide(t("report_write"), BODY, look.typo.medium),
                                words.lamp_text(),
                                "report",
                            ));
                        } else {
                            let band = Point::new(deck.left, deck.footer);
                            texts.push((
                                band,
                                BODY,
                                deck.right - deck.left,
                                words.heading,
                                "footer",
                            ));
                            texts.push((band, BODY, deck.right - deck.left, words.muted, "keys"));
                        }
                        for (at, size, long, color, what) in texts {
                            let ratio = contrast(&ground, at, size, long, color);
                            if ratio < floor {
                                worst.push((ratio, format!("{family} {variant}{}, {width}x{height} {scene:?}: {what} {ratio:.2}", if strong { " high contrast" } else { "" })));
                            }
                        }
                        let _ = ASCENT;
                    }
                    // The side panel, the journey and the waiting parcels, at half
                    // a pixel a point: the still is painted for each theme.
                    let half = 0.5;
                    let window = Size::new(1100.0, 720.0);
                    let look = Look::current(window);
                    let deck = Deck::new(window, &look);
                    let wide =
                        |text: &str, size: f32, font| measure(text, font, size, f32::MAX).width;
                    let mut check =
                        |ground: &Under, texts: Vec<(Point, f32, f32, Color, &str)>, what: &str| {
                            for (at, size, long, color, text) in texts {
                                let ratio = contrast(ground, at, size, long, color);
                                if ratio < floor {
                                    worst.push((
                                        ratio,
                                        format!(
                                            "{family} {variant}{}, {what}: {text} {ratio:.2}",
                                            if strong { " high contrast" } else { "" }
                                        ),
                                    ));
                                }
                            }
                        };
                    let panel = look.panel();
                    let area = deck.panel;
                    for (width, height) in [(1100.0, 720.0), (480.0, 640.0)] {
                        let window = Size::new(width, height);
                        let look = Look::current(window);
                        let deck = Deck::new(window, &look);
                        let panel = look.panel();
                        let area = deck.panel;
                        let veils = Veils {
                            side: crate::screens::panel::side(&deck),
                            ..Veils::default()
                        };
                        for (scene, shade) in [
                            (Scene::Landing, Shade::Plain),
                            (Scene::Arrival, Shade::Plain),
                            (Scene::Arrival, Shade::Bare),
                            (Scene::Arrival, Shade::Alarm),
                            (Scene::Home, Shade::Plain),
                            (Scene::Waiting, Shade::Plain),
                        ] {
                            let ground = Under::with(
                                &look,
                                &deck,
                                scene,
                                shade,
                                veils.clone(),
                                Vec::new(),
                                half,
                            );
                            let title = area.y + ASCENT * HEAD;
                            let mut texts = vec![
                                (
                                    Point::new(area.x, title),
                                    HEAD,
                                    wide("PC portable", HEAD, look.light(false)),
                                    panel.heading,
                                    "title",
                                ),
                                (
                                    Point::new(area.x, title + 30.0),
                                    MID,
                                    wide("veut vous envoyer 18 fichiers", MID, look.typo.regular)
                                        .min(area.width),
                                    panel.heading,
                                    "under the title",
                                ),
                                (
                                    Point::new(area.x, deck.panel_last),
                                    BODY,
                                    area.width,
                                    panel.muted,
                                    "last line",
                                ),
                            ];
                            let mut line = title + 78.0;
                            while line < deck.panel_foot - 20.0 {
                                texts.push((
                                    Point::new(area.x, line),
                                    BODY,
                                    area.width,
                                    panel.text,
                                    "a line",
                                ));
                                texts.push((
                                    Point::new(area.x, line),
                                    BODY,
                                    area.width,
                                    panel.muted,
                                    "a quiet line",
                                ));
                                texts.push((
                                    Point::new(area.x + area.width - 70.0, line),
                                    BODY,
                                    70.0,
                                    panel.lamp_text(),
                                    "a link",
                                ));
                                line += 34.0;
                            }
                            check(
                                &ground,
                                texts,
                                &format!("{width}x{height} panel over {scene:?} {shade:?}"),
                            );
                        }
                    }
                    let _ = (panel, area);
                    // The journey and the waiting view: the headline, the figures,
                    // the lines and the bottom line.
                    let places = crate::screens::journey::Places::new(&deck);
                    let head = vec![(head_calm(&deck), HEAD_CALM)];
                    let words = look.on_scene();
                    let headline = |texts: &mut Vec<(Point, f32, f32, Color, &'static str)>| {
                        texts.push((
                            deck.headline,
                            HEAD,
                            wide("C’est arrivé", HEAD, look.light(false)),
                            words.heading,
                            "headline",
                        ));
                        texts.push((
                            deck.under_headline,
                            BODY,
                            wide("2 appareils, 1,3 Go", BODY, look.typo.regular),
                            words.heading,
                            "under the headline",
                        ));
                    };
                    for scene in [Scene::Flight, Scene::Arrival, Scene::Landing] {
                        let veils = Veils {
                            top: super::top(&deck, Head::News),
                            bottom: crate::screens::journey::bottom(&deck, scene),
                            ..Veils::default()
                        };
                        let ground = Under::with(
                            &look,
                            &deck,
                            scene,
                            Shade::Plain,
                            veils,
                            head.clone(),
                            half,
                        );
                        let mut texts = Vec::new();
                        headline(&mut texts);
                        for (index, (left, right)) in places.columns.into_iter().enumerate() {
                            let figure = if index == 0 { BIG } else { HEAD };
                            texts.push((
                                Point::new(left, places.figure),
                                figure,
                                wide("62", figure, look.light(true)),
                                words.heading,
                                "figure",
                            ));
                            let speed = wide("12 Mo/s", MID, look.typo.regular);
                            texts.push((
                                Point::new(right - speed, places.speed),
                                MID,
                                speed,
                                words.heading,
                                "speed",
                            ));
                            let soon = wide("encore 1 min", BODY, look.typo.regular);
                            texts.push((
                                Point::new(right - soon, places.figure),
                                BODY,
                                soon,
                                words.muted,
                                "time left",
                            ));
                            texts.push((
                                Point::new(left, places.line),
                                BODY,
                                (right - left) * 0.7,
                                words.heading,
                                "files",
                            ));
                        }
                        texts.push((
                            Point::new(deck.left, places.last),
                            BODY,
                            (deck.right - deck.left) * 0.5,
                            words.muted,
                            "then",
                        ));
                        let leave = wide("Envoyer autre chose", BODY, look.typo.medium);
                        texts.push((
                            Point::new(deck.right - leave, places.last),
                            BODY,
                            leave,
                            words.heading,
                            "send something else",
                        ));
                        check(&ground, texts, &format!("journey over {scene:?}"));
                    }
                    let veils = Veils {
                        top: super::top(&deck, Head::News),
                        bottom: crate::screens::waiting::bottom(&deck),
                        ..Veils::default()
                    };
                    let ground = Under::with(
                        &look,
                        &deck,
                        Scene::Waiting,
                        Shade::Plain,
                        veils,
                        head.clone(),
                        half,
                    );
                    let mut texts = Vec::new();
                    headline(&mut texts);
                    texts.push((
                        Point::new(deck.left, deck.footer),
                        BODY,
                        deck.right - deck.left,
                        words.heading,
                        "bottom line",
                    ));
                    check(&ground, texts, "waiting parcels");
                }
            }
            set_high_contrast(false);
            worst.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut kinds = std::collections::BTreeMap::new();
            for (ratio, what) in &worst {
                let kind = what
                    .split_once(", ")
                    .map_or(what.as_str(), |(_, rest)| rest);
                let kind = kind.rsplit_once(' ').map_or(kind, |(kind, _)| kind);
                let high = if what.contains("high contrast") {
                    " (high contrast)"
                } else {
                    ""
                };
                let entry = kinds
                    .entry(format!("{kind}{high}"))
                    .or_insert((0, f32::MAX));
                entry.0 += 1;
                entry.1 = entry.1.min(*ratio);
            }
            eprintln!("{kinds:#?}");
            let shown: Vec<_> = worst
                .iter()
                .take(12)
                .map(|(_, what)| what.as_str())
                .collect();
            assert!(
                worst.is_empty(),
                "{} texts under the floor, the worst:\n{}",
                worst.len(),
                shown.join("\n")
            );
        });
    }
}
