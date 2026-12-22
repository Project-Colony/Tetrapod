//! The window: its state, what each message does, and how it is drawn.

use crate::cli::Launch;
use crate::engine::{Engine, Event, Setup, State, Update};
use crate::i18n::{self, t, t_with};
use crate::instance::{Order, Orders};
use crate::preferences::{self, Language, Prefs};
use crate::{NAME, places, wording};
use colony_ui::Typography;
use colony_ui::preferences::Change;
use colony_ui::theme::{Palette, active_palette, effective_accent};
use colony_ui::widgets;
use iced::keyboard::{self, Key, key::Named};
use iced::widget::{column, container, row, space, stack, text};
use iced::{Element, Length, Subscription, Task, Theme};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Default)]
pub struct App {
    prefs: Prefs,
    /// Where preferences are saved. `None` keeps them in memory: in the tests,
    /// and on a system without a configuration folder.
    prefs_path: Option<PathBuf>,
    preferences_open: bool,
    /// The selected Preferences category, an index into the category list.
    category: usize,
    /// The open sections of the Preferences page, by key.
    expanded: HashSet<String>,
    /// The toast over the bottom of the page.
    notice: Option<String>,
    /// `None` in the tests, and when it could not start.
    engine: Option<Engine>,
    /// What the engine last said.
    state: State,
}

#[derive(Debug, Clone)]
pub enum Message {
    Home,
    /// Sent by the program's name, by the page's Close button and by Escape.
    TogglePreferences,
    Category(usize),
    ToggleSection(&'static str),
    Preference(Change),
    Language(Language),
    DismissNotice,
    Engine(Update),
    /// Another launch of the program asks for something.
    Order(Order),
}

/// Opens the window and stays until it closes.
pub fn run(launch: Launch, orders: Orders) -> iced::Result {
    // iced wants to be able to boot again, and never does.
    let start = Mutex::new(Some((launch, orders)));
    // The Colony fonts: JetBrainsMono Nerd Font for the interface and its
    // glyphs, OpenDyslexic for the accessibility swap, Font Awesome.
    colony_ui::fonts::BYTES
        .into_iter()
        .fold(
            iced::application(
                move || App::boot(start.lock().ok().and_then(|mut start| start.take())),
                App::update,
                App::view,
            ),
            |application, font| application.font(font),
        )
        .title(NAME)
        .theme(App::theme)
        .subscription(App::subscription)
        .default_font(colony_ui::ui_font())
        .run()
}

impl App {
    /// The state at launch, with the saved preferences in effect before the
    /// first frame is drawn.
    fn boot(start: Option<(Launch, Orders)>) -> (Self, Task<Message>) {
        let prefs_path = preferences::file_path();
        let loaded = prefs_path
            .as_deref()
            .map_or(Ok(Prefs::default()), preferences::load);
        let (prefs, error) = match loaded {
            Ok(prefs) => (prefs, None),
            Err(error) => (Prefs::default(), Some(error)),
        };
        // Before the notice below, so it is written in the chosen language.
        prefs.apply();

        let mut app = Self {
            notice: error.map(|error| {
                tracing::warn!("cannot read the preferences: {error}");
                t_with("preferences_load_failed", &[("error", &error)])
            }),
            prefs,
            prefs_path,
            ..Self::default()
        };
        let updates = app.start_engine();
        let orders = start.map_or(Task::none(), |(launch, orders)| {
            app.obey(launch.order);
            Task::run(orders.stream(), Message::Order)
        });
        (app, Task::batch([updates, orders]))
    }

    fn start_engine(&mut self) -> Task<Message> {
        let settings = self.prefs.transfers.clone();
        let started =
            places::engine().and_then(|places| Engine::start(Setup::new(places, settings)));
        match started {
            Ok((engine, updates)) => {
                self.engine = Some(engine);
                Task::run(updates.stream(), Message::Engine)
            }
            Err(error) => {
                tracing::error!("cannot start: {error}");
                self.notice = Some(t_with("engine_failed", &[("error", &error.to_string())]));
                Task::none()
            }
        }
    }

    fn obey(&mut self, order: Order) {
        if let (Order::Add(files), Some(engine)) = (order, &self.engine) {
            engine.add(files.into_iter().map(PathBuf::from).collect());
        }
    }

    pub fn update(&mut self, message: Message) {
        match message {
            Message::Home => self.preferences_open = false,
            Message::TogglePreferences => {
                self.preferences_open = !self.preferences_open;
                self.category = 0;
                self.expanded.clear();
                self.notice = None;
            }
            Message::Category(index) => self.category = index,
            Message::ToggleSection(key) => {
                if !self.expanded.remove(key) {
                    self.expanded.insert(key.to_string());
                }
            }
            Message::Preference(change) => {
                self.prefs.standard.update(change);
                if matches!(change, Change::Theme { .. }) {
                    self.notice = Some(t("theme_applied").to_string());
                }
                self.save_preferences();
            }
            Message::Language(language) => {
                self.prefs.language = language;
                i18n::set_locale(language.locale());
                self.save_preferences();
            }
            Message::DismissNotice => self.notice = None,
            Message::Engine(Update::State(state)) => self.state = *state,
            Message::Engine(Update::Event(event)) => {
                if let Event::Trouble(why) = *event {
                    self.notice = Some(wording::explain(&why));
                }
            }
            Message::Order(order) => self.obey(order),
        }
    }

