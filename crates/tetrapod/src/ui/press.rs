//! A control of any shape: it draws itself through a closure, can be reached
//! with Tab, and is pressed with the mouse, Enter or Space.
//!
//! The standard button of iced is a rounded rectangle and cannot be focused.

use super::focus::Focus;
use colony_ui::effects_enabled;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, mouse, overlay, renderer};
use iced::animation::Animation;
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::time::Instant;
use iced::widget::Id;
use iced::widget::canvas::Frame;
use iced::{
    Element, Event, Length, Padding, Point, Rectangle, Renderer, Size, Theme, Vector, touch,
};
use iced::{alignment, window};

/// What the drawing of a control depends on.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Status {
    /// From 0 to 1: the pointer has been over it long enough.
    pub hover: f32,
    pub pressed: bool,
    /// The keyboard is on it. Not after a click, where a ring would be noise.
    pub focused: bool,
    pub disabled: bool,
}

type Paint<'a> = Box<dyn Fn(&mut Frame, Status) + 'a>;

pub struct Press<'a, Message> {
    content: Element<'a, Message>,
    id: Option<Id>,
    paint: Paint<'a>,
    on_press: Option<Message>,
    width: Length,
    height: Length,
    padding: Padding,
    align_x: alignment::Horizontal,
    align_y: alignment::Vertical,
    disc: Option<Disc>,
    shy: bool,
    flush: f32,
    on_point: Option<(Message, Message)>,
    called: bool,
}

/// The part of a control that reacts to the pointer, when it is a disc and not
/// the whole box. The centre is from the corner of the box.
#[derive(Debug, Clone, Copy)]
pub struct Disc {
    pub centre: Point,
    pub radius: f32,
}

impl<'a, Message> Press<'a, Message> {
    pub fn new(
        content: impl Into<Element<'a, Message>>,
        paint: impl Fn(&mut Frame, Status) + 'a,
    ) -> Self {
        Self {
            content: content.into(),
            id: None,
            paint: Box::new(paint),
            on_press: None,
            width: Length::Shrink,
            height: Length::Shrink,
            padding: Padding::ZERO,
            align_x: alignment::Horizontal::Center,
            align_y: alignment::Vertical::Center,
            disc: None,
            shy: false,
            flush: 0.0,
            on_point: None,
            called: false,
        }
    }

    /// Looks as under the pointer, for files that are held over it: the pointer
    /// says nothing meanwhile.
    pub fn called(mut self, called: bool) -> Self {
        self.called = called;
        self
    }

    /// The messages for when the pointer or the keyboard comes, and when it
    /// goes.
    pub fn on_point(mut self, comes: Message, goes: Message) -> Self {
        self.on_point = Some((comes, goes));
        self
    }

    /// Goes this far beyond its place on the left, so that its words, which
    /// have a margin, are aligned with the texts around it.
    pub fn flush(mut self, side: f32) -> Self {
        self.flush = side;
        self
    }

    fn whole<'l>(&self, layout: Layout<'l>) -> Layout<'l> {
        if self.flush > 0.0 {
            layout.child(0)
        } else {
            layout
        }
    }

    pub fn disc(mut self, disc: Disc) -> Self {
        self.disc = Some(disc);
        self
    }

    /// The content shows only while the pointer or the keyboard is there.
    pub fn shy(mut self, shy: bool) -> Self {
        self.shy = shy;
        self
    }

    fn is_over(&self, cursor: mouse::Cursor, bounds: Rectangle) -> bool {
        match self.disc {
            None => cursor.is_over(bounds),
            Some(disc) => cursor
                .position_in(bounds)
                .is_some_and(|point| point.distance(disc.centre) <= disc.radius),
        }
    }

    pub fn id(mut self, id: impl Into<Id>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// The message of a click, of Space and of Enter. Without one, the control
    /// is disabled and the keyboard skips it.
    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }

    pub fn on_press_maybe(mut self, message: Option<Message>) -> Self {
        self.on_press = message;
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn align(mut self, x: alignment::Horizontal, y: alignment::Vertical) -> Self {
        self.align_x = x;
        self.align_y = y;
        self
    }
}

