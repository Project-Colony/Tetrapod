//! What the window shows, from the state of `crate::app`. Nothing here changes
//! anything.

pub mod cards;
pub mod header;
pub mod journey;
pub mod panel;
pub mod plates;
pub mod preferences;
pub mod waiting;

use crate::NAME;
use crate::app::{App, Card, Message, Notice, Panel, Undo};
use crate::engine::state::Standing;
use crate::i18n::t;
use crate::ui::Look;
use crate::ui::controls::{self, words};
use crate::ui::deck::TITLE;
use crate::ui::icons::Icon;
use crate::ui::scene::{self, Dusk, Ground, Print, Shade, Veils};
use iced::alignment::Vertical;
use iced::widget::{canvas, container, row, stack};
use iced::{Element, Length, Padding, border};
use tetrapod_scene::{Scene, Story, Told};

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
            let deck = plates::layout(app, &look).deck;
            // Beside a panel, over the scene.
            let beside = matches!(front(app), Front::Panel(_)) && !deck.small;
            let message = if beside {
                container(message).width(deck.panel.x)
            } else {
                message
            };
            message
                .padding(Padding::ZERO.top(deck.room.y))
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

/// What fills the window: one of these at a time, the first that applies.
#[derive(Debug, Clone)]
pub enum Front<'a> {
    Page,
    /// A card in the side panel.
    Panel(Card<'a>),
    /// The parcels that wait.
    Waiting,
    Journey(journey::Journey<'a>),
    /// The plates, the ring and the footer.
    Home,
}

pub fn front(app: &App) -> Front<'_> {
    if app.page.open {
        return Front::Page;
    }
    if let Some(card) = panel::card(app) {
        return Front::Panel(card);
    }
    if matches!(app.cards().first(), Some(Card::Panel(Panel::Waiting))) {
        return Front::Waiting;
    }
    match journey::of(app) {
        Some(journey) => Front::Journey(journey),
        None => Front::Home,
    }
}

/// Which picture lies under the window, and how: without its ship for the
/// card of a device, in red for one that has the name of another. A card
/// shows the place it is about: the visitor for a request or a text, the
/// terrace of a device for its card, its PIN or its comparison, the crates for
/// a parcel that waited a week, the ramp for keys and passwords.
pub fn scene_of(app: &App) -> (Scene, Shade) {
    let base = || {
        if app.is_dragging() || !app.state.parcel.items.is_empty() {
            Scene::Ramp
        } else {
            Scene::Home
        }
    };
    let terrace = |fingerprint| {
        let device = app.device(fingerprint);
        let is_impostor =
            device.is_some_and(|device| matches!(device.standing, Standing::Impostor { .. }));
        if is_impostor {
            Shade::Alarm
        } else {
            Shade::Bare
        }
    };
    match front(app) {
        Front::Page | Front::Home => (base(), Shade::Plain),
        Front::Waiting => (Scene::Waiting, Shade::Plain),
        Front::Journey(journey) => (journey.scene(), Shade::Plain),
        Front::Panel(card) => match card {
            Card::Request(_) | Card::Letter(_) => (Scene::Landing, Shade::Plain),
            // The ship hovers over the terrace of the device that asks.
            Card::Pin(_) => (Scene::Arrival, Shade::Plain),
            Card::Outdated(_) => (Scene::Waiting, Shade::Plain),
            Card::Secrets(_) => (Scene::Ramp, Shade::Plain),
            Card::Panel(Panel::Device(fingerprint) | Panel::Compare(fingerprint)) => {
                (Scene::Arrival, terrace(fingerprint))
            }
            Card::Missed(_) | Card::Result(_) | Card::Panel(_) => (base(), Shade::Plain),
        },
    }
}

/// What the scene is told of the window: which state, and the numbers of the
/// transfer it follows, the one begun last.
pub fn story_of(app: &App) -> Story {
    use crate::engine::state::Direction;
    let (scene, _) = scene_of(app);
    let prints = app.state.parcel.items.len().min(5) as u8;
    let mut story = Story {
        prints,
        ..Story::of(match scene {
            Scene::Home => Told::Home,
            Scene::Ramp => Told::Ramp,
            Scene::Waiting => Told::Waiting,
            Scene::Landing => Told::Landing,
            Scene::Flight => Told::Flight,
            Scene::Arrival => Told::Arrival,
        })
    };
    let Front::Journey(journey) = front(app) else {
        return story;
    };
    let Some(first) = journey.shown.first() else {
        return story;
    };
    let total = first.bytes.total.max(1) as f32;
    story.done = (first.bytes.done as f32 / total).clamp(0.0, 1.0);
    story.speed = first.speed.map_or(0.0, |speed| speed as f32 / 1e6);
    story.silent = first.silent.is_some();
    let small = plates::layout(app, &Look::current(app.size)).deck.small;
    story.ships = if small {
        1
    } else {
        journey.shown.len().clamp(1, 2) as u8
    };
    story.told = match (journey.way, scene) {
        (journey::Way::Going, Scene::Ramp) => Told::Asking,
        (journey::Way::Coming, _) => Told::Settling,
        (journey::Way::Over, Scene::Landing) if first.direction == Direction::Receiving => {
            story.done = 1.0;
            Told::Settling
        }
        // Cut or refused on its way: the ship rests in the air.
        (journey::Way::Over, Scene::Flight) => {
            story.silent = true;
            Told::Flight
        }
        _ => story.told,
    };
    // What was sent is in the hold, not on the ground.
    if matches!(story.told, Told::Asking | Told::Flight | Told::Arrival) {
        story.prints = first.files.total.min(5) as u8;
    }
    story
}

