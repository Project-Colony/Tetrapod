//! The Preferences page: the categories of the Colony kit, then what comes in,
//! the known devices and the network.

use super::cards::{forget_label, impostor_warning, no_rules, trust, undo_desc};
use super::name;
use crate::app::{App, Edit, Message, Panel, Trust};
use crate::desktop::script;
use crate::desktop::startup::{self, OwnFile};
use crate::engine::state::{Device, Reception, Standing};
use crate::engine::{Accept, Door};
use crate::i18n::{t, t_with};
use crate::preferences::{Language, OnClose};
use crate::ui::Look;
use crate::ui::controls::{choice, cross, field, link, outline, sample, scroll, tick, words};
use crate::ui::look::typography;
use crate::ui::reach::Reach;
use crate::{logging, wording};
use colony_ui::Typography;
use colony_ui::widgets::{self, ABOUT_CATEGORY, PreferencesView, STANDARD_CATEGORIES};
use iced::alignment::Vertical;
use iced::widget::{Column, Row, column, container, row, space};
use iced::{Element, Length, Padding};
use std::path::PathBuf;
use std::time::SystemTime;

/// The margins of a field, which is then as high as the lists of the kit.
const FIELD: [f32; 2] = [4.0, 10.0];

/// The scrollable part, for the keyboard.
pub const PAGE: &str = "page";

/// The shortcuts, as pairs of string keys: what to press, what happens.
const SHORTCUTS: [(&str, &str); 17] = [
    ("keys_tab", "shortcut_tab"),
    ("keys_enter", "shortcut_enter"),
    ("keys_digits", "shortcut_digits"),
    ("keys_several", "shortcut_several"),
    ("keys_files", "shortcut_files"),
    ("keys_folder", "shortcut_folder"),
    ("keys_paste", "shortcut_paste"),
    ("keys_undo", "shortcut_undo"),
    ("keys_text", "shortcut_text"),
    ("keys_send_text", "shortcut_send_text"),
    ("keys_list", "shortcut_list"),
    ("keys_address", "shortcut_address"),
    ("keys_search", "shortcut_search"),
    ("keys_answer", "shortcut_answer"),
    ("keys_preferences", "shortcut_preferences"),
    ("keys_escape", "shortcut_escape"),
    ("keys_quit", "shortcut_quit"),
];

const GIGABYTE: u64 = 1_000_000_000;
/// The choices for the most a trusted device can send. The last has no limit.
const LIMITS: [u64; 5] = [
    GIGABYTE / 2,
    GIGABYTE,
    5 * GIGABYTE,
    20 * GIGABYTE,
    u64::MAX,
];

/// The same for a whole day.
const DAY_LIMITS: [u64; 5] = [
    GIGABYTE,
    5 * GIGABYTE,
    20 * GIGABYTE,
    100 * GIGABYTE,
    u64::MAX,
];
/// Each one is a line on the page.
const MOST_RULES: usize = 8;

pub fn view<'a>(app: &'a App, look: &Look) -> Element<'a, Message> {
    // The page has the sizes of the kit, whatever the window.
    let typo = typography();
    let kit = PreferencesView::new(
        typo,
        &app.prefs.standard,
        &app.page.expanded,
        |change| Message::Edit(Edit::Standard(change)),
        section_message,
    );
    let page = Page {
        app,
        typo,
        look: look.with_text(typo),
    };
    let content: Element<'a, Message> = match app.page.category {
        0 => kit
            .general()
            .push(page.startup())
            .push(page.file_manager())
            .push(page.language())
            .push(page.shortcuts())
            .into(),
        1 => kit.appearance().into(),
        2 => kit.accessibility().into(),
        3 => page.reception(),
        4 => page.devices(),
        crate::app::Page::NETWORK => page.network(),
        _ => page.about(),
    };
    let own = [
        "preferences_cat_reception",
        "preferences_cat_devices",
        "preferences_cat_network",
        ABOUT_CATEGORY,
    ];
    let labels: Vec<&'static str> = STANDARD_CATEGORIES.into_iter().chain(own).map(t).collect();
    let select = |index| Message::Edit(Edit::Category(index));

    let content = scroll(
        look,
        container(Reach::new(content, look)).padding(Padding::ZERO.right(12.0).bottom(24.0)),
    )
    .id(PAGE)
    .height(Length::Fill);
    let head = widgets::preferences_header(&typo, Message::TogglePreferences);
    let head = Reach::new(head, look);
    let body: Element<'a, Message> = if app.size.width < 640.0 * typo.scale {
        let categories = labels.iter().enumerate().map(|(index, label)| {
            let chosen = index == app.page.category;
            choice(&page.look, label, chosen, select(index)).into()
        });
        column![Row::with_children(categories).spacing(4).wrap(), content]
            .spacing(16)
            .into()
    } else {
        let categories = widgets::category_list(&typo, labels, app.page.category, select);
        row![Reach::new(categories, look), content].into()
    };
    // One row with and without something that waits, so that the page keeps
    // what it scrolled.
    let top = row![
        name(app, look),
        container(super::header::behind_page(app, look)).width(Length::Fill),
    ]
    .spacing(24)
    .align_y(Vertical::Center);
    column![top, head, body]
        .spacing(16)
        .padding(Padding::from([20.0, 26.0]))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn section_message(key: &'static str) -> Message {
    Message::Edit(Edit::Section(key))
}

