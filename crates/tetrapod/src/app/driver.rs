//! A window without a screen, for the tests: it draws the state, moves a
//! pointer, presses keys, and gives the messages of the controls back.

use super::{App, Message};
use iced::advanced::clipboard;
use iced::advanced::renderer::{Headless, Style};
use iced::advanced::widget::operation::{Focusable, Operation, Outcome, focusable};
use iced::advanced::widget::{Id, operation};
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

    /// Sends events to the window and gives its messages.
    fn send(&mut self, events: &[Event]) -> Vec<Message> {
        with_renderer(|renderer| {
            let cache = self.cache.take().unwrap_or_default();
            let view = self.app.view(window::Id::unique());
            let mut interface = UserInterface::build(view, self.app.size, cache, renderer);
            let mut messages = Vec::new();
            interface.update(
                events,
                self.cursor,
                renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            self.cache = Some(interface.into_cache());
            messages
        })
    }

    /// Sends events that came together, then does what the window asks for. The
    /// tasks are left out: they would touch the computer.
    pub fn act(&mut self, events: &[Event]) {
        for message in self.send(events) {
            let _ = self.app.update(message);
        }
    }

    /// Lets time go by, frame after frame.
    pub fn wait(&mut self, seconds: f32) {
        let frames = (seconds / 0.05).ceil() as u32;
        for _ in 0..=frames {
            let frame = window::Event::RedrawRequested(self.clock);
            self.act(&[Event::Window(frame)]);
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

    /// Presses a key.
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
        self.act(&[Event::Keyboard(event)]);
    }

    /// Types digits, each with the key of its place, as a keyboard does.
    pub fn type_digits(&mut self, digits: &str) {
        for digit in digits.chars() {
            let code = match digit {
                '1' => key::Code::Digit1,
                '2' => key::Code::Digit2,
                '3' => key::Code::Digit3,
                '4' => key::Code::Digit4,
                _ => key::Code::Digit0,
            };
            let key = Key::Character(digit.to_string().into());
            let event = keyboard::Event::KeyPressed {
                key: key.clone(),
                modified_key: key,
                physical_key: key::Physical::Code(code),
                location: Location::Standard,
                modifiers: Modifiers::empty(),
                text: Some(digit.to_string().into()),
                repeat: false,
            };
            self.act(&[Event::Keyboard(event)]);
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

    /// What the window does with an operation over all of it.
    fn visit(&mut self, operation: &mut dyn Operation) {
        with_renderer(|renderer| {
            let cache = self.cache.take().unwrap_or_default();
            let view = self.app.view(window::Id::unique());
            let mut interface = UserInterface::build(view, self.app.size, cache, renderer);
            interface.operate(renderer, operation);
            self.cache = Some(interface.into_cache());
        });
    }

    /// Every text of the window with its place, from the top.
    pub fn texts(&mut self) -> Vec<(Rectangle, String)> {
        struct Texts(Vec<(Rectangle, String)>);
        impl Operation for Texts {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }

            fn text(&mut self, _: Option<&Id>, bounds: Rectangle, text: &str) {
                self.0.push((bounds, text.to_string()));
            }
        }
        let mut texts = Texts(Vec::new());
        self.visit(&mut texts);
        texts.0.sort_by(|one, two| one.0.y.total_cmp(&two.0.y));
        texts.0
    }

    /// The texts that lie inside a control, from the top.
    pub fn texts_in(&mut self, control: &str) -> Vec<String> {
        let Some(within) = self.bounds(control) else {
            return Vec::new();
        };
        let texts = self.texts().into_iter();
        let inside = texts.filter(|(bounds, _)| within.contains(bounds.center()));
        inside.map(|(_, text)| text).collect()
    }

    pub fn bounds(&mut self, control: &str) -> Option<Rectangle> {
        let wanted = Id::from(control.to_string());
        let stops = self.stops();
        let found = stops
            .into_iter()
            .find(|(id, _)| *id == Some(wanted.clone()));
        found.map(|(_, bounds)| bounds)
    }

    /// The list of what to draw, for the processor.
    pub fn layers(&mut self) -> Vec<iced_tiny_skia::Layer> {
        self.draw(|renderer| renderer.layers().to_vec())
    }

    /// Draws the window for the processor, then lets `then` do with it.
    pub fn draw<T>(&mut self, then: impl FnOnce(&mut iced_tiny_skia::Renderer) -> T) -> T {
        with_renderer(|renderer| {
            let cache = self.cache.take().unwrap_or_default();
            let view = self.app.view(window::Id::unique());
            let mut interface = UserInterface::build(view, self.app.size, cache, renderer);
            let style = Style {
                text_color: Color::BLACK,
            };
            interface.draw(renderer, &self.app.theme(), &style, self.cursor);
            self.cache = Some(interface.into_cache());
            let Renderer::Secondary(renderer) = renderer else {
                panic!("the tests draw with the processor")
            };
            then(renderer)
        })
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
