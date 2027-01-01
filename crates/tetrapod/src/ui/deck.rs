//! Where everything goes in the window: the layout of the approved design,
//! written for a window of 1100 by 720 points and a small one of 480 by 640.
//!
//! Every length that holds words follows the size of the texts (`Look::px`).
//! The margins follow the size of the window only. The head is at the top, the
//! plates and the footer at the bottom, and the scene gets the room between
//! them.

use super::look::Look;
use colony_ui::is_dyslexia_font;
use iced::{Point, Rectangle, Size};
use tetrapod_scene::{Placed, Rect, Scene};

/// A window narrower than this has the layout of the small window.
pub const NARROW: f32 = 760.0;

/// The sizes of type of the design.
pub const BIG: f32 = 96.0;
pub const HEAD: f32 = 40.0;
pub const TITLE: f32 = 28.0;
pub const MID: f32 = 20.0;
pub const BODY: f32 = 15.0;

/// From the top of a line of text to its baseline, in sizes of the text: the
/// Colony font in a line 1.3 times as high as its letters.
pub const ASCENT: f32 = 1.01;

/// Between two plates, and between two words of the footer.
const GAP: f32 = 16.0;
const WORDS_GAP: f32 = 40.0;

/// The plates of a wide window: the first device, the others, then Ajouter or
/// "+N" at the end.
const FIRST: f32 = 336.0;
const OTHER: f32 = 240.0;
const LAST: f32 = 172.0;
const PLATE: f32 = 104.0;
/// The same in a small window: the first device takes the row, the others share
/// the next one with a square.
const SMALL_FIRST: f32 = 92.0;
const SMALL_OTHER: f32 = 176.0;
const SMALL_ROW: f32 = 100.0;

/// Which layout of the head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    /// The name of the program and the state line.
    Name,
    /// A title that carries news: "5 fichiers", "Personne ne répond".
    News,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Deck {
    pub window: Size,
    /// The layout of the small window.
    pub small: bool,
    /// The ends of the rows.
    pub left: f32,
    pub right: f32,
    /// Where the texts of the head start, on their baseline.
    pub name: Point,
    pub line: Point,
    pub headline: Point,
    pub under_headline: Point,
    /// The baseline of the footer, and of "Chercher" at the top of a small window.
    pub footer: f32,
    pub search: Option<f32>,
    /// The devices, the first one large, then Ajouter or "+N".
    pub plates: Vec<Rectangle>,
    pub last: Option<Rectangle>,
    /// What the scene has between the head and the plates.
    pub room: Rectangle,
    /// Where the veil under the plates and the footer starts.
    pub veil_from: f32,
    /// The empty layout: the first step, the buttons, the link to the report.
    pub steps: f32,
    pub buttons: f32,
    /// The side panel of a card in a wide window, the whole sheet in a small
    /// one: from the top of its title to the foot of its last line.
    pub panel: Rectangle,
    /// In the panel: the top of the buttons that stay in sight, and the
    /// baseline of the line under them.
    pub panel_foot: f32,
    pub panel_last: f32,
    /// How much higher the plates are for a footer on two lines.
    lift: f32,
    /// The size of the texts, and of the window, from the design's.
    text: f32,
    zoom: f32,
    letters: f32,
}