pub fn door_label(door: Door) -> &'static str {
    t(match door {
        Door::Everyone => "door_everyone",
        Door::Known => "door_known",
        Door::Nobody => "door_nobody",
    })
}

struct Page<'a> {
    app: &'a App,
    typo: Typography,
    look: Look,
}

impl<'a> Page<'a> {
    fn section(
        &self,
        key: &'static str,
        title: &str,
        content: Column<'a, Message>,
    ) -> Element<'a, Message> {
        let expanded = self.app.page.expanded.contains(key);
        widgets::collapsible_section(
            &self.typo,
            t(title),
            expanded,
            section_message(key),
            content.into(),
        )
    }

    fn heading(&self, title: &str, description: &str) -> Column<'a, Message> {
        widgets::category_heading(&self.typo, t(title), t(description))
    }

    /// A setting with its control on the right, or under it in a narrow
    /// window.
    fn setting(
        &self,
        title: &str,
        description: &str,
        control: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let about = column![
            words(&self.look, t(title), 13.0, self.look.heading),
            self.say(t(description)),
        ]
        .spacing(3);
        if self.app.size.width < 760.0 * self.typo.scale {
            column![about, control.into()].spacing(8).into()
        } else {
            row![about.width(Length::Fill), control.into()]
                .spacing(20)
                .align_y(Vertical::Center)
                .into()
        }
    }

    fn say(&self, text: impl Into<String>) -> Element<'a, Message> {
        words(&self.look, text, 12.0, self.look.muted).into()
    }

    /// Lines for a terminal or a file, with a button that copies them.
    fn sample(&self, lines: &[String]) -> Element<'a, Message> {
        self.sample_with(lines, Message::Copy(lines.join("\n")))
    }

    fn sample_with(&self, lines: &[String], copy: Message) -> Element<'a, Message> {
        let look = &self.look;
        let copy = outline(look, t("copy"), Some(copy));
        row![
            container(sample(look, lines, 12.0)).width(Length::Fill),
            copy
        ]
        .spacing(12)
        .align_y(Vertical::Center)
        .into()
    }

    fn startup(&self) -> Element<'a, Message> {
        let app = self.app;
        let look = &self.look;
        let mut content = Column::new().spacing(8);
        if startup::entry().is_none() {
            content = content.push(self.say(t("startup_not_here")));
            return self.section("startup", "preferences_section_startup", content);
        }
        let starts = app.page.starts_with_session;
        let start = Message::Edit(Edit::StartWithSession(!starts));
        content = content
            .push(tick(look, t("startup_session"), starts, start))
            .push(self.say(t("startup_session_desc")));
        // These desktops have a file of their own for it.
        if let (true, Some(file), Ok(program)) = (starts, OwnFile::current(), startup::program()) {
            let vars = [("name", crate::NAME), ("file", file.name())];
            content = content
                .push(self.say(t_with("startup_own_file", &vars)))
                .push(self.sample(&[file.line(&program)]));
        }
        let stays = app.prefs.on_close == OnClose::Stay;
        let next = if stays { OnClose::Quit } else { OnClose::Stay };
        content = content
            .push(space().height(6))
            .push(tick(
                look,
                t("startup_stay"),
                stays,
                Message::Edit(Edit::OnClose(next)),
            ))
            .push(self.say(t(if app.has_icon {
                "startup_stay_desc"
            } else {
                "startup_no_icon"
            })));
        self.section("startup", "preferences_section_startup", content)
    }

    /// The entry in the menu of Nautilus.
    fn file_manager(&self) -> Option<Element<'a, Message>> {
        script::folder()?;
        let look = &self.look;
        let has_script = self.app.page.has_script;
        let change = Message::Edit(Edit::Script(!has_script));
        let mut content = Column::new()
            .spacing(8)
            .push(tick(look, t("script_switch"), has_script, change))
            .push(self.say(t_with("script_desc", &[("entry", t("script_name"))])));
        if !script::has_nautilus() {
            content = content.push(self.say(t("script_no_nautilus")));
        }
        Some(self.section("files", "preferences_section_files", content))
    }

    fn language(&self) -> Element<'a, Message> {
        let options = Language::ALL.map(|choice| (choice, t(choice.label_key()).to_string()));
        let chosen = &self.app.prefs.language;
        let list = widgets::dropdown(&self.typo, options, chosen, |language| {
            Message::Edit(Edit::Language(language))
        });
        let content = column![
            widgets::section_description(&self.typo, t("preferences_language_desc")),
            self.setting(
                "preferences_language",
                "preferences_language_auto_desc",
                list
            ),
        ];
        self.section("language", "preferences_section_language", content)
    }

    fn shortcuts(&self) -> Element<'a, Message> {
        let look = &self.look;
        let lines = SHORTCUTS.iter().map(|(keys, action)| {
            row![
                words(look, t(keys), 13.0, look.heading).width(170.0 * self.typo.scale),
                words(look, t(action), 13.0, look.muted).width(Length::Fill),
            ]
            .into()
        });
        let content = Column::with_children(lines).spacing(8);
        self.section("shortcuts", "preferences_section_shortcuts", content)
    }

    /// Who can send, and where it goes.
    fn reception(&self) -> Element<'a, Message> {
        let app = self.app;
        let look = &self.look;
        let settings = &app.prefs.transfers;
        let name = field(look, &app.state.me.name, &app.page.name, |name| {
            Message::Edit(Edit::Name(name))
        })
        .padding(FIELD)
        .width(260.0 * self.typo.scale);

        let doors = [Door::Everyone, Door::Known, Door::Nobody]
            .map(|door| (door, door_label(door).to_string()));
        let door = widgets::dropdown(&self.typo, doors, &settings.door, |door| {
            Message::Edit(Edit::Door(door))
        });
        let label = |limit| match limit {
            u64::MAX => t("limit_none").to_string(),
            limit => wording::size(limit),
        };
        // One written by hand in the file is shown too.
        let options = |all: [u64; 5], chosen: u64| {
            let mut all = all.to_vec();
            if !all.contains(&chosen) {
                all.insert(0, chosen);
            }
            all.into_iter().map(move |limit| (limit, label(limit)))
        };
        let limits = options(LIMITS, settings.limit);
        let limit = widgets::dropdown(&self.typo, limits, &settings.limit, |limit| {
            Message::Edit(Edit::Limit(limit))
        });
        let limits = options(DAY_LIMITS, settings.day_limit);
        let day = widgets::dropdown(&self.typo, limits, &settings.day_limit, |limit| {
            Message::Edit(Edit::DayLimit(limit))
        });
        let left = app.open_for();
        // Already open for good.
        let moment = (left.is_some() || settings.door != Door::Everyone).then(|| {
            let (label, message) = match left {
                Some(left) => {
                    let left = [("time", &*wording::lasting(left))];
                    (t_with("door_close_now", &left), Message::Moment(false))
                }
                None => (t("door_moment").to_string(), Message::Moment(true)),
            };
            self.setting(
                "door_moment_title",
                "door_moment_desc",
                outline(look, &label, Some(message)),
            )
        });

        let change = Some(Message::Edit(Edit::PickFolder));
        let folder = app.received_folder().display().to_string();
        let usual = settings.folder.is_some().then(|| {
            let usual = Message::Edit(Edit::UsualFolder);
            link(look, t("usual_folder"), usual)
        });
        let folder = column![
            self.setting(
                "reception_folder",
                "reception_folder_desc",
                outline(look, t("change"), change),
            ),
            words(look, folder, 13.0, look.text),
        ]
        .push(usual)
        .spacing(4);

        self.heading("preferences_cat_reception", "reception_desc")
            .spacing(16)
            .push(self.setting("reception_name", "reception_name_desc", name))
            .push(self.setting("reception_door", "reception_door_desc", door))
            .push(moment)
            .push(self.setting("reception_limit", "reception_limit_desc", limit))
            .push(self.setting("reception_day", "reception_day_desc", day))
            .push(folder)
            .push(self.rules())
            .into()
    }

    /// The folders of some kinds of files.
    fn rules(&self) -> Element<'a, Message> {
        let look = &self.look;
        let rules = self.app.prefs.transfers.rules.iter().enumerate();
        let rules = rules.map(|(at, rule)| {
            let kinds = field(look, t("rule_kinds"), &rule.extensions, move |kinds| {
                Message::Edit(Edit::RuleKinds(at, kinds))
            })
            .padding(FIELD)
            .width(190.0 * self.typo.scale);
            let folder = rule.folder.display().to_string();
            row![
                kinds,
                words(look, folder, 13.0, look.text).width(Length::Fill),
                link(look, t("change"), Message::Edit(Edit::PickRule(Some(at)))),
                cross(look, Message::Edit(Edit::RemoveRule(at))),
            ]
            .spacing(12)
            .align_y(Vertical::Center)
            .into()
        });
        let is_full = self.app.prefs.transfers.rules.len() >= MOST_RULES;
        let add = (!is_full).then_some(Message::Edit(Edit::PickRule(None)));
        column![self.setting(
            "rules_title",
            "rules_desc",
            outline(look, t("rule_add"), add)
        )]
        .extend(rules)
        .spacing(8)
        .into()
    }

    /// The known devices, and what they may do.
    fn devices(&self) -> Element<'a, Message> {
        let known = self.app.state.devices.iter();
        let known = known.filter_map(|device| match &device.standing {
            Standing::Known(accept) => {
                Some(self.device(device, &device.name, self.coming_in(device, *accept)))
            }
            // Known too, under the name it had.
            Standing::Impostor {
                known_as: Some(name),
            } => {
                let warning = impostor_warning(Some(name));
                let warning = words(&self.look, warning, 12.0, self.look.error);
                Some(self.device(device, name, warning))
            }
            _ => None,
        });
        let known: Vec<_> = known.collect();
        let remembers = self.app.prefs.transfers.remembers;
        let change = Message::Edit(Edit::Remembers(!remembers));
        let memory = column![
            tick(&self.look, t("remembers"), remembers, change),
            self.say(t("remembers_desc")),
        ]
        .spacing(3);
        let page = self
            .heading("preferences_cat_devices", "devices_desc")
            .spacing(16)
            .push(memory);
        if known.is_empty() {
            page.push(self.say(t("devices_none"))).into()
        } else {
            page.push(Column::with_children(known).spacing(18)).into()
        }
    }

    fn device(
        &self,
        device: &Device,
        name: &str,
        detail: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        let look = &self.look;
        let id = &device.fingerprint;
        let is_asked = self.app.about_to_forget.as_ref() == Some(id);
        let waiting = self.app.waiting_for(id).len();
        let forget = forget_label(is_asked, waiting);
        let code = t_with("code", &[("code", id.code())]);
        let seen = super::devices::seen(self.app, device);
        column![
            row![
                words(look, name, 14.0, look.heading)
                    .font(self.typo.bold)
                    .width(Length::Fill),
                link(look, forget, Message::Forget(id.clone())),
            ]
            .spacing(12)
            .align_y(Vertical::Center),
            self.say(format!("{code}, {seen}")),
            detail.into(),
        ]
        .spacing(2)
        .into()
    }

    /// How it comes in, and where its files go.
    fn coming_in(&self, device: &'a Device, accept: Accept) -> Element<'a, Message> {
        let look = &self.look;
        let id = &device.fingerprint;
        let now = self.app.now.unwrap_or_else(SystemTime::now);
        let choose = |trust: Trust| Message::Accept(id.clone(), trust.accept(now));
        let left = wording::trusted_for(accept, self.app.now).map(|left| self.say(left));
        let folder = match &device.folder {
            Some(folder) => folder.display().to_string(),
            None => t("own_folder_usual").to_string(),
        };
        let usual = device.folder.is_some().then(|| {
            let usual = Message::UsualFolder(id.clone());
            link(look, t("usual_folder_short"), usual)
        });
        let habit = |completes| Message::Habit(id.clone(), completes);
        column![self.say(t("trust_title"))]
            .push(trust::choices(look, Trust::of(accept, now), choose))
            .push(left)
            .push(trust::habit(look, device.completes, habit))
            .push(
                row![
                    self.say(t_with("own_folder", &[("folder", &folder)])),
                    link(look, t("change"), Message::PickOwnFolder(id.clone())),
                ]
                .push(usual)
                .spacing(12)
                .align_y(Vertical::Center)
                .wrap(),
            )
            .spacing(3)
            .padding(Padding::ZERO.top(5))
            .into()
    }

    fn network(&self) -> Element<'a, Message> {
        let app = self.app;
        let look = &self.look;
        let port = field(look, "53317", &app.page.port, |port| {
            Message::Edit(Edit::Port(port))
        })
        .padding(FIELD)
        .width(110.0 * self.typo.scale);
        let is_wrong = app.page.valid_port().is_none();
        let wrong = is_wrong.then(|| words(look, t("port_wrong"), 12.0, look.error));
        let is_unusual = app.prefs.transfers.port != crate::engine::USUAL_PORT;
        let unusual = (is_unusual && !is_wrong).then(|| self.say(t("port_unusual")));

        let me = &app.state.me;
        let reception = match &app.state.reception {
            Reception::Open { port } if !me.addresses.is_empty() => {
                let addresses = me.addresses.join(", ");
                let port = port.to_string();
                t_with(
                    "network_open",
                    &[("addresses", &addresses), ("port", &port)],
                )
            }
            _ => super::header::summary(app),
        };
        let reached = t(if app.state.reached {
            "network_reached"
        } else {
            "network_not_reached"
        });
        let mine = me.fingerprint.as_ref().map(|fingerprint| {
            column![
                words(look, t("network_code"), 13.0, look.heading),
                self.say(t("network_code_desc")),
                words(look, fingerprint.groups(), 12.0, look.text),
            ]
            .spacing(4)
        });
        let firewall: Element<'a, Message> = match &app.state.firewall {
            Some(help) => column![
                self.say(t("firewall_desc")),
                self.sample_with(&help.open, Message::CopyRules),
                self.say(t(undo_desc(help))),
                self.sample(&help.undo),
            ]
            .spacing(8)
            .into(),
            None => self.say(t(no_rules(app))),
        };
        let reception = column![words(look, reception, 13.0, look.text), self.say(reached)];
        self.heading("preferences_cat_network", "network_desc")
            .spacing(16)
            .push(reception.spacing(3))
            .push(self.setting("network_port", "network_port_desc", port))
            .push(wrong)
            .push(unusual)
            .push(mine)
            .push(
                column![
                    words(look, t("firewall_section"), 13.0, look.heading),
                    firewall
                ]
                .spacing(3),
            )
            .push(self.setting(
                "report_title",
                "report_desc",
                outline(look, t("report_see"), Some(Message::Open(Panel::Report))),
            ))
            .into()
    }

    fn about(&self) -> Element<'a, Message> {
        let look = &self.look;
        let line = |value: String| words(look, value, 13.0, look.text);
        let path_line = |key, path: Option<PathBuf>| {
            let path = path.map_or(t("preferences_about_no_folder").to_string(), |path| {
                path.display().to_string()
            });
            line(t_with(key, &[("path", &path)]))
        };
        let data = colony_ui::paths::locate::data_dir(crate::NAME).ok();
        self.heading(ABOUT_CATEGORY, "preferences_about_desc")
            .push(line(t_with(
                "preferences_about_version",
                &[("version", env!("CARGO_PKG_VERSION"))],
            )))
            .push(line(t("preferences_about_license").to_string()))
            .push(line(t("preferences_about_localsend").to_string()))
            .push(line(t_with(
                "preferences_about_source",
                &[("url", env!("CARGO_PKG_REPOSITORY"))],
            )))
            .push(path_line(
                "preferences_about_file",
                crate::preferences::file_path(),
            ))
            .push(path_line("preferences_about_data", data))
            .push(path_line("preferences_about_log", logging::file_path()))
            .into()
    }
}
