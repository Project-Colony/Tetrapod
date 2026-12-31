//! Preferences: what is open on the page, and each change, which applies and is
//! saved at once.

use super::{App, Message, after};
use crate::desktop::files::{self, Picked};
use crate::desktop::{icon, script, startup};
use crate::engine::{Door, Engine, Rule, Settings};
use crate::i18n::{self, t, t_with};
use crate::preferences::{self, Language, OnClose};
use colony_ui::preferences::Change;
use iced::Task;
use std::collections::HashSet;
use std::time::Duration;

/// A field is applied when the user stops typing: the name and the port close
/// and open the door again.
const TYPING: Duration = Duration::from_millis(900);

/// The Preferences page.
#[derive(Debug, Default)]
pub struct Page {
    pub open: bool,
    /// An index into the list of categories.
    pub category: usize,
    /// The open sections, by key.
    pub expanded: HashSet<String>,
    pub name: String,
    pub port: String,
    /// The entry of the autostart folder is there.
    pub starts_with_session: bool,
    /// Nautilus has our script in its menu.
    pub has_script: bool,
    /// Counts what is typed: only the last one is applied.
    typed: u64,
}

impl Page {
    /// The index of the category about the network.
    pub const NETWORK: usize = 5;

    /// The port typed, if it is one that a user can take.
    pub fn valid_port(&self) -> Option<u16> {
        let port = self.port.trim().parse::<u16>().ok()?;
        (port >= 1024).then_some(port)
    }
}

#[derive(Debug, Clone)]
pub enum Edit {
    Category(usize),
    Section(&'static str),
    Standard(Change),
    Language(Language),
    StartWithSession(bool),
    /// Adds the script to the menu of Nautilus, or removes it.
    Script(bool),
    /// Whether the last exchanges are written down.
    Remembers(bool),
    OnClose(OnClose),
    Name(String),
    Port(String),
    /// The user stopped typing.
    Typed(u64),
    Door(Door),
    Limit(u64),
    DayLimit(u64),
    /// Picks the folder of a new rule, or of one that is there.
    PickRule(Option<usize>),
    RuleFolder(Option<usize>, Picked),
    RuleKinds(usize, String),
    RemoveRule(usize),
    PickFolder,
    Folder(Picked),
    UsualFolder,
}

impl App {
    pub(super) fn toggle_preferences(&mut self) -> Task<Message> {
        if self.page.open {
            self.apply_typed();
        }
        self.page = Page {
            open: !self.page.open,
            name: self.shown_name().to_string(),
            port: self.prefs.transfers.port.to_string(),
            starts_with_session: self.page.starts_with_session,
            has_script: self.page.has_script,
            typed: self.page.typed + 1,
            ..Page::default()
        };
        self.notice = None;
        Task::none()
    }

    /// The name of this computer: the chosen one, else the one the system gives.
    fn shown_name(&self) -> &str {
        let chosen = self.prefs.transfers.name.as_deref();
        chosen.unwrap_or(&self.state.me.name)
    }

    /// Opens Preferences on one category.
    pub(super) fn open_category(&mut self, category: usize) {
        if !self.page.open {
            let _ = self.toggle_preferences();
        }
        self.page.category = category;
    }

    pub(super) fn edit(&mut self, edit: Edit) -> Task<Message> {
        match edit {
            Edit::Category(index) => self.open_category(index),
            Edit::Section(key) => {
                if !self.page.expanded.remove(key) {
                    self.page.expanded.insert(key.to_string());
                }
            }
            Edit::Standard(change) => {
                self.prefs.standard.update(change);
                let saved = self.save();
                if saved && matches!(change, Change::Theme { .. }) {
                    return self.say(t("theme_applied").to_string());
                }
            }
            Edit::Language(language) => {
                self.prefs.language = language;
                i18n::set_locale(language.locale());
                self.save();
                // Its name is in the language of the program.
                if self.page.has_script {
                    self.page.has_script = repair_script();
                }
            }
            Edit::StartWithSession(on) => self.start_with_session(on),
            Edit::Script(on) => self.put_script(on),
            Edit::Remembers(on) => self.set(|settings| settings.remembers = on),
            Edit::OnClose(on_close) => {
                self.prefs.on_close = on_close;
                self.save();
            }
            Edit::Name(name) => {
                self.page.name = name;
                return self.typed();
            }
            Edit::Port(port) => {
                self.page.port = port;
                return self.typed();
            }
            Edit::Typed(number) => {
                if self.page.typed == number {
                    self.apply_typed();
                }
            }
            Edit::Door(door) => self.choose_door(door),
            Edit::DayLimit(limit) => self.set(|settings| settings.day_limit = limit),
            Edit::PickRule(at) => {
                let title = t("pick_rule").to_string();
                let picked = move |picked| Message::Edit(Edit::RuleFolder(at, picked));
                return Task::perform(files::pick_folder(title), picked);
            }
            Edit::RuleFolder(at, Picked::Paths(mut paths)) => {
                if let Some(folder) = paths.pop() {
                    self.set(|settings| match at {
                        Some(at) => {
                            if let Some(rule) = settings.rules.get_mut(at) {
                                rule.folder = folder;
                            }
                        }
                        None => settings.rules.push(Rule {
                            extensions: String::new(),
                            folder,
                        }),
                    });
                }
            }
            Edit::RuleFolder(_, Picked::Nothing) => {}
            Edit::RuleFolder(_, Picked::NoPicker) => self.fail(t("no_picker").to_string()),
            Edit::RuleKinds(at, kinds) => self.set(|settings| {
                if let Some(rule) = settings.rules.get_mut(at) {
                    rule.extensions = kinds;
                }
            }),
            Edit::RemoveRule(at) => self.set(|settings| {
                if at < settings.rules.len() {
                    settings.rules.remove(at);
                }
            }),
            Edit::Limit(limit) => self.set(|settings| settings.limit = limit),
            Edit::PickFolder => {
                let title = t("pick_received").to_string();
                let picked = |picked| Message::Edit(Edit::Folder(picked));
                return Task::perform(files::pick_folder(title), picked);
            }
            Edit::Folder(Picked::Paths(mut paths)) => {
                self.set(|settings| settings.folder = paths.pop());
            }
            Edit::Folder(Picked::Nothing) => {}
            Edit::Folder(Picked::NoPicker) => self.fail(t("no_picker").to_string()),
            Edit::UsualFolder => self.set(|settings| settings.folder = None),
        }
        Task::none()
    }

