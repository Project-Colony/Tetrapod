//! The networks this computer is on, without the ones that only exist inside
//! it: containers, virtual machines and tunnels have no phone to find.

use std::net::{IpAddr, Ipv4Addr};

/// An address of this computer on a real network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lan {
    /// The network card, as the system calls it.
    pub card: String,
    pub address: Ipv4Addr,
    /// How many bits of the address name the network: 24 for a usual home.
    pub prefix: u8,
}

/// Cards made by a program, by the start of their name.
const VIRTUAL: [&str; 16] = [
    "br-",
    "bridge",
    "docker",
    "lxc",
    "lxd",
    "podman",
    "ppp",
    "tailscale",
    "tap",
    "tun",
    "utun",
    "vboxnet",
    "veth",
    "virbr",
    "vmnet",
    "wg",
];

/// Cards whose name says it anywhere.
const VIRTUAL_ANYWHERE: [&str; 3] = ["waydroid", "zerotier", "vethernet"];

/// The addresses of this computer, the main network first.
pub fn lans() -> Vec<Lan> {
    let cards = match if_addrs::get_if_addrs() {
        Ok(cards) => cards,
        Err(error) => {
            tracing::warn!("cannot list the network cards: {error}");
            return Vec::new();
        }
    };
    let mut lans: Vec<Lan> = cards
        .into_iter()
        .filter_map(|card| match (card.ip(), &card.addr) {
            (IpAddr::V4(address), if_addrs::IfAddr::V4(details)) => Some(Lan {
                address,
                prefix: details.prefixlen,
                card: card.name,
            }),
            _ => None,
        })
        .filter(Lan::is_real)
        .collect();
    // A home network before a public address.
    lans.sort_by_key(|lan| !lan.is_home());
    lans
}

impl Lan {
    fn is_real(&self) -> bool {
        let card = self.card.to_lowercase();
        !self.address.is_loopback()
            && !self.address.is_link_local()
            // A line between two computers, such as a tunnel.
            && self.prefix <= 30
            && !VIRTUAL.iter().any(|start| card.starts_with(start))
            && !VIRTUAL_ANYWHERE.iter().any(|part| card.contains(part))
    }

    /// On a private network, where knocking on every door disturbs nobody.
    pub fn is_home(&self) -> bool {
        self.address.is_private()
    }

    /// The network, as a firewall rule writes it: `192.168.1.0/24`.
    pub fn network(&self) -> String {
        let mask = u32::MAX
            .checked_shl(32 - u32::from(self.prefix))
            .unwrap_or(0);
        let network = Ipv4Addr::from(u32::from(self.address) & mask);
        format!("{network}/{}", self.prefix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lan(card: &str, address: [u8; 4], prefix: u8) -> Lan {
        Lan {
            card: card.to_string(),
            address: address.into(),
            prefix,
        }
    }

    #[test]
    fn only_real_cards_are_searched() {
        for (card, address, prefix, real) in [
            ("enp6s0", [192, 168, 1, 10], 24, true),
            ("wlan0", [10, 0, 0, 4], 8, true),
            ("Ethernet", [172, 16, 3, 4], 16, true),
            ("lo", [127, 0, 0, 1], 8, false),
            ("enp6s0", [169, 254, 3, 4], 16, false),
            ("waydroid0", [192, 168, 240, 1], 24, false),
            ("docker0", [172, 17, 0, 1], 16, false),
            ("br-3f2a", [172, 18, 0, 1], 16, false),
            ("virbr0", [192, 168, 122, 1], 24, false),
            ("tailscale0", [100, 101, 1, 1], 32, false),
            ("wg0", [10, 8, 0, 2], 24, false),
            ("vEthernet (WSL)", [172, 20, 0, 1], 20, false),
            ("enp7s0", [10, 9, 9, 9], 32, false),
        ] {
            assert_eq!(lan(card, address, prefix).is_real(), real, "{card}");
        }
        assert!(!lan("enp6s0", [81, 2, 3, 4], 24).is_home());
    }

    #[test]
    fn the_network_is_cut_at_its_prefix() {
        assert_eq!(lan("e", [192, 168, 1, 10], 24).network(), "192.168.1.0/24");
        assert_eq!(lan("e", [172, 16, 3, 4], 16).network(), "172.16.0.0/16");
        assert_eq!(lan("e", [192, 168, 1, 77], 26).network(), "192.168.1.64/26");
        assert_eq!(lan("e", [10, 1, 2, 3], 0).network(), "0.0.0.0/0");
    }
}
