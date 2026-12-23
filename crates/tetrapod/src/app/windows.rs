//! The window comes and goes while the program receives.

use super::{App, Message, Panel};
use crate::NAME;
use crate::desktop::{About, Choice, Notice, icon};
use crate::i18n::{t, t_with};
use crate::preferences::OnClose;
use crate::ui::look::DRAWN_FOR;
use iced::{Size, Task, event, window};

/// The events of the window that matter here. The others come with every frame.
pub(super) fn event(event: iced::Event, _status: event::Status, id: window::Id) -> Option<Message> {
    let iced::Event::Window(event) = event else {
        return None;
    };
    match event {
        window::Event::RedrawRequested(_) | window::Event::Moved(_) => None,
        event => Some(Message::Window(id, event)),
    }
}

pub(super) fn is_wayland() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

impl App {
    pub(super) fn window_said(&mut self, id: window::Id, event: window::Event) -> Task<Message> {
        // One that is being closed can still talk.
        if self.window != Some(id) {
            return Task::none();
        }
        match event {
            window::Event::Opened { size, .. } | window::Event::Resized(size) => self.size = size,
            window::Event::Focused => self.focused = true,
            window::Event::Unfocused => {
                self.focused = false;
                // Its release is told to another window.
                self.shift = false;
            }
            window::Event::CloseRequested => return self.leave(),
            window::Event::Closed => {
                self.window = None;
                self.focused = false;
                self.tell(|engine| engine.watched(false));
            }
            window::Event::FileHovered(_) => self.dragging = true,
            window::Event::FilesHoveredLeft => self.dragging = false,
            window::Event::FileDropped(path) => {
                self.dragging = false;
                self.add(vec![path]);
            }
            _ => {}
        }
        Task::none()
    }

    /// Shows the window in front of the others.
    pub(super) fn come_forward(&mut self) -> Task<Message> {
        match self.window {
            None => self.open_window(),
            Some(_) if self.focused => Task::none(),
            // Wayland lets no program put its window in front, but a new window
            // is. Nothing is lost: the state is not in it.
            Some(id) if is_wayland() => {
                let new = self.open_window();
                Task::batch([window::close(id), new])
            }
            Some(id) => Task::batch([
                window::minimize(id, false),
                window::gain_focus(id),
                window::request_user_attention(id, Some(window::UserAttention::Informational)),
            ]),
        }
    }

    fn open_window(&mut self) -> Task<Message> {
        let accent = colony_ui::effective_accent();
        let size = if self.size == Size::ZERO {
            DRAWN_FOR
        } else {
            self.size
        };
        let (id, open) = window::open(window::Settings {
            size,
            min_size: Some(Size::new(360.0, 320.0)),
            icon: window::icon::from_rgba(icon::rgba(64, accent), 64, 64).ok(),
            exit_on_close_request: false,
            #[cfg(target_os = "linux")]
            platform_specific: window::settings::PlatformSpecific {
                application_id: env!("CARGO_PKG_NAME").to_string(),
                ..window::settings::PlatformSpecific::default()
            },
            ..window::Settings::default()
        });
        self.window = Some(id);
        // Hours may have gone by in the background.
        self.tell(|engine| engine.watched(true));
        // A request that waited for the window can be answered once it is seen.
        Task::batch([open.discard(), self.arm()])
    }

    /// Whether closing the window leaves the program running.
    pub fn stays(&self) -> bool {
        self.has_icon && self.prefs.on_close == OnClose::Stay
    }

    /// Closes the window, and the program with it when nothing would show that
    /// it still runs.
    pub(super) fn leave(&mut self) -> Task<Message> {
        if self.page.open {
            self.apply_typed();
        }
        if !self.stays() {
            return self.quit();
        }
        if !std::mem::replace(&mut self.told_staying, true) {
            self.desk.show(Notice {
                about: About::Staying,
                title: t_with("staying", &[("name", NAME)]),
                body: t("staying_desc").to_string(),
                choices: vec![(Choice::Quit, t("quit").to_string())],
                waits: false,
            });
        }
        self.focused = false;
        self.tell(|engine| engine.watched(false));
        self.window.take().map_or(Task::none(), window::close)
    }

    /// Quits, after a question when something would stop or be lost. The files
    /// that wait are on the disk and leave another day.
    pub(super) fn quit(&mut self) -> Task<Message> {
        let mut transfers = self.state.transfers.iter();
        if transfers.any(|one| one.is_running() || (one.wait().is_some() && one.text.is_some())) {
            let open = self.open(Panel::Quit);
            return Task::batch([self.come_forward(), open]);
        }
        self.quit_now()
    }

    /// The other devices are told that their transfers end, which can take some
    /// seconds: the window is gone by then.
    pub(super) fn quit_now(&mut self) -> Task<Message> {
        let close = self.window.take().map_or(Task::none(), window::close);
        let Some(engine) = self.engine.take() else {
            return Task::batch([close, iced::exit()]);
        };
        let ended = async move { tokio::task::spawn_blocking(move || drop(engine)).await };
        let end = Task::future(ended).then(|_| iced::exit());
        Task::batch([close, end])
    }
}