    fn typed(&mut self) -> Task<Message> {
        self.page.typed += 1;
        after(TYPING, Message::Edit(Edit::Typed(self.page.typed)))
    }

    /// Takes what is in the fields. A port that cannot be one is left alone,
    /// and the page says so.
    pub(super) fn apply_typed(&mut self) {
        let typed = self.page.name.trim();
        // One that was only read goes on following the system.
        let name = if typed == self.shown_name() {
            self.prefs.transfers.name.clone()
        } else {
            Some(typed.to_string()).filter(|name| !name.is_empty())
        };
        let port = self.page.valid_port();
        self.set(|settings| {
            settings.name = name;
            settings.port = port.unwrap_or(settings.port);
        });
    }

    /// Who can ask from now on: a door that was open for a moment closes.
    pub(super) fn choose_door(&mut self, door: Door) {
        self.set(|settings| {
            settings.door = door;
            settings.open_until = None;
        });
    }

    /// Changes what the engine follows.
    pub(super) fn set(&mut self, change: impl FnOnce(&mut Settings)) {
        let before = self.prefs.transfers.clone();
        change(&mut self.prefs.transfers);
        if self.prefs.transfers != before {
            let settings = self.prefs.transfers.clone();
            self.tell(|engine: &Engine| engine.configure(settings));
            self.save();
        }
    }

    fn start_with_session(&mut self, on: bool) {
        let Some(entry) = startup::entry() else {
            return;
        };
        let done = if on {
            startup::program()
                .and_then(|program| startup::add(&entry, &program, icon::file().as_deref()))
        } else {
            startup::remove(&entry)
        };
        match done {
            Ok(()) => self.page.starts_with_session = on,
            Err(error) => {
                tracing::warn!("cannot change the start with the session: {error}");
                let vars = [
                    ("path", &*entry.display().to_string()),
                    ("detail", &error.to_string()),
                ];
                self.fail(t_with("failure_storage", &vars));
            }
        }
    }

    fn put_script(&mut self, on: bool) {
        let Some(folder) = script::folder() else {
            return;
        };
        let done = if on {
            startup::program().and_then(|program| script::add(&folder, &program))
        } else {
            script::remove(&folder)
        };
        match done {
            Ok(()) => self.page.has_script = on,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let path = folder.join(t("script_name")).display().to_string();
                self.fail(t_with("script_taken", &[("path", &path)]));
            }
            Err(error) => {
                tracing::warn!("cannot change the menu of Nautilus: {error}");
                let vars = [
                    ("path", &*folder.display().to_string()),
                    ("detail", &error.to_string()),
                ];
                self.fail(t_with("failure_storage", &vars));
            }
        }
    }

    /// Writes the preferences after a change; there is no Save button. A
    /// failure is shown, and the change still applies until the program ends.
    fn save(&mut self) -> bool {
        let Some(path) = &self.prefs_path else {
            return true;
        };
        let saved = preferences::save(path, &self.prefs);
        if let Err(error) = &saved {
            tracing::warn!("cannot save the preferences: {error}");
            let error = error.to_string();
            self.fail(t_with("preferences_save_failed", &[("error", &error)]));
        }
        saved.is_ok()
    }
}

/// Whether Tetrapod starts with the session. An update can have moved the
/// program: the entry follows it.
pub(super) fn repair_startup() -> bool {
    let Some(entry) = startup::entry().filter(|entry| entry.exists()) else {
        return false;
    };
    let repaired = startup::program()
        .and_then(|program| startup::repair(&entry, &program, icon::file().as_deref()));
    if let Err(error) = repaired {
        tracing::warn!("cannot repair the start with the session: {error}");
    }
    true
}

/// The same for the script of Nautilus, whose name follows the language too.
pub(super) fn repair_script() -> bool {
    let Some(folder) = script::folder() else {
        return false;
    };
    let repaired = startup::program().and_then(|program| script::repair(&folder, &program));
    if let Err(error) = repaired {
        tracing::warn!("cannot repair the menu of Nautilus: {error}");
    }
    script::find(&folder).is_some()
}
