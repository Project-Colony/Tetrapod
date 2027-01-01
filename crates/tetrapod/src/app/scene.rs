//! The scene in time: what the window tells it after each message, the
//! pictures it reads for the graphics card, and when it keeps to the stills.

use super::{App, Message};
use crate::screens;
use crate::ui::Look;
use crate::ui::deck::Deck;
use crate::ui::scene::card;
use crate::ui::scene::pictures::{self, Mips};
use colony_ui::theme::is_high_contrast;
use iced::Task;
use iced::widget::image::Handle;
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tetrapod_scene::draw::{self, Stage};
use tetrapod_scene::{Light, Scene, Told};

/// Pictures of the scene that were read, or why not.
#[derive(Clone)]
pub struct Read(pub Result<Vec<(&'static str, Arc<Mips>)>, String>);

impl fmt::Debug for Read {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Ok(read) => f
                .debug_list()
                .entries(read.iter().map(|(name, _)| name))
                .finish(),
            Err(error) => write!(f, "{error}"),
        }
    }
}

/// How often a touch of the window is told to the scene, at most.
const TOUCHES: Duration = Duration::from_secs(1);

/// The scenes whose pictures are read ahead: the flight once a device was
/// pressed, so that it is there when the dust opens; the arrival during the
/// flight. Any other change waits for the pictures of where it goes, a few
/// tenths of a second the first time; the texts do not wait.
fn ahead(told: Told) -> &'static [Scene] {
    match told {
        Told::Asking => &[Scene::Flight],
        Told::Flight => &[Scene::Arrival],
        _ => &[],
    }
}

impl App {
    /// Now, on the scene's clock.
    pub fn scene_now(&self) -> Duration {
        #[cfg(test)]
        if let Some(at) = self.scene_at {
            return at;
        }
        card::clock(Instant::now())
    }

    /// A time that does not pass, for the pictures of the tests.
    pub fn scene_fixed(&self) -> Option<Duration> {
        #[cfg(test)]
        return self.scene_at;
        #[cfg(not(test))]
        None
    }

    /// Whether the scene may move at all: not with reduced motion nor in high
    /// contrast, not once its frames were too slow.
    pub fn scene_may_move(&self) -> bool {
        !self.stills_only && colony_ui::effects_enabled() && !is_high_contrast()
    }

    /// Whether the graphics card draws the scene now: it may move, it is not a
    /// tinted terrace, and the pictures of what shows are read.
    pub fn scene_alive(&self, plain: bool) -> bool {
        if !plain || !self.scene_may_move() {
            return false;
        }
        let Some(light) = self.scene_pictures.light else {
            return false;
        };
        let frame = self.play.frame(self.scene_now());
        frame.shown.iter().all(|shown| {
            let names = if shown.live > 0.0 {
                draw::needs(shown.scene)
            } else {
                vec![shown.scene.still()]
            };
            self.scene_pictures.has(light, &names)
        })
    }

    /// After each message: the scene is told what changed, and the pictures it
    /// will need are read.
    pub(super) fn follow_scene(&mut self) -> Task<Message> {
        let story = screens::story_of(self);
        // The photos of the ramp go up into the hold, although the parcel has
        // left by then: they are kept while they lie on the ground.
        if story.told == Told::Ramp {
            self.sent_photos = self.ramp_photos();
        }
        if story != self.play.story() && !self.waits_for_pictures(story) {
            let now = self.scene_now();
            self.play.tell(now, story);
        }
        self.read_pictures()
    }

    /// A change to another picture waits until its layers are read, so that it
    /// plays whole rather than from the middle.
    fn waits_for_pictures(&self, story: tetrapod_scene::Story) -> bool {
        let scene = story.told.scene();
        if !self.scene_may_move() || scene == self.play.story().told.scene() {
            return false;
        }
        // The tests that read no picture follow the scene at once.
        #[cfg(test)]
        if self.scene_pictures.light.is_none() {
            return false;
        }
        let light = Look::current(self.size).mode.light();
        !self.scene_pictures.has(light, &draw::needs(scene))
    }

