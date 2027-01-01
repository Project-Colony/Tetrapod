//! One of two contents, by the renderer that draws the window: the first with
//! a graphics card, the second on the processor, which draws no shader. The
//! first event on the processor tells the window, once.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell, mouse, renderer};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme};

pub struct Either<'a, Message> {
    both: [Element<'a, Message>; 2],
    on_processor: Message,
}

/// `card` on a graphics card, else `processor`, and `on_processor` is sent
/// there once.
pub fn either<'a, Message: Clone + 'a>(
    card: impl Into<Element<'a, Message>>,
    processor: impl Into<Element<'a, Message>>,
    on_processor: Message,
) -> Element<'a, Message> {
    Element::new(Either {
        both: [card.into(), processor.into()],
        on_processor,
    })
}

/// Whether the window was told.
#[derive(Default)]
struct Told(bool);

fn which(renderer: &Renderer) -> usize {
    match renderer {
        Renderer::Primary(_) => 0,
        Renderer::Secondary(_) => 1,
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Either<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Told>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Told::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.both.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.both);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let i = which(renderer);
        self.both[i]
            .as_widget_mut()
            .layout(&mut tree.children[i], renderer, limits)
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
        let i = which(renderer);
        let told = tree.state.downcast_mut::<Told>();
        if i == 1 && !told.0 {
            told.0 = true;
            shell.publish(self.on_processor.clone());
        }
        self.both[i].as_widget_mut().update(
            &mut tree.children[i],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let i = which(renderer);
        self.both[i]
            .as_widget_mut()
            .operate(&mut tree.children[i], layout, renderer, operation);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let i = which(renderer);
        self.both[i].as_widget().mouse_interaction(
            &tree.children[i],
            layout,
            cursor,
            viewport,
            renderer,
        )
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
        let i = which(renderer);
        self.both[i].as_widget().draw(
            &tree.children[i],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }
}