/// The picture under the window: drawn by the graphics card while the scene
/// may move, else its still.
fn base<'a>(
    app: &'a App,
    look: &Look,
    deck: &crate::ui::deck::Deck,
    scene: Scene,
    shade: Shade,
) -> Element<'a, Message> {
    let still = scene::still(look, deck, scene, app.scale(), shade);
    if !app.scene_alive(shade == Shade::Plain) {
        return still;
    }
    let live = scene::card::Live {
        play: app.play.clone(),
        stage: app.stage(look, deck),
        pictures: app.scene_pictures.clone(),
        photos: app.scene_photos(),
        at: app.scene_fixed(),
        too_slow: Message::TooSlow,
    };
    scene::either(
        iced::widget::Shader::new(live)
            .width(Length::Fill)
            .height(Length::Fill),
        still,
        Message::NoCard,
    )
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
    Icon::of_file(&item.name)
}

fn home<'a>(app: &'a App, look: &Look) -> Element<'a, Message> {
    let row = plates::layout(app, look);
    let deck = &row.deck;
    let front = front(app);
    let (scene, shade) = scene_of(app);
    let empty = plates::is_empty(app) && matches!(front, Front::Home);
    let alive = app.scene_alive(shade == Shade::Plain);
    let mut layers = stack![base(app, look, deck, scene, shade)];
    let head = header::kind(app);
    let veils = match &front {
        Front::Panel(_) => Veils {
            side: panel::side(deck, look),
            ..Veils::default()
        },
        Front::Journey(_) => Veils {
            top: scene::top(deck, Dusk::Journey),
            bottom: journey::bottom(deck, scene),
            ..Veils::default()
        },
        Front::Waiting => Veils {
            top: scene::top(deck, Dusk::News),
            bottom: waiting::bottom(deck),
            ..Veils::default()
        },
        Front::Page | Front::Home => Veils {
            top: scene::top(deck, head),
            bottom: scene::bottom(deck),
            side: Vec::new(),
            quiet: empty,
        },
    };
    for veil in scene::veils(look, &veils) {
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
    let is_home = matches!(front, Front::Home | Front::Page);
    let ring = if empty || !is_home {
        None
    } else {
        deck.ring(scene)
    };
    let patches = match front {
        Front::Waiting => scene::crates(look, deck, waiting::parcels(app).len()),
        _ => Vec::new(),
    };
    let ground = Ground {
        look: *look,
        plates: shadows.chain(deck.last.map(|last| (last, false))).collect(),
        ring,
        head: match front {
            Front::Panel(_) => None,
            Front::Journey(_) => Some(scene::head_calm(deck, look, Dusk::Journey)),
            Front::Waiting => Some(scene::head_calm(deck, look, Dusk::News)),
            Front::Page | Front::Home => Some(scene::head_calm(deck, look, head)),
        },
        prints: if is_home {
            prints(app, deck, scene)
        } else {
            Vec::new()
        },
        patches,
        card: alive,
        glows: scene::terrace_light(look, deck, shade),
    };
    layers = layers.push(canvas(ground).width(Length::Fill).height(Length::Fill));
    #[cfg(test)]
    if app.backdrop {
        return layers.into();
    }
    // In the order of the keyboard.
    match &front {
        Front::Panel(_) => {
            for part in panel::view(app, look, deck) {
                layers = layers.push(part);
            }
        }
        Front::Journey(journey) => {
            for part in header::title_and_line(look, deck, journey::headline(journey)) {
                layers = layers.push(part);
            }
            for part in journey::view(app, look, deck, journey) {
                layers = layers.push(part);
            }
        }
        Front::Waiting => {
            let title = (t("waiting_title").to_string(), t("waiting_sub").to_string());
            for part in header::title_and_line(look, deck, title) {
                layers = layers.push(part);
            }
            for part in waiting::view(app, look, deck) {
                layers = layers.push(part);
            }
        }
        Front::Page | Front::Home => {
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
        }
    }
    layers.into()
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