    /// Writes the preferences after a change; there is no Save button. A
    /// failure is shown, and the change still applies until the window closes.
    fn save_preferences(&mut self) {
        let Some(path) = &self.prefs_path else {
            return;
        };
        if let Err(error) = preferences::save(path, &self.prefs) {
            tracing::warn!("cannot save the preferences: {error}");
            self.notice = Some(t_with(
                "preferences_save_failed",
                &[("error", &error.to_string())],
            ));
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        if !self.preferences_open {
            return Subscription::none();
        }
        keyboard::listen().filter_map(|event| match event {
            keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            } => Some(Message::TogglePreferences),
            _ => None,
        })
    }

    /// The iced theme built from the active palette, so the widgets colony-ui
    /// does not draw (scrollbars, the drop-down list) match the rest.
    pub fn theme(&self) -> Theme {
        let palette = active_palette();
        Theme::custom(
            "Colony",
            iced::theme::Palette {
                background: palette.bg_primary,
                text: palette.text_primary,
                primary: effective_accent(),
                success: palette.success,
                warning: palette.warning,
                danger: palette.error,
            },
        )
    }

    pub fn view(&self) -> Element<'_, Message> {
        // Read once per frame: both text-size preferences, and OpenDyslexic
        // while the dyslexia font is on.
        let typo = Typography::current();

        let content = if self.preferences_open {
            preferences::page(
                &typo,
                &self.prefs,
                &self.expanded,
                self.category,
                self.prefs_path.as_deref(),
            )
        } else {
            home(&typo, &self.state)
        };
        let toast = self.notice.as_ref().map(|notice| {
            container(widgets::toast(&typo, notice, Message::DismissNotice))
                .padding(16)
                .align_bottom(Length::Fill)
        });

        row![
            sidebar(&typo, self.preferences_open),
            stack![content].push(toast),
        ]
        .into()
    }
}

/// The program's name, which opens and closes Preferences, then its sections.
fn sidebar<'a>(typo: &Typography, preferences_open: bool) -> Element<'a, Message> {
    let content = column![
        widgets::identity_button(typo, NAME, 24, preferences_open, Message::TogglePreferences),
        space().height(14),
        widgets::nav_label(typo, t("nav_sections")),
        widgets::nav_item(typo, t("nav_home"), !preferences_open, Message::Home),
        space().height(Length::Fill),
        widgets::nav_hint(typo, &t_with("nav_hint", &[("name", NAME)])),
    ]
    .spacing(10)
    .padding(16)
    // Grows with the text, so a ten-letter name still fits at 1.68x.
    .width(240.0 * typo.scale);

    container(content)
        .height(Length::Fill)
        .style(|_theme| container::background(Palette::BG_SIDEBAR()))
        .into()
}

/// A plain account of the state, until the radar is drawn.
fn home<'a>(typo: &Typography, state: &State) -> Element<'a, Message> {
    let line = |value: String| {
        text(value)
            .size(typo.sz(14))
            .font(typo.regular)
            .color(Palette::TEXT_MUTED())
    };
    let devices = state.devices.iter().map(|device| {
        let here = if device.here {
            "device_here"
        } else {
            "device_away"
        };
        line(t_with(
            here,
            &[("name", &device.name), ("code", device.fingerprint.code())],
        ))
        .into()
    });

    container(
        column![
            text(NAME)
                .size(typo.sz(30))
                .font(typo.bold)
                .color(Palette::TEXT_PRIMARY()),
            line(t("home_empty").to_string()),
            line(t("home_empty_desc").to_string()),
        ]
        .extend(devices)
        .spacing(10),
    )
    .padding(24)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::tests::Folder;
    use colony_ui::FontSize;

    #[test]
    fn the_same_message_opens_and_closes_preferences() {
        let mut app = App::default();

        app.update(Message::TogglePreferences);
        assert!(app.preferences_open);
        app.update(Message::Category(2));
        app.update(Message::ToggleSection("vision"));

        app.update(Message::TogglePreferences);
        assert!(!app.preferences_open);

        app.update(Message::TogglePreferences);
        assert_eq!(app.category, 0, "the page reopens on General");
        assert!(app.expanded.is_empty(), "its sections reopen collapsed");

        app.update(Message::Home);
        assert!(!app.preferences_open, "a section replaces the page");
    }

    #[test]
    fn a_preference_change_is_saved_at_once() {
        let folder = Folder::new("app-save");
        let path = folder.0.join("preferences").join("preferences.json");
        let mut app = App {
            prefs_path: Some(path.clone()),
            ..App::default()
        };

        app.update(Message::Preference(Change::FontSize(FontSize::Large)));
        assert_eq!(app.notice, None);
        app.update(Message::Preference(Change::Theme {
            family: "gruvbox",
            variant: "dark",
        }));
        assert!(app.notice.is_some(), "a theme change raises the toast");

        let saved = preferences::load(&path).unwrap();
        assert_eq!(saved, app.prefs);
        assert_eq!(saved.standard.font_size, FontSize::Large);
    }
}