    /// The pictures the scene wants now, in its light: where the window is,
    /// what still shows, and what comes next.
    fn wanted(&self) -> Vec<&'static str> {
        let told = screens::story_of(self).told;
        let now = self.scene_now();
        let mut scenes: Vec<Scene> = vec![told.scene(), self.play.story().told.scene()];
        scenes.extend(self.play.frame(now).shown.iter().map(|shown| shown.scene));
        scenes.extend(ahead(told));
        let mut names: Vec<&'static str> = Vec::new();
        for scene in scenes {
            for name in draw::needs(scene) {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    fn read_pictures(&mut self) -> Task<Message> {
        // The tests that stop the clock read what they draw themselves.
        #[cfg(test)]
        if self.scene_at.is_some() {
            return Task::none();
        }
        // Without a window, or stills only: nothing is kept.
        let free = !self.scene_may_move() || (self.window.is_none() && !cfg!(test));
        if free {
            if self.scene_pictures.light.is_some() {
                self.scene_pictures = Arc::default();
            }
            return Task::none();
        }
        let light = Look::current(self.size).mode.light();
        let wanted = self.wanted();
        let keeps_others = self.scene_pictures.light != Some(light)
            || self
                .scene_pictures
                .named
                .iter()
                .any(|(name, _)| !wanted.contains(name));
        if keeps_others && self.scene_pictures.light.is_some() {
            self.scene_pictures = Arc::new(self.scene_pictures.with(light, Vec::new(), &wanted));
        }
        if self.reading.is_some() {
            return Task::none();
        }
        let missing: Vec<&'static str> = wanted
            .into_iter()
            .filter(|name| {
                self.scene_pictures.light != Some(light) || self.scene_pictures.get(name).is_none()
            })
            .collect();
        if missing.is_empty() {
            return Task::none();
        }
        self.reading = Some(light);
        Task::perform(
            async move { tokio::task::spawn_blocking(move || pictures::read(light, &missing)).await },
            move |joined| {
                let read = match joined {
                    Ok(Ok(read)) => Ok(read),
                    Ok(Err(error)) => Err(error.to_string()),
                    Err(error) => Err(error.to_string()),
                };
                Message::Pictures(light, Read(read))
            },
        )
    }

    /// Pictures came back from their thread.
    pub(super) fn pictures_read(&mut self, light: Light, read: Read) -> Task<Message> {
        self.reading = None;
        match read.0 {
            Ok(read) => {
                let wanted = self.wanted();
                self.scene_pictures = Arc::new(self.scene_pictures.with(light, read, &wanted));
            }
            Err(error) => {
                tracing::warn!(
                    "the pictures of the scene could not be read, it stays still: {error}"
                );
                self.stills_only = true;
                self.scene_pictures = Arc::default();
            }
        }
        self.read_pictures()
    }

    /// The window is drawn by the processor: the pictures are not needed.
    pub(super) fn without_card(&mut self) {
        if !self.stills_only {
            tracing::info!("the window is drawn without a graphics card: the scene stays still");
            self.stills_only = true;
            self.scene_pictures = Arc::default();
        }
    }

    /// The frames were too slow here: stills for the rest of the session.
    pub(super) fn too_slow(&mut self) {
        if !self.stills_only {
            tracing::info!(
                "the scene draws too slowly on this graphics card: stills for the rest of the session"
            );
            self.stills_only = true;
            self.scene_pictures = Arc::default();
        }
    }

    /// Whether a move of the pointer is told to the scene: at most once a
    /// second, and only when it may move.
    pub(super) fn wants_touch(&self) -> bool {
        self.scene_may_move()
            && self
                .play
                .touched()
                .is_none_or(|last| self.scene_now().saturating_sub(last) >= TOUCHES)
    }

    pub(super) fn touch(&mut self) {
        let now = self.scene_now();
        self.play.touch(now);
    }

    /// The small pictures of the files on the ground of the ramp.
    pub fn ramp_photos(&self) -> [Option<Handle>; 5] {
        let items = &self.state.parcel.items;
        std::array::from_fn(|i| items.get(i).and_then(|item| self.thumbs.of(item)))
    }

    /// The photos the scene draws: those on the ground, or those that went up
    /// into the hold.
    pub fn scene_photos(&self) -> [Option<Handle>; 5] {
        match self.play.story().told {
            Told::Asking | Told::Flight => self.sent_photos.clone(),
            _ => self.ramp_photos(),
        }
    }

    /// Where the scene is drawn and in which colours, in points.
    pub fn stage(&self, look: &Look, deck: &Deck) -> Stage {
        let photos = self.scene_photos().map(|photo| match photo {
            Some(Handle::Rgba { width, height, .. }) if height > 0 => {
                Some(width as f32 / height as f32)
            }
            _ => None,
        });
        let rgb = |color: iced::Color| [color.r, color.g, color.b];
        Stage {
            size: [deck.window.width, deck.window.height],
            scale: 1.0,
            placed: Scene::ALL.map(|scene| deck.place(scene)),
            light: look.mode.light(),
            tint: crate::ui::scene::tint(look, crate::ui::scene::Shade::Plain),
            ground: rgb(look.ground),
            lamp: rgb(look.lamp),
            photos,
            crates: screens::waiting::parcels(self).len().min(2) as u8,
        }
    }

    /// Reads every picture of the scene at once, for the tests. They are
    /// read once for each light.
    #[cfg(test)]
    pub fn read_scene_now(&mut self) {
        use crate::ui::scene::pictures::Pictures;
        use std::sync::Mutex;
        static READ: Mutex<Vec<Arc<Pictures>>> = Mutex::new(Vec::new());
        let light = Look::current(self.size).mode.light();
        let mut read = READ
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(pictures) = read.iter().find(|pictures| pictures.light == Some(light)) {
            self.scene_pictures = pictures.clone();
            return;
        }
        let mut wanted: Vec<&'static str> = Scene::ALL
            .iter()
            .flat_map(|scene| draw::needs(*scene))
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        let pictures = pictures::read(light, &wanted).expect("the pictures of the scene");
        let pictures = Arc::new(Pictures::default().with(light, pictures, &wanted));
        read.push(pictures.clone());
        self.scene_pictures = pictures;
    }
}
