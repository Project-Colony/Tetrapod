//! The texts, the buttons and the fields of the design. Each takes the colours
//! of what it lies on from `Look::over`.

use super::fit::fit;
use super::icons::{self, Icon};
use super::look::{Look, mix};
use super::press::{Press, Status};
use super::shapes;
use colony_ui::contrast_on;
use iced::alignment::Vertical;
use iced::widget::canvas::{Frame, LineCap, LineJoin, Path, Stroke};
use iced::widget::{Column, Text, container, row, scrollable, space, text, text_input};
use iced::{Border, Color, Element, Length, Padding, Point, Size, Theme, border};

/// A text in the interface font.
pub fn words<'a>(look: &Look, content: impl Into<String>, size: f32, color: Color) -> Text<'a> {
    text(content.into())
        .size(look.px(size).round())
        .font(look.typo.regular)
        .color(color)
        .wrapping(text::Wrapping::WordOrGlyph)
}

pub fn bold<'a>(look: &Look, content: impl Into<String>, size: f32, color: Color) -> Text<'a> {
    words(look, content, size, color).font(look.typo.bold)
}

/// Bold, on at most `lines` lines, with letters taken out of the middle when it
/// is too long.
pub fn title<'a>(
    look: &Look,
    content: &str,
    size: f32,
    color: Color,
    width: f32,
    lines: u8,
) -> Text<'a> {
    let content = fit(content, look.typo.bold, look.px(size).round(), width, lines);
    bold(look, content, size, color)
}

/// One line, shortened in the same way.
pub fn one_line<'a>(look: &Look, content: &str, size: f32, color: Color, width: f32) -> Text<'a> {
    let content = fit(content, look.typo.regular, look.px(size).round(), width, 1);
    words(look, content, size, color).wrapping(text::Wrapping::None)
}

/// The ring that shows where the keyboard is.
fn draw_ring(frame: &mut Frame, look: &Look, radius: f32) {
    let size = Size::new(frame.width() - 2.0, frame.height() - 2.0);
    let outline = Path::rounded_rectangle(Point::new(1.0, 1.0), size, border::radius(radius));
    frame.stroke(&outline, shapes::line(look.ring(), 2.0));
}

fn fill_rounded(frame: &mut Frame, inset: f32, radius: f32, color: Color) {
    let size = Size::new(frame.width() - 2.0 * inset, frame.height() - 2.0 * inset);
    let shape = Path::rounded_rectangle(Point::new(inset, inset), size, border::radius(radius));
    frame.fill(&shape, color);
}

/// The main action of a card, a full pill. Without a message, it is there and
/// cannot be pressed.
pub fn pill<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    message: Option<Message>,
) -> Press<'a, Message> {
    if look.metal {
        return metal(look, label, true, message);
    }
    let look = *look;
    let (fill, ink) = if message.is_some() {
        (look.accent, contrast_on(look.accent))
    } else {
        (mix(look.ground, look.accent, 0.16), look.muted)
    };
    let label = bold(&look, label, 13.0, ink).wrapping(text::Wrapping::None);
    Press::new(label, move |frame: &mut Frame, status: Status| {
        let strength = if status.pressed {
            0.32
        } else {
            0.18 * status.hover
        };
        // The ring needs room around the pill.
        let inset = if status.focused { 4.0 } else { 0.0 };
        let radius = frame.height() / 2.0;
        fill_rounded(
            frame,
            inset,
            radius - inset,
            mix(fill, look.heading, strength),
        );
        if status.focused {
            draw_ring(frame, &look, radius);
        }
    })
    .on_press_maybe(message)
    .height(look.px(32.0))
    .padding(Padding::from([0.0, look.px(19.0)]))
}

/// Another action beside the main one: words, with a pill under the pointer.
pub fn plain<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    message: Option<Message>,
) -> Press<'a, Message> {
    if look.metal {
        return metal(look, label, false, message);
    }
    let look = *look;
    let ink = if message.is_some() {
        look.text
    } else {
        look.disabled
    };
    let label = words(&look, label, 13.0, ink).wrapping(text::Wrapping::None);
    Press::new(label, move |frame: &mut Frame, status: Status| {
        let strength = if status.pressed {
            0.3
        } else {
            0.16 * status.hover
        };
        let radius = frame.height() / 2.0;
        if strength > 0.0 {
            fill_rounded(frame, 0.0, radius, mix(look.ground, look.accent, strength));
        }
        if status.focused {
            draw_ring(frame, &look, radius);
        }
    })
    .on_press_maybe(message)
    .height(look.px(32.0))
    .padding(Padding::from([0.0, look.px(16.0)]))
}

