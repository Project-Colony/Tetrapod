//! The network cards of this computer: which ones lead to other devices, and
//! which only exist inside it (containers, virtual machines) or go somewhere
//! else (tunnels).

use std::net::{IpAddr, Ipv4Addr};
#[cfg(target_os = "linux")]
use std::path::Path;

/// An address of this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// As the system calls it.
    pub name: String,
    pub address: Ipv4Addr,
    /// How many bits of the address name the network: 24 for a usual home.
    pub prefix: u8,
    pub kind: CardKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardKind {
    /// A cable, or a card that says nothing of itself.
    Wired,
    Wifi,
    /// Made by a program for its containers or its virtual machines.
    Inside,
    /// A VPN.
    Tunnel,
}

/// The start of the names that programs give to the cards they make.
const INSIDE: [&str; 13] = [
    "anbox", "br-", "bridge", "cni", "docker", "incusbr", "lxc", "lxd", "podman", "vboxnet",
    "veth", "virbr", "vmnet",
];
const TUNNELS: [&str; 14] = [
    "cloudflare",
    "ham",
    "ipsec",
    "mullvad",
    "nordlynx",
    "ppp",
    "proton",
    "pvpn",
    "tailscale",
    "tap",
    "tun",
    "utun",
    "vpn",
    "wg",
];

/// The names that say it anywhere.
const INSIDE_ANYWHERE: [&str; 2] = ["waydroid", "vethernet"];

/// How many addresses are tried at most around one of this computer.
const NEIGHBOURHOOD: u8 = 24;

/// The addresses of this computer that something else can have a use for, the
/// main network first.
pub fn cards() -> Vec<Card> {
    let found = match if_addrs::get_if_addrs() {
        Ok(found) => found,
        Err(error) => {
            tracing::warn!("cannot list the network cards: {error}");
            return Vec::new();
        }
    };
    let mut cards: Vec<Card> = found
        .into_iter()
        .filter_map(|card| match (card.ip(), &card.addr) {
            (IpAddr::V4(address), if_addrs::IfAddr::V4(details)) => Some(Card {
                address,
                prefix: details.prefixlen,
                kind: kind_of(&card.name),
                name: card.name,
            }),
            _ => None,
        })
        .filter(|card| !card.address.is_loopback() && !card.address.is_link_local())
        .collect();
    // A home network before a public address.
    cards.sort_by_key(|card| !card.is_home());
    cards
}

/// What the system says of a card, else what its name says.
fn kind_of(name: &str) -> CardKind {
    #[cfg(target_os = "linux")]
    if let Some(kind) = kind_in(Path::new("/sys/class/net"), name) {
        return kind;
    }
    kind_named(name)
}

fn kind_named(name: &str) -> CardKind {
    let name = name.to_lowercase();
    let starts = |starts: &[&str]| starts.iter().any(|start| name.starts_with(start));
    if starts(&INSIDE) || INSIDE_ANYWHERE.iter().any(|part| name.contains(part)) {
        CardKind::Inside
    } else if starts(&TUNNELS) || name.contains("zerotier") {
        CardKind::Tunnel
    } else {
        CardKind::Wired
    }
}

/// What Linux says of a card in its folder of `cards`. A WireGuard tunnel can
/// have any name, and a bridge can be the real network of a computer that also
/// runs virtual machines.
#[cfg(target_os = "linux")]
fn kind_in(cards: &Path, name: &str) -> Option<CardKind> {
    let card = cards.join(name);
    let about = std::fs::read_to_string(card.join("uevent")).unwrap_or_default();
    let is = |kind: &str| about.lines().any(|line| line == format!("DEVTYPE={kind}"));
    if is("wireguard") || card.join("tun_flags").exists() {
        return Some(CardKind::Tunnel);
    }
    if is("wlan") {
        return Some(CardKind::Wifi);
    }
    if is("bridge") {
        let mut ports = std::fs::read_dir(card.join("brif")).ok()?.flatten();
        let is_real = ports.any(|port| cards.join(port.file_name()).join("device").exists());
        return Some(if is_real {
            CardKind::Wired
        } else {
            CardKind::Inside
        });
    }
    None
}

impl Card {
    /// Whether other devices can be on this network.
    pub fn is_lan(&self) -> bool {
        matches!(self.kind, CardKind::Wired | CardKind::Wifi)
            // A line between two computers.
            && self.prefix <= 30
    }

    /// On a private network, where knocking on every door disturbs nobody.
    pub fn is_home(&self) -> bool {
        self.address.is_private()
    }

    fn first(&self) -> u32 {
        u32::from(self.address) & mask(self.prefix)
    }

    /// The network, as a firewall rule writes it: `192.168.1.0/24`.
    pub fn network(&self) -> String {
        format!("{}/{}", Ipv4Addr::from(self.first()), self.prefix)
    }

    pub fn contains(&self, address: Ipv4Addr) -> bool {
        u32::from(address) & mask(self.prefix) == self.first()
    }

    /// Names the part of its network that [`Card::neighbours`] gives.
    pub fn neighbourhood(&self) -> Ipv4Addr {
        let around = mask(self.prefix.max(NEIGHBOURHOOD));
        Ipv4Addr::from(u32::from(self.address) & around)
    }