impl Deck {
    /// The head, the footer and the room of the scene. The plates come with
    /// [`Deck::seat`], once the caller knows what they show.
    pub fn new(window: Size, look: &Look) -> Self {
        let text = look.typo.scale;
        let zoom = look.zoom;
        let letters = if is_dyslexia_font() { 1.2 } else { 1.0 };
        let px = |length: f32| length * text;
        let small = window.width < NARROW;
        let side = if small { 24.0 } else { 32.0 } * zoom;
        let top = if small { 36.0 } else { 32.0 } * zoom;
        let name = Point::new(side - 1.0, top + ASCENT * px(TITLE));
        let line = Point::new(side, name.y + px(26.0));
        let headline = Point::new(side - 2.0, top + ASCENT * px(HEAD));
        let under_headline = Point::new(side, headline.y + px(30.0));
        let footer = if small {
            window.height - (16.0 * zoom + px(16.0))
        } else {
            window.height - (28.0 * zoom + px(16.0))
        };
        // The rows of plates sit on the footer.
        let row_bottom = footer - px(if small { 44.0 } else { 52.0 });
        let rows_top = if small {
            row_bottom - px(SMALL_ROW + GAP + SMALL_FIRST)
        } else {
            row_bottom - px(PLATE)
        };
        let room_top = top + px(68.0);
        let room = Rectangle::new(
            Point::new(0.0, room_top),
            Size::new(window.width, (rows_top - room_top).max(0.0)),
        );
        let buttons = footer - px(90.0);
        // The panel of "Demande": from 684 to 1060, its title on 104, its
        // buttons at 592 and its last line on 684.
        let panel_last = window.height - 36.0 * zoom;
        let panel_foot = panel_last - px(92.0);
        let panel = if small {
            let top = 36.0 * zoom;
            Rectangle::new(
                Point::new(side, top),
                Size::new(window.width - 2.0 * side, panel_last + px(8.0) - top),
            )
        } else {
            let end = window.width - 40.0 * zoom;
            let start = (end - px(376.0) * letters).max(window.width * 0.35);
            let top = 32.0 * zoom + px(32.0);
            Rectangle::new(
                Point::new(start, top),
                Size::new(end - start, panel_last + px(8.0) - top),
            )
        };
        Self {
            window,
            small,
            left: side,
            right: window.width - side,
            name,
            line,
            headline,
            under_headline,
            footer,
            search: small.then_some(line.y),
            plates: Vec::new(),
            last: None,
            room,
            veil_from: rows_top - px(if small { 66.0 } else { 100.0 }),
            steps: buttons - px(126.0),
            buttons,
            panel,
            panel_foot,
            panel_last,
            lift: 0.0,
            text,
            zoom,
            letters,
        }
    }

    /// A length that follows the texts.
    pub fn px(&self, length: f32) -> f32 {
        length * self.text
    }

    /// The plates higher by one line for each line of the footer beyond the
    /// first.
    pub fn footer_lines(mut self, more: u8) -> Self {
        let line = self.px(BODY * 1.3 + 10.0) * f32::from(more);
        self.lift = line;
        self.room.height = (self.room.height - line).max(0.0);
        self.veil_from -= line;
        self
    }

    /// The height of a line of the footer.
    pub fn footer_line(&self) -> f32 {
        self.px(BODY * 1.3 + 10.0)
    }

    /// The empty layout: nothing but the steps of the help over the scene, which
    /// gets what lies above them.
    pub fn empty(mut self) -> Self {
        let bottom = (self.steps - self.px(34.0)).max(self.room.y);
        self.room.height = bottom - self.room.y;
        // A smaller ship, further away, as in the approved picture: about half
        // the width of the window.
        self.room.x = self.window.width * 0.12;
        self.room.width = self.window.width * 0.76;
        self.veil_from = self.steps - self.px(102.0);
        // The name is smaller, the headline under it.
        let top = self.name.y - ASCENT * self.px(TITLE);
        self.name = Point::new(self.left, top - 6.0 + ASCENT * self.px(MID));
        self.headline.y = top + ASCENT * self.px(HEAD) + self.px(20.0);
        self
    }

    /// The top of the rows and of each row.
    fn rows(&self) -> (f32, f32) {
        let px = |length: f32| self.px(length);
        let footer = self.footer - self.lift;
        if self.small {
            let second = footer - px(44.0) - px(SMALL_ROW);
            (second - px(GAP) - px(SMALL_FIRST), second)
        } else {
            let top = footer - px(52.0) - px(PLATE);
            (top, top)
        }
    }

    /// How many devices have a plate, at the widths of the design, with Ajouter
    /// or "+N" after them.
    pub fn slots(&self) -> usize {
        let px = |length: f32| self.px(length) * self.letters;
        let row = self.right - self.left;
        let gap = self.px(GAP);
        if self.small {
            // The first one has its own row; the next row shares its room with
            // the square at its end.
            let square = self.px(48.0);
            let others = ((row - square) / (px(SMALL_OTHER) + gap)).floor().max(0.0);
            return 1 + others as usize;
        }
        let first = px(FIRST).min(row - px(LAST) - gap);
        let others = ((row - first - gap - px(LAST)) / (px(OTHER) + gap)).floor();
        if others < 0.0 {
            // Not even the first one beside the last plate: it is alone.
            return 1;
        }
        1 + others as usize
    }