/// One of several equal actions: the outline of a pill.
pub fn outline<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    message: Option<Message>,
) -> Press<'a, Message> {
    if look.metal {
        return metal(look, label, false, message);
    }
    let look = *look;
    let ink = if message.is_some() {
        look.heading
    } else {
        look.disabled
    };
    let label = words(&look, label, 12.0, ink).wrapping(text::Wrapping::None);
    Press::new(label, move |frame: &mut Frame, status: Status| {
        let strength = if status.pressed {
            0.3
        } else {
            0.16 * status.hover
        };
        let radius = frame.height() / 2.0;
        fill_rounded(frame, 1.0, radius, mix(look.ground, look.accent, strength));
        let (edge, width) = if status.focused {
            (look.ring(), 2.0)
        } else {
            (
                mix(look.ground, look.accent, 0.35 + 0.65 * status.hover),
                1.5,
            )
        };
        let size = Size::new(frame.width() - 2.0, frame.height() - 2.0);
        let shape = Path::rounded_rectangle(Point::new(1.0, 1.0), size, border::radius(radius));
        frame.stroke(&shape, shapes::line(edge, width));
    })
    .on_press_maybe(message)
    .height(look.px(28.0))
    .padding(Padding::from([0.0, look.px(12.0)]))
}

/// A button of the side panel: a metal pill as wide as its words, the main one
/// in the colour of the lamps. 44 points high in the design, whose panel texts
/// are [`super::look::PANEL_TEXT`] times larger than those of the cards.
fn metal<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    main: bool,
    message: Option<Message>,
) -> Press<'a, Message> {
    let look = *look;
    let ink = if message.is_none() {
        look.disabled
    } else {
        super::plate::ink(&look, main)
    };
    let font = if main {
        look.typo.bold
    } else {
        look.typo.medium
    };
    let label = words(&look, label, 12.0, ink)
        .font(font)
        .wrapping(text::Wrapping::None);
    let margin = super::plate::MARGIN;
    // What cannot be pressed now is dimmed, as a device that is away.
    let is_off = message.is_none();
    Press::new(label, move |frame: &mut Frame, status: Status| {
        let plate = super::plate::Plate {
            amber: main && !is_off,
            radius: (frame.height() - 2.0 * margin) / 2.0,
            away: is_off,
            ..super::plate::Plate::default()
        };
        super::plate::paint(frame, &look, plate, status);
    })
    .on_press_maybe(message)
    .height(look.px(44.0 / super::look::PANEL_TEXT) + 2.0 * margin)
    .padding(Padding::from([0.0, look.px(18.0) + margin]))
}

/// The margin of a link on each side, for the ring of the keyboard.
const LINK_SIDE: f32 = 4.0;

/// A quiet action: a few underlined words, the line getting its colour under
/// the pointer.
pub fn link<'a, Message: Clone + 'a>(
    look: &Look,
    label: impl Into<String>,
    message: Message,
) -> Press<'a, Message> {
    let look = *look;
    // On the scene, the links of the design are in the colour of the lamps.
    let label = if look.metal {
        words(&look, label, 12.0, look.lamp_text()).font(look.typo.medium)
    } else {
        words(&look, label, 12.0, look.text)
    };
    let side = look.px(LINK_SIDE);
    Press::new(label, move |frame: &mut Frame, status: Status| {
        if status.pressed {
            fill_rounded(frame, 0.0, 6.0, mix(look.ground, look.accent, 0.22));
        }
        let quiet = mix(look.ground, look.text, 0.4);
        let line = Size::new(frame.width() - 2.0 * side, 1.0 + 0.5 * status.hover);
        let at = Point::new(side, frame.height() - look.px(3.0));
        if look.metal {
            let lamp = look.lamp_text();
            let color = Color {
                a: status.hover,
                ..lamp
            };
            frame.fill_rectangle(at, line, color);
        } else {
            frame.fill_rectangle(at, line, mix(quiet, look.accent, status.hover));
        }
        if status.focused {
            draw_ring(frame, &look, 6.0);
        }
    })
    .on_press(message)
    .padding(Padding::from([look.px(4.0), side]))
    .flush(side)
}

