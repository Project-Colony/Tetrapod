//! What is in the way, one thing at a time: the first one to put right.

use super::failure::Failure;
use super::state::{Reception, Search, State, Tunnel};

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
    /// A device of the local network answers this computer and none ever came to
    /// it, and firewalld runs. A clue, not a proof.
    Firewall,
    /// A device is there with its encryption switched off. `alone` when it is
    /// the only one.
    Unencrypted {
        address: String,
        alone: bool,
    },
    /// Nobody answers, and a VPN can be why.
    Tunnel(Tunnel),
    Nobody,
}

/// The cause to show now, if there is one. Nothing is said of a search that is
/// not over.
pub fn cause(state: &State) -> Option<Cause> {
    let anyone = state.devices.iter().any(|device| device.here);
    match &state.reception {
        Reception::Starting => return None,
        Reception::NoIdentity(why) => return Some(Cause::NoIdentity(why.clone())),
        Reception::Broken { detail } => {
            let detail = detail.clone();
            return Some(Cause::CannotListen { detail });
        }
        // A VPN alone can lead to someone.
        _ if state.me.addresses.is_empty() && !(anyone && state.tunnel.is_some()) => {
            return Some(Cause::NoNetwork);
        }
        Reception::PortTaken { port, free } => {
            let (port, free) = (*port, *free);
            return Some(Cause::PortTaken { port, free });
        }
        Reception::Open { .. } => {}
    }
    if state.search != Search::Idle {
        return None;
    }
    // The rules of the firewall are for the local network: they would change
    // nothing for a device that only a VPN leads to.
    let anyone_near = state.devices.iter().any(|one| one.here && one.near);
    if anyone_near && state.firewall.is_some() && !state.was_ever_reached() {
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
    Some(state.tunnel.map_or(Cause::Nobody, Cause::Tunnel))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::firewall::{FirewallHelp, help};
    use crate::engine::invented::{alone, calm};
    use crate::engine::state::{Kind, Me, Unencrypted};
    use std::time::SystemTime;

    fn firewalld() -> Option<FirewallHelp> {
        Some(help(&[], &[]))
    }

    fn plain() -> Vec<Unencrypted> {
        vec![Unencrypted {
            name: "Phone".to_string(),
            kind: Kind::Phone,
            address: "192.168.1.77".to_string(),
            port: 53317,
        }]
    }

    /// Every device answers, none of them on the local network.
    fn far_away() -> State {
        let mut state = State {
            firewall: firewalld(),
            tunnel: Some(Tunnel::Tailscale),
            reached: false,
            ..calm()
        };
        for device in &mut state.devices {
            device.near = false;
        }
        state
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
            tunnel: Some(Tunnel::Other),
            reached: false,
            ..alone()
        };
        let open = Reception::Open { port: 53317 };
        let on_plain = |alone| Cause::Unencrypted {
            address: "192.168.1.77".to_string(),
            alone,
        };
        let on_tunnel = Cause::Tunnel(Tunnel::Other);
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
                    tunnel: Some(Tunnel::Other),
                    ..calm()
                },
                None,
            ),
            (
                "still searching",
                State {
                    search: Search::Neighbours(253),
                    reception: open,
                    tunnel: Some(Tunnel::Other),
                    ..alone()
                },
                None,
            ),
            ("starting", State::default(), None),
            ("a device that only a VPN leads to", far_away(), None),
            (
                "the same without any local network",
                State {
                    me: Me::default(),
                    ..far_away()
                },
                None,
            ),
        ] {
            assert_eq!(cause(&state), expected, "{name}");
        }
    }
}
