//! What is in the way, one thing at a time: the first one to put right.

use super::failure::Failure;
use super::state::{Reception, Search, State};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    /// Nothing works until the user has answered.
    NoIdentity(Failure),
    CannotListen {
        detail: String,
    },
    NoNetwork,
    /// Nothing can come in.
    PortTaken {
        port: u16,
        free: Option<u16>,
    },
    /// A device answers this computer and none ever came to it, and firewalld
    /// runs. A clue, not a proof.
    Firewall,
    /// A device is there with its encryption switched off. `alone` when it is
    /// the only one.
    Unencrypted {
        address: String,
        alone: bool,
    },
    /// Nobody answers, and a VPN can be why.
    Tunnel {
        card: String,
    },
    Nobody,
}

/// The cause to show now, if there is one. Nothing is said of a search that is
/// not over.
pub fn cause(state: &State) -> Option<Cause> {
    match &state.reception {
        Reception::Starting => return None,
        Reception::NoIdentity(why) => return Some(Cause::NoIdentity(why.clone())),
        Reception::Broken { detail } => {
            let detail = detail.clone();
            return Some(Cause::CannotListen { detail });
        }
        _ if state.me.addresses.is_empty() => return Some(Cause::NoNetwork),
        Reception::PortTaken { port, free } => {
            let (port, free) = (*port, *free);
            return Some(Cause::PortTaken { port, free });
        }
        Reception::Open { .. } => {}
    }
    if state.search != Search::Idle {
        return None;
    }
    let anyone = state.devices.iter().any(|device| device.here);
    let never_reached = !state.reached && state.reached_before.is_none();
    if anyone && never_reached && state.firewall.is_some() {
        return Some(Cause::Firewall);
    }
    if let Some(plain) = state.unencrypted.first() {
        return Some(Cause::Unencrypted {
            address: plain.address.clone(),
            alone: !anyone,
        });
    }
    if anyone {
        return None;
    }
    Some(match &state.tunnel {
        Some(card) => Cause::Tunnel { card: card.clone() },
        None => Cause::Nobody,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::{alone, calm};
    use crate::engine::firewall::{FirewallHelp, help};
    use crate::engine::state::{Kind, Unencrypted};
    use std::time::SystemTime;

    fn firewalld() -> Option<FirewallHelp> {
        Some(help(&[], 53317, 53317))
    }

    fn plain() -> Vec<Unencrypted> {
        vec![Unencrypted {
            name: "Phone".to_string(),
            kind: Kind::Phone,
            address: "192.168.1.77".to_string(),
            port: 53317,
        }]
    }

    #[test]
    fn the_first_thing_to_put_right_hides_the_others() {
        let taken = Reception::PortTaken {
            port: 53317,
            free: Some(53318),
        };
        let everything = || State {
            reception: taken.clone(),
            firewall: firewalld(),
            unencrypted: plain(),
            tunnel: Some("wg0".to_string()),
            reached: false,
            ..alone()
        };
        let open = Reception::Open { port: 53317 };
        let on_plain = |alone| Cause::Unencrypted {
            address: "192.168.1.77".to_string(),
            alone,
        };
        let on_tunnel = Cause::Tunnel {
            card: "wg0".to_string(),
        };
        let port = Cause::PortTaken {
            port: 53317,
            free: Some(53318),
        };

        type Change = fn(&mut State);
        // Each line puts right what the one before it said.
        let steps: [(&str, Change, Option<Cause>); 6] = [
            (
                "no network",
                |state| state.me.addresses.clear(),
                Some(Cause::NoNetwork),
            ),
            (
                "the port",
                |state| state.me.addresses = vec!["192.168.1.12".to_string()],
                Some(port),
            ),
            (
                "a device in the clear",
                |state| state.reception = Reception::Open { port: 53317 },
                Some(on_plain(true)),
            ),
            (
                "the VPN",
                |state| state.unencrypted.clear(),
                Some(on_tunnel),
            ),
            ("nobody", |state| state.tunnel = None, Some(Cause::Nobody)),
            ("the firewall", |state| state.devices = calm().devices, {
                Some(Cause::Firewall)
            }),
        ];
        let mut state = everything();
        for (name, change, expected) in steps {
            change(&mut state);
            assert_eq!(cause(&state), expected, "{name}");
        }

        for (name, state, expected) in [
            ("all is well", calm(), None),
            (
                "it was reached another day",
                State {
                    firewall: firewalld(),
                    reached: false,
                    reached_before: Some(SystemTime::UNIX_EPOCH),
                    ..calm()
                },
                None,
            ),
            (
                "no firewall that Tetrapod knows",
                State {
                    reached: false,
                    ..calm()
                },
                None,
            ),
            (
                "one of them in the clear",
                State {
                    unencrypted: plain(),
                    ..calm()
                },
                Some(on_plain(false)),
            ),
            (
                "a VPN that hides nobody",
                State {
                    tunnel: Some("wg0".to_string()),
                    ..calm()
                },
                None,
            ),
            (
                "still searching",
                State {
                    search: Search::Neighbours(253),
                    reception: open,
                    tunnel: Some("wg0".to_string()),
                    ..alone()
                },
                None,
            ),
            ("starting", State::default(), None),
        ] {
            assert_eq!(cause(&state), expected, "{name}");
        }
    }
}
