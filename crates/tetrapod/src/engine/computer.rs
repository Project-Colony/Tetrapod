//! What the engine asks of the computer it runs on. The tests have one of their
//! own, with the network and the firewall they need.

use super::network::{self, Card};
use super::{firewall, sleep};
use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;

pub trait Computer: std::fmt::Debug + Send + Sync {
    /// The network cards that have an address.
    fn cards(&self) -> Vec<Card>;

    /// The zone firewalld puts a card in. `None` without firewalld.
    fn zone_of(&self, card: String) -> BoxFuture<'static, Option<String>>;

    /// Says something each time the computer wakes up.
    fn wakes(&self) -> BoxStream<'static, ()>;
}

/// The real one.
#[derive(Debug)]
pub struct ThisComputer;

impl Computer for ThisComputer {
    fn cards(&self) -> Vec<Card> {
        network::cards()
    }

    fn zone_of(&self, card: String) -> BoxFuture<'static, Option<String>> {
        Box::pin(async move { firewall::zone_of(&card).await })
    }

    fn wakes(&self) -> BoxStream<'static, ()> {
        sleep::wakes()
    }
}
