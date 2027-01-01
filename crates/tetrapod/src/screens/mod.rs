//! What the window shows, from the state of `crate::app`. Nothing here changes
//! anything.

pub mod cards;
pub mod header;
pub mod plates;
pub mod preferences;

use crate::NAME;
use crate::app::{App, Message, Notice, Undo};
use crate::ui::Look;
use crate::ui::controls::{self, words};
use crate::ui::deck::TITLE;
use crate::ui::icons::Icon;
use crate::ui::scene::{self, Ground, Print};
use iced::alignment::Vertical;
use iced::widget::{canvas, container, row, stack};
use iced::{Element, Length, Padding, border};
use tetrapod_scene::Scene;

pub fn view(app: &App) -> Element<'_, Message> {
    let look = Look::current(app.size);
    let page = if app.page.open {
        preferences::view(app, &look)
    } else {
        home(app, &look)
    };
    let notice = app.notice.as_ref().map(|notice| {
        // Over the scene, under the head; at the bottom of Preferences.
        let is_above = !app.page.open;
        let width = app.size.width - 28.0;
        let message = container(message(&look, notice, width)).center_x(Length::Fill);
        if is_above {
            let top = plates::layout(app, &look).deck.room.y;
            message
                .padding(Padding::ZERO.top(top))
                .align_top(Length::Fill)
        } else {
            message.padding(14.0).align_bottom(Length::Fill)
        }
    });
    // The same boxes with and without a message, so that the page keeps what
    // it scrolled.
    stack![page].push(notice).into()
}

fn name<'a>(_app: &App, look: &Look) -> Element<'a, Message> {
    controls::name(look, NAME, TITLE, Message::TogglePreferences).into()
}

/// Which picture lies under the window: the ramp down as soon as there are
/// files, or files held over the window.
pub fn scene_of(app: &App) -> Scene {
    if app.is_dragging() || !app.state.parcel.items.is_empty() {
        Scene::Ramp
    } else {
        Scene::Home
    }
}

/// The user's files on the ground of the ramp.
fn prints(app: &App, deck: &crate::ui::deck::Deck, scene: Scene) -> Vec<Print> {
    if scene != Scene::Ramp {
        return Vec::new();
    }
    let places = scene::prints(deck, scene);
    let items = app.state.parcel.items.iter();
    items
        .zip(places)
        .map(|(item, (centre, size, turn))| Print {
            centre,
            size,
            turn,
            picture: app.thumbs.of(item),
            icon: kind_icon(item),
        })
        .collect()
}

/// The drawing of a file's kind, for a file whose picture is not shown.
fn kind_icon(item: &crate::engine::state::Item) -> Icon {
    if item.folder {
        return Icon::Folder;
    }
    let extension = item.path.extension().and_then(|it| it.to_str());
    match extension.map(str::to_ascii_lowercase).as_deref() {
        Some("jpg" | "jpeg" | "png" | "webp" | "gif" | "heic" | "avif") => Icon::Photo,
        Some("mp4" | "mov" | "mkv" | "webm" | "avi") => Icon::Film,
        Some("zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "zst") => Icon::Zip,
        _ => Icon::File,
    }
}

fn home<'a>(app: &'a App, look: &Look) -> Element<'a, Message> {
    let row = plates::layout(app, look);
    let deck = &row.deck;
    let scene = scene_of(app);
    let empty = plates::is_empty(app);
    let mut layers = stack![scene::still(look, deck, scene, app.scale())];
    for veil in scene::veils(look, deck, header::kind(app), empty) {
        layers = layers.push(veil);
    }
    let held = match app.held_over() {
        Some(plates::Under::Spot(spot)) if app.is_dragging() => Some(spot),
        _ => None,
    };
    let shadows = deck
        .plates
        .iter()
        .zip(&row.spots)
        .map(|(plate, spot)| (*plate, held.as_ref() == Some(spot)));
    let ring = if empty { None } else { deck.ring(scene) };
    let ground = Ground {
        look: *look,
        plates: shadows.chain(deck.last.map(|last| (last, false))).collect(),
        ring,
        head: scene::head_calm(deck),
        prints: prints(app, deck, scene),
    };
    layers = layers.push(canvas(ground).width(Length::Fill).height(Length::Fill));
    // In the order of the keyboard.
    for head in header::head(app, look, deck) {
        layers = layers.push(head);
    }
    if empty {
        for part in header::empty(app, look, deck) {
            layers = layers.push(part);
        }
    } else {
        for plate in plates::view(app, look, &row) {
            layers = layers.push(plate);
        }
        layers = layers.push(header::ring(app, look, deck, scene));
        layers = layers.push(header::footer(app, look, deck));
    }
    layers.push(cards::view(app, look, deck)).into()
}

/// A message over the window.
fn message<'a>(look: &Look, notice: &Notice, width: f32) -> Element<'a, Message> {
    let over = crate::ui::plate::on(look);
    let look = *look;
    let edge = if notice.is_error {
        look.error
    } else {
        look.accent
    };
    let most = width.min(look.px(560.0));
    let undo = if notice.undo.is_some() { 150.0 } else { 0.0 };
    let room = most - look.px(18.0 + 12.0 + 12.0 + 24.0 + undo);
    let text = words(&over, notice.text.clone(), 13.0, over.heading);
    let undo = notice.undo.clone().map(|undo| {
        let label = match undo {
            Undo::Path { .. } => "send_as_text",
            Undo::Parcel | Undo::Exchanges => "undo",
        };
        controls::link(&over, crate::i18n::t(label), Message::TakeBack(undo))
    });
    let line = row![container(text).max_width(room),]
        .push(undo)
        .push(controls::cross(&over, Message::DismissNotice))
        .spacing(look.px(12.0))
        .align_y(Vertical::Center);
    container(line)
        .padding(Padding::from([look.px(9.0), look.px(12.0)]).left(look.px(18.0)))
        .style(move |_theme| container::Style {
            background: Some(look.body.into()),
            border: border::rounded(look.px(14.0).min(20.0))
                .color(edge)
                .width(1.5),
            ..container::Style::default()
        })
        .into()
}