    /// Puts the plates in the rows. `needs` is the width that the words of each
    /// device take, the first one first. `last` has Ajouter or "+N" after them.
    pub fn seat(mut self, needs: &[f32], last: bool) -> Self {
        let (first_top, row_top) = self.rows();
        let gap = self.px(GAP);
        let row = self.right - self.left;
        self.plates.clear();
        self.last = None;
        let Some((first_need, others)) = needs.split_first() else {
            if last {
                let width = if self.small {
                    self.px(48.0)
                } else {
                    self.px(LAST).min(row)
                };
                let height = if self.small { SMALL_ROW } else { PLATE };
                let corner = Point::new(self.left, row_top);
                self.last = Some(Rectangle::new(corner, Size::new(width, self.px(height))));
            }
            return self;
        };
        if self.small {
            let first = Rectangle::new(
                Point::new(self.left, first_top),
                Size::new(row, self.px(SMALL_FIRST)),
            );
            self.plates.push(first);
            let square = self.px(48.0);
            let count = others.len() as f32;
            let room = row - if last { square + gap } else { 0.0 };
            let width = if count > 0.0 {
                (room - gap * (count - 1.0)) / count
            } else {
                0.0
            };
            let mut x = self.left;
            for _ in others {
                let corner = Point::new(x, row_top);
                self.plates
                    .push(Rectangle::new(corner, Size::new(width, self.px(SMALL_ROW))));
                x += width + gap;
            }
            if last {
                let corner = Point::new(self.right - square, row_top);
                self.last = Some(Rectangle::new(
                    corner,
                    Size::new(square, self.px(SMALL_ROW)),
                ));
            }
            return self;
        }
        let (text, letters) = (self.text, self.letters);
        let px = |length: f32| length * text * letters;
        let end = if last { px(LAST) + gap } else { 0.0 };
        let mut widths: Vec<f32> = std::iter::once(px(FIRST).max(*first_need))
            .chain(others.iter().map(|need| px(OTHER).max(*need)))
            .collect();
        // Too wide: the first one gives what its words do not need.
        let taken = |widths: &[f32]| widths.iter().sum::<f32>() + gap * (widths.len() - 1) as f32;
        let over = taken(&widths) + end - row;
        if over > 0.0 {
            let first = widths[0];
            widths[0] = (first - over).max(*first_need).max(px(OTHER));
        }
        // Still too wide: those wider than their words give, each in the
        // measure of what it has to spare.
        let over = taken(&widths) + end - row;
        let spare: Vec<f32> = widths
            .iter()
            .zip(needs)
            .map(|(width, need)| (width - need).max(0.0))
            .collect();
        let all: f32 = spare.iter().sum();
        if over > 0.0 && all > 0.0 {
            let part = (over / all).min(1.0);
            for (width, spare) in widths.iter_mut().zip(spare) {
                *width -= spare * part;
            }
        }
        // The rest is cut: the words are shortened.
        let over = taken(&widths) + end - row;
        if over > 0.0 {
            let share = over / widths.len() as f32;
            for width in &mut widths {
                *width -= share;
            }
        }
        let mut x = self.left;
        for width in widths {
            let corner = Point::new(x, row_top);
            self.plates
                .push(Rectangle::new(corner, Size::new(width, self.px(PLATE))));
            x += width + gap;
        }
        if last {
            let width = px(LAST).min(self.right - x);
            self.last = Some(Rectangle::new(
                Point::new(x, row_top),
                Size::new(width, self.px(PLATE)),
            ));
        }
        self
    }

    /// The width the words of a plate can take, without its margins and its
    /// drawing, `drawing` wide: beside the name of the first one, above the line
    /// under the name of the others.
    pub fn words_in(&self, plate: &Rectangle, first: bool, drawing: f32) -> f32 {
        let right = if first {
            self.px(28.0 + 12.0) + drawing
        } else {
            self.px(18.0)
        };
        (plate.width - self.px(34.0) - right).max(0.0)
    }

    /// The width a device needs for its name and the line under it, which the
    /// caller measures, with a drawing `drawing` wide.
    pub fn need(&self, first: bool, name: f32, caption: f32, drawing: f32) -> f32 {
        // A point more: a text as wide as its room is shortened.
        let (name, caption) = (name + 1.0, caption + 1.0);
        if first {
            self.px(34.0 + 12.0 + 28.0) + drawing + name.max(caption)
        } else {
            let named = name + self.px(8.0 + 18.0) + drawing;
            self.px(34.0) + named.max(caption + self.px(18.0))
        }
    }

