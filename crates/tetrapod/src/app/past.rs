//! The last exchanges with a device: what its card shows of them, and what can
//! be done with one.

use super::{App, Message, Undo};
use crate::desktop::{clipboard, files};
use crate::engine::memory::Exchange;
use crate::engine::{Engine, Fingerprint, Post};
use crate::i18n::t;
use iced::Task;
use std::path::PathBuf;

/// The list on the card of a device.
#[derive(Debug, Default)]
pub struct Past {
    pub is_open: bool,
    /// The device and the exchange whose actions show.
    device: Option<Fingerprint>,
    pub chosen: Option<u64>,
    /// Whether something of it is still on the disk, once that is known.
    pub is_there: Option<bool>,
}

/// What to do with the files of an exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Send,
    Show,
    Copy,
}

impl App {
    /// Shows what can be done with an exchange, or hides it again.
    pub(super) fn choose_exchange(&mut self, device: Fingerprint, id: u64) -> Task<Message> {
        if self.past.chosen == Some(id) {
            self.past.chosen = None;
            return Task::none();
        }
        self.past = Past {
            is_open: true,
            device: Some(device),
            chosen: Some(id),
            is_there: None,
        };
        let paths = self.exchange().map(paths).unwrap_or_default();
        // A disk can be slow, or no longer there.
        let look = async move {
            let look = move || paths.iter().any(|path| path.exists());
            tokio::task::spawn_blocking(look).await
        };
        Task::perform(look, move |found| {
            Message::ExchangeSeen(id, found.unwrap_or(false))
        })
    }

    fn exchange(&self) -> Option<&Exchange> {
        let device = self.device(self.past.device.as_ref()?)?;
        let id = self.past.chosen?;
        device.exchanges.iter().find(|one| one.id == id)
    }

    pub(super) fn act_on_exchange(&mut self, act: Act) -> Task<Message> {
        let Some(exchange) = self.exchange() else {
            return Task::none();
        };
        let paths = paths(exchange);
        match act {
            Act::Send => {
                let post = Post {
                    paths,
                    without: exchange.without.clone(),
                    ..Post::default()
                };
                let device = self.past.device.clone();
                self.panel = None;
                if let Some(device) = device {
                    self.tell(|engine: &Engine| engine.post(device, post));
                }
                Task::none()
            }
            Act::Show => {
                let first = paths.first().and_then(|path| path.parent());
                let folder = first.map(PathBuf::from).unwrap_or_default();
                Task::perform(files::show_items(paths), move |is_shown| {
                    Message::Shown(folder.clone(), is_shown)
                })
            }
            Act::Copy => Task::perform(clipboard::put_files(paths), Message::FilesCopied),
        }
    }

    pub(super) fn clear_exchanges(&mut self, device: Fingerprint) -> Task<Message> {
        self.past.chosen = None;
        self.tell(|engine| engine.clear_exchanges(device));
        self.offer(t("exchanges_cleared").to_string(), Undo::Exchanges)
    }
}

fn paths(exchange: &Exchange) -> Vec<PathBuf> {
    exchange.paths.iter().map(|path| path.0.clone()).collect()
}
