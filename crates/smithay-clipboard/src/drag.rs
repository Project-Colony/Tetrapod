//! What is dragged over the windows of this program. Not in the original, see
//! UPSTREAM.md.
//!
//! A compositor can tell a program of a drag through one data device only, the
//! first one it made. This crate has it, for the clipboard, so the drags are
//! heard here and told to whoever called [`listen`].

use std::io::Read;
use std::sync::Mutex;
use std::time::Duration;

use sctk::data_device_manager::ReadPipe;
use sctk::data_device_manager::data_device::DataDeviceData;
use sctk::data_device_manager::data_offer::DragOffer;
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::calloop::{PostAction, RegistrationToken};
use sctk::reexports::client::Proxy;
use sctk::reexports::client::protocol::wl_data_device::WlDataDevice;
use sctk::reexports::client::protocol::wl_data_device_manager::DndAction;

use crate::mime::MimeType;
use crate::state::State;

/// The most that is read from the other program.
const LONGEST: usize = 1024 * 1024;

/// How long the other program has to give it.
const PATIENCE: Duration = Duration::from_secs(10);

/// The type of a list of files.
const ADDRESSES: &str = "text/uri-list";

/// Something about a drag. Each drag has a number of its own.
#[derive(Debug, Clone, PartialEq)]
pub enum Drag {
    /// Whether drags can be heard at all: there is a window, and its compositor
    /// has a data device.
    Able(bool),
    /// Files or a text came over a window. Where is not said: some compositors
    /// give the middle of the window, wherever the pointer is.
    Enter(u64),
    /// Where the pointer is, in the units of the window.
    Motion(u64, f64, f64),
    /// It went away. Also after a drop, which it does not take back.
    Leave(u64),
    Drop(u64),
    /// What it is made of. It can come before the drop or after it.
    Content(u64, Result<Content, Unread>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// A list of addresses, as the other program wrote it.
    Addresses(Vec<u8>),
    Text(Vec<u8>),
}

/// Why the content is not there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    TooLong,
    TooSlow,
    Broken,
}

type Listener = Box<dyn Fn(Drag) + Send>;

struct Audience {
    listener: Option<Listener>,
    /// How many data devices there are. For a moment two, when a window takes the
    /// place of another one.
    devices: usize,
}

static AUDIENCE: Mutex<Audience> = Mutex::new(Audience { listener: None, devices: 0 });

/// Tells `listener` about each drag from now on, on the thread of the clipboard.
/// It replaces the one before.
pub fn listen(listener: impl Fn(Drag) + Send + 'static) {
    let mut audience = AUDIENCE.lock().unwrap_or_else(|error| error.into_inner());
    listener(Drag::Able(audience.devices > 0));
    audience.listener = Some(Box::new(listener));
}

fn tell(drag: Drag) {
    let audience = AUDIENCE.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(listener) = &audience.listener {
        listener(drag);
    }
}

/// Goes with each data device.
#[derive(Debug)]
pub(crate) struct Presence;

impl Presence {
    pub(crate) fn new() -> Self {
        count(|devices| devices + 1);
        Self
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        count(|devices| devices.saturating_sub(1));
    }
}

fn count(change: impl Fn(usize) -> usize) {
    let mut audience = AUDIENCE.lock().unwrap_or_else(|error| error.into_inner());
    audience.devices = change(audience.devices);
    if let Some(listener) = &audience.listener {
        listener(Drag::Able(audience.devices > 0));
    }
}

/// The drags of a clipboard thread.
#[derive(Default)]
pub(crate) struct Drags {
    current: Option<Current>,
    readings: Vec<Reading>,
}

/// The one that is over a window, or was dropped and is still read.
struct Current {
    number: u64,
    device: WlDataDevice,
    is_dropped: bool,
    is_read: bool,
}

struct Reading {
    number: u64,
    pipe: RegistrationToken,
    clock: RegistrationToken,
}

fn offer_of(device: &WlDataDevice) -> Option<DragOffer> {
    device.data::<DataDeviceData>()?.drag_offer()
}

impl State {
    pub(crate) fn drag_entered(&mut self, device: &WlDataDevice) {
        self.drags.current = None;
        let Some(offer) = offer_of(device) else {
            // Something that only this program can take.
            return;
        };
        let mime = offer.with_mime_types(|types| {
            let has_addresses = types.iter().any(|one| one == ADDRESSES);
            let text = || MimeType::find_allowed(types).map(|mime| mime.to_string());
            has_addresses.then(|| ADDRESSES.to_string()).or_else(text)
        });
        offer.accept_mime_type(offer.serial, mime.clone());
        let Some(mime) = mime else {
            return;
        };
        // Once, here: again at each motion, a quick drop can look like a leave.
        offer.set_actions(DndAction::Copy, DndAction::Copy);

        // A number is never used again, by another clipboard thread either.
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let number = LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        self.drags.current =
            Some(Current { number, device: device.clone(), is_dropped: false, is_read: false });
        tell(Drag::Enter(number));
        // At once: some compositors only drop what was read before.
        match offer.receive(mime.clone()) {
            Ok(pipe) => self.read_drag(number, pipe, mime == ADDRESSES),
            Err(_) => self.drag_was_read(number, Err(Unread::Broken)),
        }
    }