    /// Where `scene` lies in the window, in points.
    pub fn place(&self, scene: Scene) -> Placed {
        let frame = tetrapod_scene::Places::get().frame(scene);
        let room = Rect::new(self.room.x, self.room.y, self.room.width, self.room.height);
        tetrapod_scene::place(frame, (self.window.width, self.window.height), room)
    }

    /// The middle of the ring of light on the ground, where files are dropped
    /// to choose later. The small window has none.
    pub fn ring(&self, scene: Scene) -> Option<Point> {
        if self.small {
            return None;
        }
        let frame = tetrapod_scene::Places::get().frame(scene);
        let [x0, y0, x1, y1] = *frame.boxes.get("drop")?;
        let Placed::Picture(picture) = self.place(scene) else {
            return None;
        };
        let [x, y] = picture.at([f32::midpoint(x0, x1), f32::midpoint(y0, y1)]);
        let ring = Point::new(x, y);
        // Above the plates, with room for its words.
        (y + self.px(38.0) <= self.room.y + self.room.height && x + self.px(126.0) <= self.right)
            .then_some(ring)
    }

    /// The baseline of a text of `size` that starts at `top`: for placing it.
    pub fn top_of(baseline: f32, size: f32) -> f32 {
        baseline - ASCENT * size
    }

