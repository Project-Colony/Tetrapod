//! What the window hears: the keys that no control took, its size, the wish to close it,
//! files that are dropped, and its frames. It also makes each frame a whole one, see
//! [`cover`].
//!
//! It is a widget around everything and not a subscription. iced keeps 100 events at
//! most for a subscription, and each move of the mouse is one. After a moment without
//! an answer, a fast mouse fills that queue, and the key that comes next is lost.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, overlay, renderer};
use iced::widget::canvas::{Frame, Path};
use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, event, window,
};

/// What an event means, once the content has seen it.
type Tell<'a, Message> = Box<dyn Fn(&Event, event::Status) -> Option<Message> + 'a>;

pub struct Hear<'a, Message> {
    content: Element<'a, Message>,
    tell: Tell<'a, Message>,
    is_moving: bool,
}

impl<'a, Message> Hear<'a, Message> {
    pub fn new(
        content: impl Into<Element<'a, Message>>,
        tell: impl Fn(&Event, event::Status) -> Option<Message> + 'a,
    ) -> Self {
        Self {
            content: content.into(),
            tell: Box::new(tell),
            is_moving: false,
        }
    }

    /// Asks for one frame after the other as long as something moves.
    pub fn moving(mut self, is_moving: bool) -> Self {
        self.is_moving = is_moving;
        self
    }
}

/// Marks the whole window as changed. The processor only draws again what iced (0.14)
/// says has changed, and iced is wrong about two things: a line has no width, so its
/// edges stay, and a text that takes the rank of a drawing is looked for beside that
/// drawing, so its words are missing. Two points in the corners, which nobody sees, make
/// the place of the whole.
fn cover(frame: &mut Frame) {
    let size = frame.size();
    let points = Path::new(|path| {
        for corner in [
            Point::ORIGIN,
            Point::new(size.width - 1.0, size.height - 1.0),
        ] {
            path.rectangle(corner, Size::new(1.0, 1.0));
        }
    });
    frame.fill(&points, Color::TRANSPARENT);
}

/// It has no state and no place of its own: the rest is the content's.
impl<Message> Widget<Message, Theme, Renderer> for Hear<'_, Message> {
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
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        if let Some(message) = (self.tell)(event, shell.event_status()) {
            shell.publish(message);
        }
        if self.is_moving && matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            shell.request_redraw();
        }
    }

    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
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
        super::press::paint(renderer, layout.bounds(), cover);
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Hear<'a, Message>> for Element<'a, Message> {
    fn from(hear: Hear<'a, Message>) -> Self {
        Self::new(hear)
    }
}
