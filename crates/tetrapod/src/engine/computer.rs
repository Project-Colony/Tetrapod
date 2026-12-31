//! What the engine asks of the computer it runs on. The real one is
//! `crate::computer`; the tests have one of their own, with the network and the
//! firewall they need.

use super::network::Card;
use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use std::any::Any;
use std::path::{Path, PathBuf};

/// Keeps the computer awake until it is dropped.
pub type Awake = Box<dyn Any + Send>;

pub trait Computer: std::fmt::Debug + Send + Sync {
    /// The network cards that have an address.
    fn cards(&self) -> Vec<Card>;

    /// The zone firewalld puts a card in. `None` without firewalld.
    fn zone_of(&self, card: String) -> BoxFuture<'static, Option<String>>;

    /// Says something each time the computer wakes up, where a service tells.
    fn wakes(&self) -> BoxStream<'static, ()>;

    /// Asks the computer not to go to sleep. `None` where it cannot be asked.
    fn stay_awake(&self) -> BoxFuture<'static, Option<Awake>>;

    /// Where received files go when the user has not chosen a folder.
    fn downloads(&self) -> PathBuf;

    /// What is free in a folder. `None` when it cannot be asked.
    fn room(&self, folder: &Path) -> Option<u64> {
        fs4::available_space(folder).ok()
    }
}