#[derive(Debug)]
struct State {
    focus: Focus,
    pressed: bool,
    hover: Animation<bool>,
    /// What was last told by [`Press::on_point`].
    pointed: bool,
    now: Option<Instant>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            focus: Focus::default(),
            pressed: false,
            hover: Animation::new(false).duration(std::time::Duration::from_millis(120)),
            pointed: false,
            now: None,
        }
    }
}

impl State {
    fn set_hover<Message>(&mut self, over: bool, shell: &mut Shell<'_, Message>) {
        if self.hover.value() != over {
            self.hover.go_mut(over, Instant::now());
            shell.request_redraw();
        }
    }

    fn hover_now(&self) -> f32 {
        match self.now {
            Some(now) if effects_enabled() => self.hover.interpolate(0.0, 1.0, now),
            _ => f32::from(u8::from(self.hover.value())),
        }
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Press<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = layout::positioned(
            limits,
            self.width,
            self.height,
            self.padding,
            |limits| {
                self.content.as_widget_mut().layout(
                    &mut tree.children[0],
                    renderer,
                    &limits.loose(),
                )
            },
            |content, size| content.align(self.align_x.into(), self.align_y.into(), size),
        );
        if self.flush == 0.0 {
            return node;
        }
        let size = node.size();
        let size = Size::new((size.width - self.flush).max(0.0), size.height);
        let node = node.move_to(Point::new(-self.flush, 0.0));
        layout::Node::with_children(size, vec![node])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let layout = self.whole(layout);
        let state = tree.state.downcast_mut::<State>();
        if self.on_press.is_some() {
            operation.focusable(self.id.as_ref(), layout.bounds(), &mut state.focus);
        } else {
            state.focus = Focus::default();
        }
        operation.container(self.id.as_ref(), layout.bounds());
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout.child(0),
                renderer,
                operation,
            );
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let layout = self.whole(layout);
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.child(0),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let state = tree.state.downcast_mut::<State>();
        let Some(on_press) = &self.on_press else {
            state.pressed = false;
            state.set_hover(false, shell);
            return;
        };
        if shell.is_event_captured() {
            return;
        }

        let over = self.is_over(cursor, layout.bounds());
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = Some(*now);
                state.set_hover(over || self.called, shell);
                if effects_enabled() && state.hover.is_animating(*now) {
                    shell.request_redraw();
                }
                let pointed = over || state.focus.shows_ring();
                if let Some((comes, goes)) = &self.on_point
                    && state.pointed != pointed
                {
                    state.pointed = pointed;
                    shell.publish(if pointed { comes } else { goes }.clone());
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                state.focus.clicked(over);
                if over {
                    state.pressed = true;
                    shell.request_redraw();
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. })
                if state.pressed =>
            {
                state.pressed = false;
                if over {
                    shell.publish(on_press.clone());
                }
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Touch(touch::Event::FingerLost { .. }) => state.pressed = false,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Enter | Named::Space),
                modifiers,
                repeat: false,
                ..
            }) if state.focus.shows_ring()
                && (modifiers.is_empty() || *modifiers == Modifiers::SHIFT) =>
            {
                shell.publish(on_press.clone());
                shell.capture_event();
            }
            _ => state.set_hover(over || self.called, shell),
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let layout = self.whole(layout);
        let bounds = layout.bounds();
        if bounds.intersection(viewport).is_none() {
            return;
        }
        let state = tree.state.downcast_ref::<State>();
        let status = Status {
            hover: state.hover_now(),
            pressed: state.pressed && self.is_over(cursor, bounds),
            focused: state.focus.shows_ring(),
            disabled: self.on_press.is_none(),
        };
        paint(renderer, bounds, |frame| (self.paint)(frame, status));
        if self.shy && !status.focused && status.hover == 0.0 {
            return;
        }
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout.child(0),
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.on_press.is_some() && self.is_over(cursor, self.whole(layout).bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let layout = self.whole(layout).child(0);
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: Clone + 'a> From<Press<'a, Message>> for Element<'a, Message> {
    fn from(press: Press<'a, Message>) -> Self {
        Self::new(press)
    }
}

/// Draws paths inside `bounds`.
pub(super) fn paint(renderer: &mut Renderer, bounds: Rectangle, draw: impl FnOnce(&mut Frame)) {
    let mut frame = Frame::new(renderer, bounds.size());
    draw(&mut frame);
    renderer.with_translation(bounds.position() - Point::ORIGIN, |renderer| {
        renderer.draw_geometry(frame.into_geometry());
    });
}