/// The name of the program, which opens Preferences and closes them: thin
/// letters of `size` and a chevron, as in the design.
pub fn name<'a, Message: Clone + 'a>(
    look: &Look,
    name: &str,
    size: f32,
    message: Message,
) -> Press<'a, Message> {
    let look = *look;
    let color = look.heading;
    let font = if size >= 24.0 {
        look.light(false)
    } else {
        look.typo.regular
    };
    let letters = text(name.to_string())
        .size(look.px(size).round())
        .font(font)
        .color(color)
        .wrapping(text::Wrapping::None);
    let chevron = icons::element(Icon::Down, look.px(size * 0.72), color, look.px(1.6));
    let content = row![letters, chevron]
        .spacing(look.px(size * 0.3))
        .align_y(Vertical::Center);
    Press::new(content, move |frame: &mut Frame, status: Status| {
        let strength = if status.pressed {
            0.26
        } else {
            0.12 * status.hover
        };
        if strength > 0.0 {
            fill_rounded(frame, 0.0, 8.0, mix(look.ground, look.accent, strength));
        }
        if status.focused {
            draw_ring(frame, &look, 8.0);
        }
    })
    .on_press(message)
    .padding(Padding::from([look.px(2.0), look.px(NAME_SIDE)]))
    .flush(look.px(NAME_SIDE))
}

/// The margin of [`name`] on each side.
pub const NAME_SIDE: f32 = 8.0;

/// A quiet action of the scene: a drawing in the colour of the lamps (none
/// where there is no room), a word, and the key that does the same.
pub fn action<'a, Message: Clone + 'a>(
    look: &Look,
    icon: impl Into<Option<Icon>>,
    label: &str,
    key: Option<&str>,
    message: Option<Message>,
) -> Press<'a, Message> {
    let look = *look;
    let size = look.px(15.0).round();
    let ink = if message.is_some() {
        look.heading
    } else {
        look.disabled
    };
    let word = text(label.to_string())
        .size(size)
        .font(look.typo.medium)
        .color(ink)
        .wrapping(text::Wrapping::None);
    let key = key.map(|key| {
        text(key.to_string())
            .size(size)
            .font(look.typo.regular)
            .color(look.muted)
            .wrapping(text::Wrapping::None)
    });
    let drawing = icon
        .into()
        .map(|icon| icons::element(icon, look.px(24.0), look.lamp_text(), look.px(1.6)));
    let content = row![]
        .push(drawing)
        .push(word)
        .push(key)
        .spacing(look.px(10.0))
        .align_y(Vertical::Center);
    Press::new(content, move |frame: &mut Frame, status: Status| {
        let strength = if status.pressed {
            0.26
        } else {
            0.12 * status.hover
        };
        if strength > 0.0 {
            fill_rounded(frame, 0.0, 8.0, mix(look.ground, look.accent, strength));
        }
        if status.focused {
            draw_ring(frame, &look, 8.0);
        }
    })
    .on_press_maybe(message)
    .padding(Padding::from([look.px(4.0), look.px(LINK_SIDE)]))
    .flush(look.px(LINK_SIDE))
}

/// A link of the scene: words in the colour of the lamps, underlined under the
/// pointer.
pub fn lamp_link<'a, Message: Clone + 'a>(
    look: &Look,
    label: impl Into<String>,
    message: Message,
) -> Press<'a, Message> {
    let look = *look;
    let color = look.lamp_text();
    let label = text(label.into())
        .size(look.px(15.0).round())
        .font(look.typo.medium)
        .color(color)
        .wrapping(text::Wrapping::WordOrGlyph);
    let side = look.px(LINK_SIDE);
    Press::new(label, move |frame: &mut Frame, status: Status| {
        if status.pressed {
            fill_rounded(frame, 0.0, 6.0, mix(look.ground, look.accent, 0.22));
        }
        if status.hover > 0.0 {
            let line = Size::new(frame.width() - 2.0 * side, 1.0);
            let at = Point::new(side, frame.height() - look.px(3.0));
            frame.fill_rectangle(
                at,
                line,
                Color {
                    a: status.hover,
                    ..color
                },
            );
        }
        if status.focused {
            draw_ring(frame, &look, 6.0);
        }
    })
    .on_press(message)
    .padding(Padding::from([look.px(4.0), side]))
    .flush(side)
}

/// A button of the scene: a metal pill, or the main one in the colour of the
/// lamps.
pub fn button<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    main: bool,
    message: Option<Message>,
    width: f32,
) -> Press<'a, Message> {
    let look = *look;
    let ink = if message.is_none() {
        look.disabled
    } else {
        super::plate::ink(&look, main)
    };
    let font = if main {
        look.typo.bold
    } else {
        look.typo.medium
    };
    let label = text(label.to_string())
        .size(look.px(15.0).round())
        .font(font)
        .color(ink)
        .wrapping(text::Wrapping::None);
    let height = look.px(44.0) + 2.0 * super::plate::MARGIN;
    Press::new(label, move |frame: &mut Frame, status: Status| {
        let plate = super::plate::Plate {
            amber: main,
            radius: look.px(22.0),
            ..super::plate::Plate::default()
        };
        super::plate::paint(frame, &look, plate, status);
    })
    .on_press_maybe(message)
    .width(width + 2.0 * super::plate::MARGIN)
    .height(height)
}