    /// The addresses of its own network that end differently, 254 at most.
    /// Nothing outside of a private network, whatever its size.
    pub fn neighbours(&self) -> Vec<Ipv4Addr> {
        if !self.is_lan() || !self.is_home() {
            return Vec::new();
        }
        let own = u32::from(self.address);
        let around = mask(self.prefix.max(NEIGHBOURHOOD));
        // The first one names the network, the last one is everybody.
        ((own & around) + 1..(own | !around))
            .filter(|address| *address != own)
            .map(Ipv4Addr::from)
            .collect()
    }
}

/// Whether another device has `address` on a network of these cards. A program
/// that calls from this computer goes through no firewall, whatever the address
/// it uses.
pub fn is_near(cards: &[Card], address: Ipv4Addr) -> bool {
    let mut lans = cards.iter().filter(|card| card.is_lan());
    lans.any(|card| card.contains(address)) && !cards.iter().any(|card| card.address == address)
}

fn mask(prefix: u8) -> u32 {
    u32::MAX.checked_shl(32 - u32::from(prefix)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, address: [u8; 4], prefix: u8) -> Card {
        Card {
            name: name.to_string(),
            address: address.into(),
            prefix,
            kind: kind_named(name),
        }
    }

    #[test]
    fn only_real_cards_are_searched() {
        for (name, address, prefix, real) in [
            ("enp6s0", [192, 168, 1, 10], 24, true),
            ("wlan0", [10, 0, 0, 4], 8, true),
            ("Ethernet", [172, 16, 3, 4], 16, true),
            ("waydroid0", [192, 168, 240, 1], 24, false),
            ("docker0", [172, 17, 0, 1], 16, false),
            ("br-3f2a", [172, 18, 0, 1], 16, false),
            ("virbr0", [192, 168, 122, 1], 24, false),
            ("tailscale0", [100, 101, 1, 1], 32, false),
            ("wg0", [10, 8, 0, 2], 24, false),
            ("proton0", [10, 2, 0, 2], 24, false),
            ("vEthernet (WSL)", [172, 20, 0, 1], 20, false),
            ("enp7s0", [10, 9, 9, 9], 32, false),
        ] {
            let card = card(name, address, prefix);
            assert_eq!(card.is_lan(), real, "{name}");
            assert_eq!(card.neighbours().is_empty(), !real, "{name}");
        }
    }

    #[test]
    fn nobody_is_disturbed_outside_of_the_private_network() {
        assert_eq!(card("enp6s0", [81, 2, 3, 4], 24).neighbours().len(), 0);
        assert_eq!(card("enp6s0", [100, 64, 3, 4], 24).neighbours().len(), 0);

        // A large network is not tried whole, a small one is not left.
        for (prefix, count) in [(8, 253), (16, 253), (24, 253), (26, 61), (30, 1)] {
            let card = card("enp6s0", [192, 168, 1, 77], prefix);
            let neighbours = card.neighbours();
            assert_eq!(neighbours.len(), count, "/{prefix}");
            assert!(neighbours.iter().all(|one| card.contains(*one)));
            assert!(neighbours.iter().all(|one| one.octets()[2] == 1));
            assert!(!neighbours.contains(&card.address));
        }
    }

    #[test]
    fn only_another_device_of_the_local_network_is_near() {
        let cards = [
            card("enp6s0", [192, 168, 1, 10], 24),
            card("waydroid0", [192, 168, 240, 1], 24),
            card("tailscale0", [100, 101, 1, 1], 10),
        ];
        for (address, near) in [
            ([192, 168, 1, 77], true),
            // This computer itself.
            ([192, 168, 1, 10], false),
            ([127, 0, 0, 1], false),
            ([192, 168, 240, 112], false),
            ([100, 101, 1, 2], false),
            ([192, 168, 2, 77], false),
        ] {
            assert_eq!(is_near(&cards, address.into()), near, "{address:?}");
        }
    }

    #[test]
    fn the_network_is_cut_at_its_prefix() {
        assert_eq!(card("e", [192, 168, 1, 10], 24).network(), "192.168.1.0/24");
        assert_eq!(card("e", [172, 16, 3, 4], 16).network(), "172.16.0.0/16");
        assert_eq!(
            card("e", [192, 168, 1, 77], 26).network(),
            "192.168.1.64/26"
        );
        assert_eq!(card("e", [10, 1, 2, 3], 0).network(), "0.0.0.0/0");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_knows_a_tunnel_and_a_real_bridge_whatever_their_name() {
        let folder = tempfile::tempdir().unwrap();
        let write = |path: &str, content: &str| {
            let path = folder.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        };
        write("office/uevent", "DEVTYPE=wireguard\nINTERFACE=office\n");
        write("work/uevent", "INTERFACE=work\n");
        write("work/tun_flags", "0x1002\n");
        write("wlp3s0/uevent", "DEVTYPE=wlan\n");
        write("enp6s0/uevent", "INTERFACE=enp6s0\n");
        write("enp6s0/device/vendor", "0x10ec\n");
        write("veth1/uevent", "\n");
        write("br0/uevent", "DEVTYPE=bridge\n");
        write("br0/brif/enp6s0/state", "3\n");
        write("br0/brif/veth1/state", "3\n");
        write("lab/uevent", "DEVTYPE=bridge\n");
        write("lab/brif/veth1/state", "3\n");
        for (name, kind) in [
            ("office", Some(CardKind::Tunnel)),
            ("work", Some(CardKind::Tunnel)),
            ("wlp3s0", Some(CardKind::Wifi)),
            ("br0", Some(CardKind::Wired)),
            ("lab", Some(CardKind::Inside)),
            ("enp6s0", None),
        ] {
            assert_eq!(kind_in(folder.path(), name), kind, "{name}");
        }
    }
}