    pub(crate) fn drag_moved(&self, x: f64, y: f64) {
        if let Some(current) = self.drags.current.as_ref().filter(|one| !one.is_dropped) {
            tell(Drag::Motion(current.number, x, y));
        }
    }

    pub(crate) fn drag_left(&mut self) {
        // The one that follows a drop changes nothing.
        let Some(current) = self.drags.current.take_if(|one| !one.is_dropped) else {
            return;
        };
        self.stop_reading(current.number);
        tell(Drag::Leave(current.number));
    }

    pub(crate) fn drag_dropped(&mut self) {
        let Some(current) = &mut self.drags.current else {
            return;
        };
        current.is_dropped = true;
        let number = current.number;
        tell(Drag::Drop(number));
        // Also when it could not be read: as long as the other program is not told,
        // its drag goes on and holds the pointer of the whole desktop.
        if !self.drags.readings.iter().any(|one| one.number == number) {
            self.finish_drag();
        }
    }

    fn drag_was_read(&mut self, number: u64, content: Result<Content, Unread>) {
        let is_whole = content.is_ok();
        tell(Drag::Content(number, content));
        let Some(current) = self.drags.current.as_mut().filter(|one| one.number == number) else {
            return;
        };
        current.is_read = is_whole;
        if current.is_dropped {
            self.finish_drag();
        }
    }

    /// Tells the other program that its drop is done with, and whether it worked.
    fn finish_drag(&mut self) {
        let Some(current) = self.drags.current.take() else {
            return;
        };
        // With the action that the compositor chose in the end. To finish without
        // one is an error of the protocol, which would close the window.
        let Some(offer) = offer_of(&current.device) else {
            return;
        };
        if current.is_read && !offer.selected_action.is_empty() {
            offer.finish();
        }
        offer.destroy();
    }

    fn read_drag(&mut self, number: u64, pipe: ReadPipe, is_addresses: bool) {
        if crate::state::set_non_blocking(std::os::fd::AsRawFd::as_raw_fd(&pipe)).is_err() {
            return self.drag_was_read(number, Err(Unread::Broken));
        }
        let mut content = Vec::new();
        let mut buffer = [0; 16 * 1024];
        let pipe = self.loop_handle.insert_source(pipe, move |_, file, state| {
            // SAFETY: the file is read, and not closed.
            let file = unsafe { file.get_mut() };
            let read = loop {
                match file.read(&mut buffer) {
                    Ok(0) => {
                        let content = std::mem::take(&mut content);
                        break Ok(if is_addresses {
                            Content::Addresses(content)
                        } else {
                            Content::Text(content)
                        });
                    },
                    Ok(count) if content.len() + count > LONGEST => break Err(Unread::TooLong),
                    Ok(count) => content.extend_from_slice(&buffer[..count]),
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        return PostAction::Continue;
                    },
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {},
                    Err(_) => break Err(Unread::Broken),
                }
            };
            if let Some(reading) = state.end_of_reading(number) {
                state.loop_handle.remove(reading.clock);
            }
            state.drag_was_read(number, read);
            PostAction::Remove
        });
        let Ok(pipe) = pipe else {
            return self.drag_was_read(number, Err(Unread::Broken));
        };
        let clock = Timer::from_duration(PATIENCE);
        let clock = self.loop_handle.insert_source(clock, move |_, _, state| {
            if let Some(reading) = state.end_of_reading(number) {
                state.loop_handle.remove(reading.pipe);
            }
            state.drag_was_read(number, Err(Unread::TooSlow));
            TimeoutAction::Drop
        });
        match clock {
            Ok(clock) => self.drags.readings.push(Reading { number, pipe, clock }),
            Err(_) => {
                self.loop_handle.remove(pipe);
                self.drag_was_read(number, Err(Unread::Broken));
            },
        }
    }

    fn end_of_reading(&mut self, number: u64) -> Option<Reading> {
        let at = self.drags.readings.iter().position(|one| one.number == number)?;
        Some(self.drags.readings.remove(at))
    }

    fn stop_reading(&mut self, number: u64) {
        if let Some(reading) = self.end_of_reading(number) {
            self.loop_handle.remove(reading.pipe);
            self.loop_handle.remove(reading.clock);
        }
    }
}