/// A box to tick, with its words. All of it is the control.
pub fn tick<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    ticked: bool,
    message: Message,
) -> Press<'a, Message> {
    let label = words(look, label, 12.0, look.text).width(Length::Fill);
    tick_with(look, label, ticked, Some(message))
}

/// The same with anything beside the box. Without a message, the box is there
/// and cannot be ticked.
pub fn tick_with<'a, Message: Clone + 'a>(
    look: &Look,
    label: impl Into<Element<'a, Message>>,
    ticked: bool,
    message: Option<Message>,
) -> Press<'a, Message> {
    tick_part(look, label, Some(ticked), message)
}

/// The same for a box that stands for several: `None` when some of them are
/// ticked, drawn with a dash.
pub fn tick_part<'a, Message: Clone + 'a>(
    look: &Look,
    label: impl Into<Element<'a, Message>>,
    state: Option<bool>,
    message: Option<Message>,
) -> Press<'a, Message> {
    let ticked = state != Some(false);
    let look = *look;
    let side = look.px(16.0);
    let is_live = message.is_some();
    let label = row![space().width(side), label.into()].spacing(look.px(9.0));
    Press::new(label, move |frame: &mut Frame, status: Status| {
        let at = Point::new(look.px(3.0), (frame.height() - side) / 2.0);
        let radius = border::radius(look.px(4.0));
        let shape = Path::rounded_rectangle(at, Size::new(side, side), radius);
        if ticked {
            frame.fill(&shape, mix(look.accent, look.heading, 0.25 * status.hover));
            let point = |x: f32, y: f32| Point::new(at.x + side * x, at.y + side * y);
            let sign = Path::new(|path| {
                if state.is_none() {
                    path.move_to(point(0.27, 0.5));
                    path.line_to(point(0.73, 0.5));
                } else {
                    path.move_to(point(0.24, 0.52));
                    path.line_to(point(0.43, 0.71));
                    path.line_to(point(0.77, 0.31));
                }
            });
            frame.stroke(
                &sign,
                Stroke {
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..shapes::line(contrast_on(look.accent), look.px(2.0))
                },
            );
        } else {
            frame.fill(&shape, mix(look.ground, look.accent, 0.2 * status.hover));
            let edge = if is_live {
                mix(look.muted, look.accent, status.hover)
            } else {
                look.disabled
            };
            frame.stroke(&shape, shapes::line(edge, 1.5));
        }
        if status.focused {
            draw_ring(frame, &look, 6.0);
        }
    })
    .on_press_maybe(message)
    .width(Length::Fill)
    .align(iced::alignment::Horizontal::Left, Vertical::Center)
    .padding(Padding::from([look.px(5.0), look.px(3.0)]))
    .flush(look.px(3.0))
}

/// A small round button with a cross, to close or to remove.
pub fn cross<'a, Message: Clone + 'a>(look: &Look, message: Message) -> Press<'a, Message> {
    let look = *look;
    let side = look.px(24.0);
    Press::new(space(), move |frame: &mut Frame, status: Status| {
        let strength = if status.pressed {
            0.32
        } else {
            0.18 * status.hover
        };
        let radius = frame.height() / 2.0;
        if strength > 0.0 {
            fill_rounded(frame, 0.0, radius, mix(look.ground, look.accent, strength));
        }
        let ink = mix(look.muted, look.heading, status.hover);
        shapes::cross(frame, frame.center(), ink, look.px(4.0), look.px(1.6));
        if status.focused {
            draw_ring(frame, &look, radius);
        }
    })
    .on_press(message)
    .width(side)
    .height(side)
}

