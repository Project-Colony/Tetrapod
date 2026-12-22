//! An address typed by hand.

use super::failure::Failure;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Where a device listens: an IP address or a host name, and a port.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Address {
    pub host: String,
    pub port: u16,
}

impl Address {
    /// Reads what the user typed: `192.168.1.24`, `192.168.1.24:53317`, an IPv6
    /// address, a host name, or `#24` for the end of an address that starts like
    /// `own`, the address of this computer.
    pub fn read(typed: &str, own: Option<Ipv4Addr>, usual_port: u16) -> Result<Self, Failure> {
        let typed = typed.trim();
        let at_usual_port = |host: String| Self {
            host,
            port: usual_port,
        };
        let parsed = if let Some(end) = typed.strip_prefix('#') {
            own.zip(end.parse::<u8>().ok()).map(|(own, end)| {
                let [a, b, c, _] = own.octets();
                at_usual_port(Ipv4Addr::new(a, b, c, end).to_string())
            })
        } else if is_ipv6(typed) {
            Some(at_usual_port(typed.to_string()))
        } else if let Some(rest) = typed.strip_prefix('[') {
            rest.split_once(']').and_then(|(host, port)| {
                let port = match port {
                    "" => usual_port,
                    port => port_of(port.strip_prefix(':')?)?,
                };
                is_ipv6(host).then(|| Self {
                    host: host.to_string(),
                    port,
                })
            })
        } else {
            match typed.split_once(':') {
                Some((host, port)) => port_of(port).map(|port| (host, port)),
                None => Some((typed, usual_port)),
            }
            .filter(|(host, _)| is_host(host))
            .map(|(host, port)| Self {
                host: host.to_string(),
                port,
            })
        };
        parsed.ok_or(Failure::NotAnAddress)
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { host, port } = self;
        if host.contains(':') {
            write!(formatter, "[{host}]:{port}")
        } else {
            write!(formatter, "{host}:{port}")
        }
    }
}

fn port_of(text: &str) -> Option<u16> {
    text.parse().ok().filter(|port| *port != 0)
}

/// With or without the number of the network card: `fe80::1%3`.
fn is_ipv6(text: &str) -> bool {
    let address = match text.split_once('%') {
        Some((address, card)) if card.parse::<u32>().is_ok() => address,
        Some(_) => return false,
        None => text,
    };
    address.parse::<Ipv6Addr>().is_ok()
}

/// An IPv4 address or a host name. Digits and dots alone must be an address:
/// `192.168.1` is a slip, not a name.
fn is_host(text: &str) -> bool {
    if text.parse::<IpAddr>().is_ok() {
        return true;
    }
    let labels = || text.trim_end_matches('.').split('.');
    text.len() <= 253
        && text.chars().any(|c| c.is_ascii_alphabetic())
        && labels().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                && !label.starts_with('-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: Option<Ipv4Addr> = Some(Ipv4Addr::new(192, 168, 1, 10));

    fn read(typed: &str) -> Option<String> {
        let address = Address::read(typed, OWN, 53317).ok()?;
        Some(address.to_string())
    }

    #[test]
    fn every_usual_way_to_write_an_address_is_read() {
        for (typed, expected) in [
            (" 192.168.1.24 ", "192.168.1.24:53317"),
            ("192.168.1.24:4000", "192.168.1.24:4000"),
            ("#24", "192.168.1.24:53317"),
            ("phone.local", "phone.local:53317"),
            ("phone:4000", "phone:4000"),
            ("100.101.102.103", "100.101.102.103:53317"),
            ("fd00::1", "[fd00::1]:53317"),
            ("fe80::1%3", "[fe80::1%3]:53317"),
            ("[fd00::1]:4000", "[fd00::1]:4000"),
        ] {
            assert_eq!(read(typed).as_deref(), Some(expected), "{typed}");
        }
    }

    #[test]
    fn anything_else_is_refused() {
        for typed in [
            "",
            "#",
            "#300",
            "192.168.1",
            "192.168.1.999",
            "192.168.1.24:",
            "192.168.1.24:0",
            "192.168.1.24:99999",
            "https://192.168.1.24",
            "a b",
            "-x",
            "[fd00::1",
            "[fd00::1]4000",
            "phone/../x",
            "fe80::1%eth0",
            "a..b",
        ] {
            assert_eq!(read(typed), None, "{typed}");
        }
        assert!(Address::read("#24", None, 53317).is_err(), "no network");
    }
}
