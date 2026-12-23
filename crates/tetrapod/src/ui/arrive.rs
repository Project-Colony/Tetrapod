//! A card that rises a little when it comes, and simply stands there when the
//! user asked for less motion. It can be used from the first frame.

use colony_ui::effects_enabled;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, mouse, overlay, renderer};
use iced::time::{Duration, Instant};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, window};

const LASTS: Duration = Duration::from_millis(180);
/// How far below its place it starts.
const DEPTH: f32 = 14.0;

pub struct Arrive<'a, Message> {
    content: Element<'a, Message>,
    key: u64,
}

impl<'a, Message> Arrive<'a, Message> {
    /// Content with another `key` than before is a new card.
    pub fn new(key: u64, content: impl Into<Element<'a, Message>>) -> Self {
        Self {
            content: content.into(),
            key,
        }
    }
}

#[derive(Debug)]
struct State {
    key: u64,
    born: Option<Instant>,
    /// What is left of the way, from 1 to 0.
    left: f32,
}

impl<Message> Widget<Message, Theme, Renderer> for Arrive<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            key: self.key,
            born: None,
            left: 0.0,
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        if state.key != self.key {
            // The fields of the last card are not those of this one.
            tree.children = self.children();
            *tree.state.downcast_mut::<State>() = State {
                key: self.key,
                born: None,
                left: 0.0,
            };
        } else {
            tree.diff_children(std::slice::from_ref(&self.content));
        }
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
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
            .operate(&mut tree.children[0], layout, renderer, operation);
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
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<State>();
            let born = *state.born.get_or_insert(*now);
            let part = now.saturating_duration_since(born).as_secs_f32() / LASTS.as_secs_f32();
            state.left = if effects_enabled() {
                (1.0 - part.min(1.0)).powi(3)
            } else {
                0.0
            };
            if state.left > 0.0 {
                shell.request_redraw();
            }
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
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
        let left = tree.state.downcast_ref::<State>().left;
        // A layer of its own: a card covers the drawings under it.
        renderer.with_layer(*viewport, |renderer| {
            renderer.with_translation(Vector::new(0.0, DEPTH * left), |renderer| {
                self.content.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    layout,
                    cursor,
                    viewport,
                );
            });
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a> From<Arrive<'a, Message>> for Element<'a, Message> {
    fn from(arrive: Arrive<'a, Message>) -> Self {
        Self::new(arrive)
    }
}
