//! This computer, as the engine sees it: its network cards, its firewall, its
//! sleep and its folder of received files. Everything here asks the system, so
//! the engine does not have to know which one it is.

#[cfg(target_os = "linux")]
mod firewalld;
#[cfg(target_os = "linux")]
mod logind;

use crate::engine::computer::{Awake, Computer};
use crate::engine::network::{self, Card};
use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use std::path::PathBuf;

#[derive(Debug)]
pub struct ThisComputer;

impl Computer for ThisComputer {
    fn cards(&self) -> Vec<Card> {
        network::cards()
    }

    #[cfg(target_os = "linux")]
    fn zone_of(&self, card: String) -> BoxFuture<'static, Option<String>> {
        Box::pin(async move { firewalld::zone_of(&card).await })
    }

    #[cfg(not(target_os = "linux"))]
    fn zone_of(&self, _card: String) -> BoxFuture<'static, Option<String>> {
        Box::pin(std::future::ready(None))
    }

    #[cfg(target_os = "linux")]
    fn wakes(&self) -> BoxStream<'static, ()> {
        logind::wakes()
    }

    #[cfg(not(target_os = "linux"))]
    fn wakes(&self) -> BoxStream<'static, ()> {
        Box::pin(futures_util::stream::pending())
    }

    #[cfg(target_os = "linux")]
    fn stay_awake(&self) -> BoxFuture<'static, Option<Awake>> {
        Box::pin(logind::stay_awake())
    }

    #[cfg(not(target_os = "linux"))]
    fn stay_awake(&self) -> BoxFuture<'static, Option<Awake>> {
        Box::pin(std::future::ready(None))
    }

    fn downloads(&self) -> PathBuf {
        downloads()
    }
}

/// Where files arrive until the user chooses a folder, under the name the
/// system gives it.
pub fn downloads() -> PathBuf {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))
        .unwrap_or_default()
}