/// A choice among a few, of which one holds.
pub fn choice<'a, Message: Clone + 'a>(
    look: &Look,
    label: &str,
    chosen: bool,
    message: Message,
) -> Press<'a, Message> {
    let look = *look;
    let fill = if chosen { look.accent } else { look.ground };
    let ink = if chosen {
        contrast_on(fill)
    } else {
        look.muted
    };
    let label = words(&look, label, 12.0, ink).wrapping(text::Wrapping::None);
    Press::new(label, move |frame: &mut Frame, status: Status| {
        let strength = if status.pressed {
            0.24
        } else {
            0.12 * status.hover
        };
        let radius = frame.height() / 2.0;
        let tint = if chosen { look.heading } else { look.accent };
        fill_rounded(frame, 0.0, radius, mix(fill, tint, strength));
        if status.focused {
            draw_ring(frame, &look, radius);
        }
    })
    .on_press(message)
    .padding(Padding::from([look.px(5.0), look.px(10.0)]))
}

/// A line of a list that can be pressed.
pub fn line<'a, Message: Clone + 'a>(
    look: &Look,
    content: impl Into<Element<'a, Message>>,
    message: Message,
) -> Press<'a, Message> {
    let look = *look;
    Press::new(content, move |frame: &mut Frame, status: Status| {
        let strength = if status.pressed {
            0.26
        } else {
            0.12 * status.hover
        };
        if strength > 0.0 {
            fill_rounded(frame, 0.0, 8.0, mix(look.ground, look.accent, strength));
        }
        if status.focused {
            draw_ring(frame, &look, 8.0);
        }
    })
    .on_press(message)
    .width(Length::Fill)
    .align(iced::alignment::Horizontal::Left, Vertical::Center)
    .padding(Padding::from([look.px(6.0), look.px(8.0)]))
}

pub fn field<'a, Message: Clone + 'a>(
    look: &Look,
    placeholder: &str,
    value: &str,
    on_input: impl Fn(String) -> Message + 'a,
) -> text_input::TextInput<'a, Message> {
    let look = *look;
    text_input(placeholder, value)
        .on_input(on_input)
        .size(look.px(13.0).round())
        .font(look.typo.regular)
        .padding(Padding::from([look.px(8.0), look.px(11.0)]))
        .style(move |_theme, status| {
            let (edge, width) = field_edge(
                &look,
                matches!(status, text_input::Status::Focused { .. }),
                matches!(status, text_input::Status::Hovered),
            );
            text_input::Style {
                background: field_fill(&look).into(),
                border: border::rounded(8).color(edge).width(width),
                icon: look.muted,
                placeholder: look.muted,
                value: look.heading,
                selection: mix(look.ground, look.accent, 0.35),
            }
        })
}

pub fn field_fill(look: &Look) -> Color {
    mix(look.ground, look.surface, 0.8)
}

pub fn field_edge(look: &Look, focused: bool, hovered: bool) -> (Color, f32) {
    if focused {
        (look.accent, 2.0)
    } else if hovered {
        (mix(look.ground, look.accent, 0.6), 1.0)
    } else {
        (mix(look.ground, look.accent, 0.3), 1.0)
    }
}

/// Lines for a terminal or a file, to read before they are copied: one box for
/// each, cut at its spaces only.
pub fn sample<'a, Message: 'a>(look: &Look, lines: &[String], size: f32) -> Element<'a, Message> {
    let look = *look;
    let boxes = lines.iter().map(|line| {
        // A word joiner forbids a cut after a hyphen or a slash.
        let whole = line.replace('-', "-\u{2060}").replace('/', "/\u{2060}");
        container(words(&look, whole, size, look.heading).width(Length::Fill))
            .padding(look.px(8.0))
            .style(move |_theme| container::Style {
                background: Some(field_fill(&look).into()),
                border: border::rounded(8),
                ..container::Style::default()
            })
            .into()
    });
    Column::with_children(boxes).spacing(look.px(4.0)).into()
}

/// A scrollable area with the thin bar of this window.
pub fn scroll<'a, Message: 'a>(
    look: &Look,
    content: impl Into<Element<'a, Message>>,
) -> scrollable::Scrollable<'a, Message> {
    let look = *look;
    scrollable(content)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(5.0)
                .scroller_width(5.0)
                .spacing(5.0),
        ))
        .width(Length::Fill)
        .style(move |theme: &Theme, status| {
            let held = matches!(
                status,
                scrollable::Status::Hovered {
                    is_vertical_scrollbar_hovered: true,
                    ..
                } | scrollable::Status::Dragged { .. }
            );
            let color = if held {
                look.accent
            } else {
                mix(look.ground, look.accent, 0.4)
            };
            let mut style = scrollable::default(theme, status);
            style.container.background = None;
            style.vertical_rail.background = None;
            style.vertical_rail.border = Border::default();
            style.vertical_rail.scroller.background = color.into();
            style.vertical_rail.scroller.border = border::rounded(3);
            style
        })
}
