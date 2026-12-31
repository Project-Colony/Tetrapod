//! What Tetrapod does on the desktop outside of its window: the icon beside
//! the clock, the notifications, the clipboard, the windows that pick files and
//! the start with the session.
//!
//! The icon and the notifications exist on Linux only. Elsewhere [`Desk`]
//! accepts everything and shows nothing, and the window says what it has to.

pub mod clipboard;
#[cfg(target_os = "linux")]
pub mod drops;
pub mod files;
pub mod given;
pub mod icon;
pub mod script;
pub mod startup;

#[cfg(target_os = "linux")]
mod notifications;
#[cfg(target_os = "linux")]
mod tray;

use crate::engine::Door;
use futures_util::Stream;
use iced::Color;
use tokio::sync::{mpsc, watch};

/// What the user did there, and what the desktop can do.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// Whether the icon is seen.
    Icon(bool),
    /// No notification can be shown, or none with buttons.
    NoButtons,
    Open,
    OpenReceived,
    Quit,
    Door(Door),
    /// Opens the door to everyone for a moment, or closes it.
    Moment(bool),
    /// A click on a notification.
    Chosen(About, Choice),
}

/// What a notification is about. A new one about the same thing replaces the
/// one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum About {
    /// Its number is the one of the request before it: the question, the start
    /// and the end share one notification.
    Transfer(u64),
    Text,
    Trouble,
    /// The window was closed and the program goes on.
    Staying,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// A click on the notification itself, or on its first button.
    Open,
    Accept(u64),
    Refuse(u64),
    ShowFiles,
    Copy,
    /// A parcel waits for another week, or no longer.
    Keep(u64),
    Drop(u64),
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub about: About,
    pub title: String,
    pub body: String,
    /// The buttons, in order.
    pub choices: Vec<(Choice, String)>,
    /// Stays until it is answered or taken back.
    pub waits: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    Show(Notice),
    /// It no longer matters.
    TakeBack(About),
}

/// What the icon and its menu say. Whole sentences: the menu is drawn by the
/// desktop.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub color: Color,
    /// What happens now.
    pub state: String,
    pub open: String,
    pub open_received: String,
    pub doors: [String; 3],
    pub door: Door,
    /// Opens the door for a moment, or closes it when it is open so.
    pub moment: String,
    pub is_open: bool,
    pub quit: String,
}

/// The way to the desktop. One that is not connected keeps silent: in the
/// tests, and where there is nothing to connect to.
pub struct Desk {
    face: watch::Sender<Option<Face>>,
    notices: mpsc::UnboundedSender<Order>,
}

impl Default for Desk {
    fn default() -> Self {
        let (notices, _) = mpsc::unbounded_channel();
        Self {
            face: watch::Sender::new(None),
            notices,
        }
    }
}

impl Desk {
    /// The icon appears with the first face it is given.
    #[cfg(target_os = "linux")]
    pub fn connect() -> (Self, impl Stream<Item = Said> + Send + 'static) {
        let (notices, orders) = mpsc::unbounded_channel();
        let (face, faces) = watch::channel(None);
        let (said, heard) = mpsc::unbounded_channel();
        let work = async move {
            tokio::join!(
                tray::run(faces, said.clone()),
                notifications::run(orders, said)
            );
        };
        (Self { face, notices }, heard_while(heard, work))
    }

    #[cfg(not(target_os = "linux"))]
    pub fn connect() -> (Self, impl Stream<Item = Said> + Send + 'static) {
        let said = futures_util::stream::iter([Said::Icon(false), Said::NoButtons]);
        (Self::default(), said)
    }

    /// One whose orders are read by a test.
    #[cfg(test)]
    pub fn recorded() -> (Self, mpsc::UnboundedReceiver<Order>) {
        let (notices, orders) = mpsc::unbounded_channel();
        let desk = Self {
            notices,
            ..Self::default()
        };
        (desk, orders)
    }

    pub fn wear(&self, face: Face) {
        self.face.send_if_modified(|worn| {
            let is_new = worn.as_ref() != Some(&face);
            *worn = Some(face);
            is_new
        });
    }

    pub fn show(&self, notice: Notice) {
        // Nobody listens in the tests and where there are no notifications.
        let _ = self.notices.send(Order::Show(notice));
    }

    pub fn take_back(&self, about: About) {
        let _ = self.notices.send(Order::TakeBack(about));
    }
}

/// Shows one notification without a window or an icon behind it, and waits until
/// the desktop has it.
pub fn tell(text: &str) {
    #[cfg(target_os = "linux")]
    notifications::once(text);
    #[cfg(not(target_os = "linux"))]
    let _ = text;
}

/// What is heard, as long as `work` goes on beside.
#[cfg(target_os = "linux")]
fn heard_while(
    heard: mpsc::UnboundedReceiver<Said>,
    work: impl Future<Output = ()> + Send + 'static,
) -> impl Stream<Item = Said> + Send + 'static {
    use futures_util::stream::unfold;
    let state = (heard, Some(Box::pin(work)));
    unfold(state, |(mut heard, mut work)| async move {
        loop {
            let Some(running) = &mut work else {
                return heard.recv().await.map(|said| (said, (heard, work)));
            };
            tokio::select! {
                said = heard.recv() => return said.map(|said| (said, (heard, work))),
                () = running => work = None,
            }
        }
    })
}
