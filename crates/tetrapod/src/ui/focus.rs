//! Moving through the window with the keyboard: what a control remembers, and
//! keeping the control in view.

use iced::advanced::widget::operation::scrollable::AbsoluteOffset;
use iced::advanced::widget::operation::{
    self, Focusable, Operation, Outcome, Scrollable, focusable,
};
use iced::advanced::widget::{Id, operate};
use iced::{Rectangle, Task, Vector};

/// Is the keyboard on this control?
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Focus {
    on: bool,
    ring: bool,
}

impl Focus {
    pub fn is_on(self) -> bool {
        self.on
    }

    pub fn shows_ring(self) -> bool {
        self.ring
    }

    /// A click takes the focus or gives it up, without the ring: Tab goes on
    /// from there, and the control does not take the keys of the list.
    pub fn clicked(&mut self, over: bool) {
        *self = Self {
            on: over,
            ring: false,
        };
    }
}

impl Focusable for Focus {
    fn is_focused(&self) -> bool {
        self.on
    }

    fn focus(&mut self) {
        *self = Self {
            on: true,
            ring: true,
        };
    }

    fn unfocus(&mut self) {
        *self = Self::default();
    }
}

/// Goes to the next control, or the previous one, and scrolls to it.
pub fn step<Message: Send + 'static>(forward: bool) -> Task<Message> {
    let step = if forward {
        operate(focusable::focus_next())
    } else {
        operate(focusable::focus_previous())
    };
    step.chain(operate(operation::then(Find::default(), |shifts| Shift {
        shifts,
        area: 0,
    })))
}

/// Goes to one control.
pub fn on<Message: Send + 'static>(control: impl Into<Id>) -> Task<Message> {
    operate(focusable::focus(control.into()))
}

/// Empty space kept above and below the control.
const MARGIN: f32 = 24.0;

/// A scrollable area, by its rank in the window.
#[derive(Debug, Clone, Copy)]
struct Area {
    rank: usize,
    bounds: Rectangle,
    translation: Vector,
}

/// Finds how far each area around the focused control must scroll to show it.
#[derive(Default)]
struct Find {
    count: usize,
    /// Announced, and entered by the next traversal.
    entering: Option<Area>,
    around: Vec<Area>,
    shifts: Vec<(usize, f32)>,
}

impl Operation<Vec<(usize, f32)>> for Find {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Vec<(usize, f32)>>)) {
        let entered = self.entering.take();
        self.around.extend(entered);
        operate(self);
        if entered.is_some() {
            self.around.pop();
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        _content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.entering = Some(Area {
            rank: self.count,
            bounds,
            translation,
        });
        self.count += 1;
    }

    fn focusable(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        if state.is_focused() {
            self.shifts = shifts(&self.around, bounds);
        }
    }

    fn finish(&self) -> Outcome<Vec<(usize, f32)>> {
        Outcome::Some(self.shifts.clone())
    }
}

/// The innermost area moves first; what it leaves out of sight is for the next.
fn shifts(around: &[Area], control: Rectangle) -> Vec<(usize, f32)> {
    let mut top = control.y;
    around
        .iter()
        .rev()
        .map(|area| {
            top -= area.translation.y;
            let above = area.bounds.y + MARGIN - top;
            let below = top + control.height + MARGIN - (area.bounds.y + area.bounds.height);
            // A control taller than the area shows its top.
            let shift = if above > 0.0 {
                -above
            } else {
                below.clamp(0.0, -above)
            };
            top -= shift;
            (area.rank, shift)
        })
        .collect()
}

struct Shift {
    shifts: Vec<(usize, f32)>,
    area: usize,
}

impl<T> Operation<T> for Shift {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        _translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if let Some((_, shift)) = self.shifts.iter().find(|(rank, _)| *rank == self.area) {
            state.scroll_by(AbsoluteOffset { x: 0.0, y: *shift }, bounds, content);
        }
        self.area += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::{Point, Size};

    fn area(rank: usize, y: f32, height: f32, scrolled: f32) -> Area {
        Area {
            rank,
            bounds: Rectangle::new(Point::new(0.0, y), Size::new(100.0, height)),
            translation: Vector::new(0.0, scrolled),
        }
    }

    #[test]
    fn a_control_out_of_sight_is_brought_back_with_a_margin() {
        let control = |y| Rectangle::new(Point::new(0.0, y), Size::new(10.0, 40.0));
        let one = [area(0, 100.0, 200.0, 0.0)];

        assert_eq!(shifts(&one, control(150.0)), [(0, 0.0)]);
        assert_eq!(shifts(&one, control(500.0)), [(0, 264.0)]);
        assert_eq!(
            shifts(&[area(0, 100.0, 200.0, 300.0)], control(150.0)),
            [(0, -274.0)]
        );
        // The inner area cannot know that the outer one hides it.
        let two = [area(0, 0.0, 100.0, 0.0), area(1, 50.0, 400.0, 0.0)];
        assert_eq!(shifts(&two, control(200.0)), [(1, 0.0), (0, 164.0)]);
    }
}
