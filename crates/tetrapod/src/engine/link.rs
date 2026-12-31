//! The ways to a device: its addresses, and when each direction last worked.

use super::address::Address;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::time::SystemTime;

/// How many are kept for a device: home, work, and its other card.
pub const MOST: usize = 4;

/// An address of a device. Both directions are told apart: a firewall on one
/// side cuts one of them and leaves the other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    #[serde(flatten)]
    pub address: Address,
    /// When it last answered this computer there.
    #[serde(default)]
    pub answered: Option<SystemTime>,
    /// When it last came to this computer from there.
    #[serde(default)]
    pub called: Option<SystemTime>,
    /// The port of this computer it came to then. A firewall can let that one in
    /// and no other.
    #[serde(default)]
    pub called_port: Option<u16>,
    /// When it last did not answer there, since Tetrapod started.
    #[serde(skip)]
    pub failed: Option<SystemTime>,
}

impl Link {
    pub fn to(address: Address) -> Self {
        Self {
            address,
            answered: None,
            called: None,
            called_port: None,
            failed: None,
        }
    }

    /// The last thing tried there had no answer.
    pub fn is_silent(&self) -> bool {
        self.failed > self.answered
    }
}

/// Adds what was just learnt to `links`, the most recent one first. An address
/// is there once: the port of a device can change.
pub fn learn(links: &mut Vec<Link>, mut new: Link) {
    let same = |old: &Link| old.address.host == new.address.host;
    if let Some(at) = links.iter().position(same) {
        let old = links.remove(at);
        if new.answered < old.answered {
            new.address.port = old.address.port;
        }
        new.answered = new.answered.max(old.answered);
        if new.called <= old.called {
            new.called = old.called;
            new.called_port = old.called_port;
        }
        new.failed = new.failed.max(old.failed);
    }
    links.insert(0, new);
    links.sort_by_key(|link| Reverse(link.answered.max(link.called)));
    links.truncate(MOST);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(seconds: u64) -> Option<SystemTime> {
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
    }

    fn link(host: &str, port: u16) -> Link {
        Link::to(Address {
            host: host.to_string(),
            port,
        })
    }

    #[test]
    fn each_direction_keeps_its_last_time() {
        let mut links = Vec::new();
        learn(
            &mut links,
            Link {
                answered: at(10),
                ..link("a", 1)
            },
        );
        // It called from there, and says that it listens on another port.
        learn(
            &mut links,
            Link {
                called: at(20),
                called_port: Some(53318),
                ..link("a", 2)
            },
        );
        learn(
            &mut links,
            Link {
                failed: at(30),
                ..link("a", 1)
            },
        );
        let expected = Link {
            answered: at(10),
            called: at(20),
            called_port: Some(53318),
            failed: at(30),
            ..link("a", 1)
        };
        assert_eq!(links, [expected], "the port that answered stays");
        assert!(links[0].is_silent());

        learn(
            &mut links,
            Link {
                answered: at(40),
                ..link("a", 2)
            },
        );
        assert_eq!(links[0].address.port, 2);
        assert!(!links[0].is_silent());

        // An older call says nothing new.
        let older = Link {
            called: at(15),
            called_port: Some(53317),
            ..link("a", 2)
        };
        learn(&mut links, older);
        assert_eq!(
            (links[0].called, links[0].called_port),
            (at(20), Some(53318))
        );
    }

    #[test]
    fn the_one_that_worked_last_is_first_and_the_oldest_goes() {
        let mut links = Vec::new();
        for (host, answered, called) in [
            ("a", at(50), None),
            ("b", None, at(60)),
            ("c", None, None),
            ("d", at(10), None),
            ("e", at(20), None),
        ] {
            let link = Link {
                answered,
                called,
                ..link(host, 1)
            };
            learn(&mut links, link);
        }
        let hosts: Vec<&str> = links.iter().map(|link| &*link.address.host).collect();
        assert_eq!(hosts, ["b", "a", "e", "d"]);
    }

    #[test]
    fn the_list_of_the_first_version_is_read() {
        let old = r#"[{"host": "192.168.1.21", "port": 53317}]"#;
        let links: Vec<Link> = serde_json::from_str(old).unwrap();
        assert_eq!(links, [link("192.168.1.21", 53317)]);
        let written = serde_json::to_string(&links).unwrap();
        assert!(!written.contains("failed"), "{written}");
        assert_eq!(serde_json::from_str::<Vec<Link>>(&written).unwrap(), links);
    }
}