    /// Between two words of the footer.
    pub fn words_gap(&self) -> f32 {
        self.px(WORDS_GAP).min(WORDS_GAP * self.zoom * 1.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;
    use crate::ui::look::DRAWN_FOR;

    fn deck(width: f32, height: f32) -> Deck {
        let window = Size::new(width, height);
        Deck::new(window, &Look::current(window))
    }

    fn near(what: &str, got: f32, want: f32) {
        assert!(
            (got - want).abs() <= 2.0,
            "{what}: {got}, the design has {want}"
        );
    }

    fn plate(what: &str, got: Rectangle, (x, y, w, h): (f32, f32, f32, f32)) {
        near(&format!("{what} x"), got.x, x);
        near(&format!("{what} y"), got.y, y);
        near(&format!("{what} width"), got.width, w);
        near(&format!("{what} height"), got.height, h);
    }

    /// The numbers are those of `pc.py`, which drew the approved pictures.
    #[test]
    fn the_wide_window_is_the_design() {
        with_globals(|| {
            let deck = deck(DRAWN_FOR.width, DRAWN_FOR.height);
            assert!(!deck.small);
            near("name", deck.name.x, 31.0);
            near("name", deck.name.y, 60.0);
            near("state line", deck.line.x, 32.0);
            near("state line", deck.line.y, 86.0);
            near("headline", deck.headline.x, 30.0);
            near("headline", deck.headline.y, 72.0);
            near("under the headline", deck.under_headline.y, 102.0);
            near("footer", deck.footer, 676.0);
            near("footer end", deck.right, 1068.0);
            assert_eq!(deck.slots(), 3);
            // The room of the scene is the one its pictures were framed for.
            let room = tetrapod_scene::Places::get().design_room();
            plate("room", deck.room, (room.x, room.y, room.w, room.h));
            let words = [0.0; 3];
            let deck = deck.seat(&words, true);
            let want = [
                (32.0, 520.0, 336.0, 104.0),
                (384.0, 520.0, 240.0, 104.0),
                (640.0, 520.0, 240.0, 104.0),
            ];
            for (index, (got, want)) in deck.plates.iter().zip(want).enumerate() {
                plate(&format!("plate {index}"), *got, want);
            }
            plate("Ajouter", deck.last.unwrap(), (896.0, 520.0, 172.0, 104.0));
            // The ring of the home, and the one of the ramp.
            let ring = deck.ring(Scene::Home).unwrap();
            near("ring", ring.x, 874.0);
            near("ring", ring.y, 465.0);
            let ring = deck.ring(Scene::Ramp).unwrap();
            near("ring of the ramp", ring.x, 878.0);
            near("ring of the ramp", ring.y, 451.0);
            // A picture of the design fills the window exactly.
            let Placed::Picture(picture) = deck.place(Scene::Home) else {
                panic!("the home is drawn");
            };
            near("picture", picture.x, 0.0);
            near("picture", picture.y, 0.0);
            near("picture", picture.w, 1100.0);
            // The side panel of "Demande".
            near("panel", deck.panel.x, 684.0);
            near("panel end", deck.panel.x + deck.panel.width, 1060.0);
            near("panel title", deck.panel.y + ASCENT * HEAD, 104.0);
            near("panel buttons", deck.panel_foot, 592.0);
            near("panel last line", deck.panel_last, 684.0);
        });
    }

    #[test]
    fn a_long_line_under_a_name_takes_from_the_first_plate() {
        with_globals(|| {
            // "autre appareil, même nom": the design gives it 264 and the phone 312.
            let deck = deck(DRAWN_FOR.width, DRAWN_FOR.height);
            let deck = deck.seat(&[310.0, 264.0, 0.0], true);
            plate("phone", deck.plates[0], (32.0, 520.0, 312.0, 104.0));
            plate("laptop", deck.plates[1], (360.0, 520.0, 264.0, 104.0));
            plate("tablet", deck.plates[2], (640.0, 520.0, 240.0, 104.0));
            plate("+3", deck.last.unwrap(), (896.0, 520.0, 172.0, 104.0));
        });
    }

    #[test]
    fn the_small_window_is_the_design() {
        with_globals(|| {
            let deck = deck(480.0, 640.0);
            assert!(deck.small);
            near("name", deck.name.x, 23.0);
            near("name", deck.name.y, 64.0);
            near("state line", deck.line.x, 24.0);
            near("state line", deck.line.y, 90.0);
            near("search", deck.search.unwrap(), 90.0);
            near("search end", deck.right, 456.0);
            near("footer", deck.footer, 608.0);
            assert_eq!(deck.slots(), 3);
            let deck = deck.seat(&[0.0; 3], true);
            plate("first", deck.plates[0], (24.0, 356.0, 432.0, 92.0));
            plate("second", deck.plates[1], (24.0, 464.0, 176.0, 100.0));
            plate("third", deck.plates[2], (216.0, 464.0, 176.0, 100.0));
            plate("add", deck.last.unwrap(), (408.0, 464.0, 48.0, 100.0));
            // A card takes the whole window but its margins.
            near("sheet", deck.panel.x, 24.0);
            near("sheet end", deck.panel.x + deck.panel.width, 456.0);
            assert_eq!(deck.ring(Scene::Home), None);
            // Nobody answers: the steps, the buttons and the report of the design.
            let empty = deck.clone().empty();
            near("name", empty.name.y, 50.0);
            near("headline", empty.headline.y, 96.0);
            near("first step", empty.steps, 392.0);
            near("buttons", empty.buttons, 518.0);
        });
    }

    #[test]
    fn larger_texts_keep_fewer_plates_and_never_leave_the_window() {
        with_globals(|| {
            colony_ui::set_font_size(colony_ui::FontSize::Large);
            for size in [colony_ui::TextSize::Large, colony_ui::TextSize::XLarge] {
                colony_ui::set_text_size(size);
                for (width, height) in [
                    (1100.0, 720.0),
                    (480.0, 640.0),
                    (1920.0, 1080.0),
                    (360.0, 320.0),
                ] {
                    let deck = deck(width, height);
                    let slots = deck.slots();
                    assert!(slots >= 1, "{width} by {height}");
                    let deck = deck.seat(&vec![0.0; slots], true);
                    for plate in deck.plates.iter().chain(&deck.last) {
                        assert!(
                            plate.x >= 0.0 && plate.x + plate.width <= width + 0.5,
                            "{plate:?} in {width}"
                        );
                    }
                    // In a row, one after the other.
                    let rows: Vec<_> = deck.plates.iter().chain(&deck.last).collect();
                    for pair in rows.windows(2) {
                        let (one, two) = (pair[0], pair[1]);
                        assert!(
                            two.y > one.y || two.x >= one.x + one.width,
                            "{one:?} then {two:?} in {width} by {height}"
                        );
                    }
                }
            }
            colony_ui::set_font_size(colony_ui::FontSize::Default);
            colony_ui::set_text_size(colony_ui::TextSize::Default);
            assert_eq!(deck(1100.0, 720.0).slots(), 3);
        });
    }
}
