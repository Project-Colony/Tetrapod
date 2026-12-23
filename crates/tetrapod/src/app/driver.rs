//! A window without a screen, for the tests: it draws the state, moves a
//! pointer, presses keys, and gives the messages of the controls back.

use super::{App, Message};
use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::advanced::widget::operation::{Focusable, Operation, Outcome, focusable};
use iced::advanced::widget::{Id, operation};
use iced::event::Status;
use iced::futures::executor::block_on;
use iced::keyboard::{self, Key, Location, Modifiers, key};
use iced::time::{Duration, Instant};
use iced::{Color, Event, Pixels, Point, Rectangle, Renderer, Size, mouse, window};
use iced_test::runtime::user_interface::{Cache, UserInterface};
use std::cell::RefCell;

thread_local! {
    /// The renderer that every window of a test uses in turn: a graphics card
    /// gives about thirty of them to one process, and there are more pictures.
    static SPARE: RefCell<Option<Renderer>> = const { RefCell::new(None) };
}

/// Ends with the renderer. Vulkan cannot be left while a thread ends.
pub fn let_go() {
    drop(SPARE.take());
}

fn with_renderer<T>(work: impl FnOnce(&mut Renderer) -> T) -> T {
    let mut renderer = SPARE.take().unwrap_or_else(|| {
        // tiny-skia needs no graphics card, so every machine draws the same.
        let backend = std::env::var("TETRAPOD_RENDERER").unwrap_or("tiny-skia".into());
        let renderer = Renderer::new(colony_ui::ui_font(), Pixels(16.0), Some(&backend));
        block_on(renderer).expect("this renderer works here")
    });
    let result = work(&mut renderer);
    SPARE.set(Some(renderer));
    result
}

pub struct Driver {
    pub app: App,
    cache: Option<Cache>,
    pub cursor: mouse::Cursor,
    /// What the frames believe the time is.
    clock: Instant,
}

impl Driver {
    pub fn new(app: App) -> Self {
        let mut driver = Self {
            app,
            cache: Some(Cache::default()),
            cursor: mouse::Cursor::Unavailable,
            clock: Instant::now(),
        };
        driver.wait(0.0);
        driver
    }

    /// Sends events to the controls and gives their messages, and whether one
    /// of the controls took the last event.
    fn send(&mut self, events: &[Event]) -> (Vec<Message>, bool) {
        with_renderer(|renderer| {
            let cache = self.cache.take().unwrap_or_default();
            let view = self.app.view(window::Id::unique());
            let mut interface = UserInterface::build(view, self.app.size, cache, renderer);
            let mut messages = Vec::new();
            let (_, statuses) = interface.update(
                events,
                self.cursor,
                renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            self.cache = Some(interface.into_cache());
            let taken = statuses.last() == Some(&Status::Captured);
            (messages, taken)
        })
    }

    /// Sends events, then does what the controls ask for. The tasks are left
    /// out: they would touch the computer.
    fn act(&mut self, events: &[Event]) -> bool {
        let (messages, taken) = self.send(events);
        for message in messages {
            let _ = self.app.update(message);
        }
        taken
    }

    /// Lets time go by, frame after frame.
    pub fn wait(&mut self, seconds: f32) {
        let frames = (seconds / 0.05).ceil() as u32;
        for _ in 0..=frames {
            let frame = window::Event::RedrawRequested(self.clock);
            self.act(&[Event::Window(frame)]);
            let _ = self.app.update(Message::Frame(self.clock));
            self.clock += Duration::from_millis(50);
        }
    }

    pub fn point_at(&mut self, x: f32, y: f32) {
        let position = Point::new(x, y);
        self.cursor = mouse::Cursor::Available(position);
        self.act(&[Event::Mouse(mouse::Event::CursorMoved { position })]);
    }

    pub fn hold(&mut self) {
        let button = mouse::Button::Left;
        self.act(&[Event::Mouse(mouse::Event::ButtonPressed(button))]);
    }

    pub fn click(&mut self, x: f32, y: f32) {
        self.point_at(x, y);
        self.hold();
        let button = mouse::Button::Left;
        self.act(&[Event::Mouse(mouse::Event::ButtonReleased(button))]);
    }

    /// Clicks in the middle of the control that has a name.
    pub fn click_on(&mut self, control: &str) {
        let bounds = self.bounds(control).expect("the control is there");
        self.click(bounds.center_x(), bounds.center_y());
    }

    /// Presses a key: the controls first, then the window.
    pub fn press(&mut self, key: Key, code: key::Code, modifiers: Modifiers) {
        let event = keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: key::Physical::Code(code),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        };
        if !self.act(&[Event::Keyboard(event.clone())]) {
            let _ = self.app.update(Message::Key(event));
        }
    }

    /// Goes to the next control, as Tab does.
    pub fn tab(&mut self) {
        self.operate(Box::new(focusable::focus_next()));
    }

    pub fn focus(&mut self, control: &str) {
        self.operate(Box::new(focusable::focus(Id::from(control.to_string()))));
    }

    fn operate(&mut self, mut operation: Box<dyn Operation<()>>) {
        with_renderer(|renderer| {
            let cache = self.cache.take().unwrap_or_default();
            let view = self.app.view(window::Id::unique());
            let mut interface = UserInterface::build(view, self.app.size, cache, renderer);
            loop {
                interface.operate(renderer, &mut operation::black_box(operation.as_mut()));
                match operation.finish() {
                    Outcome::Chain(next) => operation = next,
                    Outcome::None | Outcome::Some(()) => break,
                }
            }
            self.cache = Some(interface.into_cache());
        });
    }

    /// Every control the keyboard can reach, with its place.
    pub fn stops(&mut self) -> Vec<(Option<Id>, Rectangle)> {
        struct Stops(Vec<(Option<Id>, Rectangle)>);
        impl Operation for Stops {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }

            fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, _: &mut dyn Focusable) {
                self.0.push((id.cloned(), bounds));
            }
        }
        let mut stops = Stops(Vec::new());
        with_renderer(|renderer| {
            let cache = self.cache.take().unwrap_or_default();
            let view = self.app.view(window::Id::unique());
            let mut interface = UserInterface::build(view, self.app.size, cache, renderer);
            interface.operate(renderer, &mut stops);
            self.cache = Some(interface.into_cache());
        });
        stops.0
    }

    pub fn bounds(&mut self, control: &str) -> Option<Rectangle> {
        let wanted = Id::from(control.to_string());
        let stops = self.stops();
        let found = stops
            .into_iter()
            .find(|(id, _)| *id == Some(wanted.clone()));
        found.map(|(_, bounds)| bounds)
    }

    /// The window as pixels, `scale` of them for one.
    pub fn picture(&mut self, scale: f32) -> (Size<u32>, Vec<u8>) {
        with_renderer(|renderer| {
            let cache = self.cache.take().unwrap_or_default();
            let view = self.app.view(window::Id::unique());
            let mut interface = UserInterface::build(view, self.app.size, cache, renderer);
            let theme = self.app.theme();
            let style = Style {
                text_color: Color::BLACK,
            };
            interface.draw(renderer, &theme, &style, self.cursor);
            self.cache = Some(interface.into_cache());
            let size = Size::new(
                (self.app.size.width * scale).round() as u32,
                (self.app.size.height * scale).round() as u32,
            );
            let pixels = renderer.screenshot(size, scale, theme.palette().background);
            (size, pixels)
        })
    }
}
