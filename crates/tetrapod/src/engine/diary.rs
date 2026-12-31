//! What is written down about a transfer while it comes in: that it has begun,
//! the folders made for it, and each file that arrived. Before anything is in
//! its place, so that the next one goes on there even after a crash.
//!
//! The lists can be long, so nothing here runs on the task that hears
//! everything, except for the end.

use super::begun::{self, Begun, Rest};
use super::fingerprint::Fingerprint;
use super::landing::Old;
use super::ledger::{self, Entry, Pen};
use super::made::Folders;
use std::collections::HashSet;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

/// The folders that are noted at once. shortcut: a crash forgets the others of a
/// transfer with more top folders than that, which are noted at the end; append
/// to the lists instead of writing them again if that is ever missed.
const AT_ONCE: usize = 20;

pub struct Diary {
    device: Fingerprint,
    /// The lists of what was received.
    lists: PathBuf,
    /// Held while anything but a file is noted.
    folders: Arc<Mutex<Folders>>,
    begun: Begun,
    /// The transfer that this one goes on with.
    on: Option<String>,
    /// `None` when nothing can be written.
    pen: OnceLock<Option<Pen>>,
    made: AtomicUsize,
    is_closed: AtomicBool,
}

impl Diary {
    pub fn new(
        device: Fingerprint,
        lists: PathBuf,
        folders: Arc<Mutex<Folders>>,
        begun: Begun,
        on: Option<String>,
    ) -> Self {
        Self {
            device,
            lists,
            folders,
            begun,
            on,
            pen: OnceLock::new(),
            made: AtomicUsize::new(0),
            is_closed: AtomicBool::new(false),
        }
    }

    /// Notes that the transfer has begun, once.
    pub fn open(&self) -> Option<&Pen> {
        let pen = self.pen.get_or_init(|| {
            let _guard = self.guard()?;
            let on = self.on.as_deref();
            say(begun::begin(
                &self.lists,
                &self.device,
                self.begun.clone(),
                on,
            ));
            say(Pen::open(&ledger::path(&self.lists, &self.device)))
        });
        pen.as_ref()
    }

    /// Notes a file that is in its place.
    pub fn arrived(&self, entry: &Entry) {
        if let Some(pen) = self.open() {
            pen.note(entry);
        }
    }

    /// Notes a folder made for this transfer, before a file is in it.
    pub fn made(&self, folder: &Old) {
        self.open();
        if self.made.fetch_add(1, Ordering::Relaxed) >= AT_ONCE {
            return;
        }
        if let Some(mut folders) = self.guard() {
            say(folders.note(&self.device, std::slice::from_ref(folder)));
            let session = &self.begun.session;
            say(begun::made(&self.lists, &self.device, session, folder));
        }
    }

    /// Notes the end, with the folders that were made or completed, and the
    /// files that arrived. The user may not want the others any more.
    pub fn end(&self, folders: &[Old], arrived: &HashSet<Rest>, is_wanted: bool) {
        self.open();
        let Some(mut list) = self.guard() else { return };
        say(list.note(&self.device, folders));
        let mut all = folders.to_vec();
        let begun = self.begun.folders.iter();
        all.extend(begun.filter(|old| !folders.contains(old)).cloned());
        let session = &self.begun.session;
        say(begun::end(
            &self.lists,
            &self.device,
            session,
            all,
            arrived,
            is_wanted,
        ));
    }

    /// The device is forgotten: nothing more is written about it.
    pub fn close(&self) {
        let _guard = self.guard();
        self.is_closed.store(true, Ordering::Relaxed);
    }

    /// `None` once it is closed.
    fn guard(&self) -> Option<MutexGuard<'_, Folders>> {
        let folders = self.folders.lock().expect("no panic while it is held");
        (!self.is_closed.load(Ordering::Relaxed)).then_some(folders)
    }
}

/// A list that cannot be written costs a question the next time, and nothing
/// else.
fn say<T>(result: io::Result<T>) -> Option<T> {
    result
        .inspect_err(|error| tracing::warn!("cannot note what comes in: {error}"))
        .ok()
}
