//! The report a user can copy when a device is not found. In English, for those
//! who will read it. It says what kinds of things are there, never which: no
//! name, no address, no fingerprint, no path.

use super::cause::{Cause, cause};
use super::journal::Journal;
use super::link::Link;
use super::network::{Card, CardKind};
use super::settings::{Door, Settings, USUAL_PORT};
use super::state::{Device, Kind, Reception, Standing, State};
use std::fmt::Write;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::SystemTime;

/// The release of LocalSend whose core is copied here.
const CORE: &str = "1.19.1";

/// The zones that firewalld comes with. Another one was named by the user.
const ZONES: [&str; 9] = [
    "block", "dmz", "drop", "external", "home", "internal", "public", "trusted", "work",
];

pub struct Facts<'a> {
    pub state: &'a State,
    pub cards: &'a [Card],
    pub settings: &'a Settings,
    /// The zone of each network, empty without firewalld.
    pub zones: Vec<&'a str>,
    pub multicast: bool,
    pub journal: &'a Journal,
    pub now: SystemTime,
}

pub fn write(facts: &Facts) -> String {
    let mut text = String::new();
    let mut line = |line: String| {
        // Writing to a string does not fail.
        let _ = writeln!(text, "{line}");
    };
    let Facts {
        state,
        cards,
        settings,
        ..
    } = facts;
    line(format!(
        "Tetrapod {}, LocalSend core {CORE}",
        env!("CARGO_PKG_VERSION")
    ));
    line(system());
    line(format!("Receiving: {}", reception(&state.reception)));
    line(format!(
        "Who can send: {}",
        match settings.door_at(facts.now) {
            Door::Everyone => "everyone, with an agreement",
            Door::Known => "known devices",
            Door::Nobody => "nobody",
        }
    ));
    line(format!(
        "Multicast: {}",
        if facts.multicast { "yes" } else { "no" }
    ));
    line(format!("firewalld: {}", zones(&facts.zones)));
    let before = state.reached_before.map(|when| ago(facts.now, when));
    line(format!(
        "Reached by a device: {}, before on this network: {}",
        if state.reached { "yes" } else { "no" },
        before.unwrap_or("never".to_string())
    ));
    line(format!("Shown to the user: {}", shown(cause(state))));

    line(format!("Network cards: {}", cards.len()));
    for card in *cards {
        line(format!("  {}", about_card(card)));
    }
    line(format!("Devices: {}", state.devices.len()));
    for device in &state.devices {
        line(format!("  {}", about_device(device)));
        for link in &device.links {
            line(format!("    {}", way(link, cards, facts.now)));
        }
    }
    line(format!("Without encryption: {}", state.unencrypted.len()));
    let waiting = state.transfers.iter();
    let waiting = waiting.filter(|transfer| transfer.wait().is_some());
    line(format!("Transfers that wait: {}", waiting.count()));
    line("Last events:".to_string());
    for (when, step) in facts.journal.steps() {
        line(format!("  {}: {step}", ago(facts.now, *when)));
    }
    text.truncate(text.trim_end().len());
    text
}

fn system() -> String {
    let mut parts = vec![format!(
        "{} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    )];
    // Set by the desktop, not by the user.
    for name in ["XDG_CURRENT_DESKTOP", "XDG_SESSION_TYPE"] {
        let value = std::env::var(name).unwrap_or_default();
        let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, ':' | '-');
        if !value.is_empty() && value.len() <= 40 && value.chars().all(is_plain) {
            parts.push(value);
        }
    }
    parts.join(", ")
}

fn reception(reception: &Reception) -> &'static str {
    match reception {
        Reception::Starting => "starting",
        Reception::Open { port: USUAL_PORT } => "open on the usual port",
        Reception::Open { .. } => "open on another port",
        Reception::PortTaken { .. } => "the port is taken",
        Reception::NoIdentity(_) => "the certificate cannot be read",
        Reception::Broken { .. } => "the port cannot be opened",
    }
}

fn zones(zones: &[&str]) -> String {
    if zones.is_empty() {
        return "not running".to_string();
    }
    let named = zones.iter().map(|zone| match ZONES.contains(zone) {
        true => *zone,
        false => "(named by the user)",
    });
    format!("running, zone {}", named.collect::<Vec<_>>().join(", "))
}

fn shown(cause: Option<Cause>) -> &'static str {
    match cause {
        None => "nothing wrong",
        Some(Cause::NoIdentity(_)) => "no certificate",
        Some(Cause::CannotListen { .. }) => "cannot listen",
        Some(Cause::NoNetwork) => "no network",
        Some(Cause::PortTaken { .. }) => "port taken",
        Some(Cause::Firewall) => "probably the firewall",
        Some(Cause::Unencrypted { .. }) => "a device without encryption",
        Some(Cause::Tunnel(_)) => "nobody, a VPN is on",
        Some(Cause::Nobody) => "nobody",
    }
}

fn about_card(card: &Card) -> String {
    let kind = match card.kind {
        CardKind::Wired => "cable or other",
        CardKind::Wifi => "Wi-Fi",
        CardKind::Inside => "containers or virtual machines",
        CardKind::Tunnel => "VPN",
    };
    let place = if card.is_home() { "private" } else { "public" };
    let used = if card.is_lan() { "used" } else { "ignored" };
    format!("{kind}, {place} IPv4 /{}, {used}", card.prefix)
}

fn about_device(device: &Device) -> String {
    let kind = match device.kind {
        Kind::Phone => "phone",
        Kind::Tablet => "tablet",
        Kind::Computer => "computer",
        Kind::Server => "server",
    };
    let standing = match device.standing {
        Standing::Known(_) => "known",
        Standing::Unknown if device.kept => "unknown, typed by hand",
        Standing::Unknown => "unknown",
        Standing::Impostor { .. } => "with the name of another",
    };
    let here = if device.here { "here" } else { "away" };
    format!("{kind}, {standing}, {here}")
}

fn way(link: &Link, cards: &[Card], now: SystemTime) -> String {
    let host = link.address.host.split('%').next().unwrap_or_default();
    let place = if let Ok(address) = host.parse::<Ipv4Addr>() {
        let mut lans = cards.iter().filter(|card| card.is_lan());
        if lans.any(|card| card.contains(address)) {
            "IPv4, this network"
        } else {
            "IPv4, another network"
        }
    } else if host.parse::<Ipv6Addr>().is_ok() {
        "IPv6"
    } else {
        "a host name"
    };
    let port = if link.address.port == USUAL_PORT {
        "usual port"
    } else {
        "another port"
    };
    let when = |date: Option<SystemTime>| date.map_or("never".to_string(), |date| ago(now, date));
    let silent = if link.is_silent() { ", silent now" } else { "" };
    format!(
        "{place}, {port}: it answered {}{silent}, it called {}",
        when(link.answered),
        when(link.called)
    )
}

fn ago(now: SystemTime, when: SystemTime) -> String {
    let seconds = now.duration_since(when).unwrap_or_default().as_secs();
    match seconds {
        0..120 => format!("{seconds} s ago"),
        120..7_200 => format!("{} min ago", seconds / 60),
        7_200..172_800 => format!("{} h ago", seconds / 3_600),
        _ => format!("{} days ago", seconds / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::address::Address;
    use crate::engine::firewall::{Opening, help, rules};
    use crate::engine::invented as made;
    use crate::engine::journal::Step;
    use crate::engine::known::Accept;
    use crate::engine::state::{Me, Tunnel, Unencrypted};
    use crate::engine::{Failure, Fingerprint};
    use std::time::Duration;

    #[test]
    fn the_core_is_the_one_of_the_manifest() {
        let manifest = include_str!("../../Cargo.toml");
        assert!(manifest.contains(&format!("tetrapod-localsend = {{ version = \"{CORE}\"")));
    }

    #[test]
    fn nothing_in_it_says_who_or_where() {
        let now = made::now();
        let fingerprint = Fingerprint::parse(&"B7D2".repeat(16)).unwrap();
        let link = |host: &str| Link {
            answered: Some(now - Duration::from_secs(5)),
            ..Link::to(Address {
                host: host.to_string(),
                port: 41_234,
            })
        };
        let device = Device {
            fingerprint: fingerprint.clone(),
            name: "Ada's phone".to_string(),
            model: "Fairphone".to_string(),
            links: vec![
                link("192.168.7.23"),
                link("fe80::a1b2%3"),
                link("ada-phone.example.ts.net"),
            ],
            standing: Standing::Impostor {
                known_as: Some("Ada's tablet".to_string()),
            },
            ..made::device(made::PHONE)
        };
        let mut known = device.clone();
        known.standing = Standing::Known(Accept::Always);
        let openings = [Opening {
            zone: "adas-home".to_string(),
            network: "192.168.7.0/24".to_string(),
        }];
        let state = State {
            me: Me {
                name: "ada-desktop".to_string(),
                fingerprint: Some(fingerprint.clone()),
                addresses: vec!["192.168.7.10".to_string()],
            },
            reception: Reception::Open { port: 41_235 },
            devices: vec![device, known],
            unencrypted: vec![Unencrypted {
                name: "Attic phone".to_string(),
                kind: Kind::Phone,
                address: "192.168.7.99".to_string(),
                port: 53317,
            }],
            firewall: Some(help(&rules(&openings, 41_235, 53317), &[])),
            tunnel: Some(Tunnel::Other),
            reached: false,
            ..made::alone()
        };
        let card = |name: &str, address: [u8; 4], kind| Card {
            name: name.to_string(),
            address: address.into(),
            prefix: 24,
            kind,
        };
        let cards = [
            card("enp7s0", [192, 168, 7, 10], CardKind::Wired),
            card("wg-ada", [10, 77, 0, 2], CardKind::Tunnel),
        ];
        let settings = Settings {
            name: Some("ada-desktop".to_string()),
            folder: Some("/home/ada/Received".into()),
            ..Settings::default()
        };
        let mut journal = Journal::default();
        let path = "/home/ada/Received".into();
        journal.note(Step::Typed(Err(Failure::FolderMissing { path })));
        let facts = Facts {
            state: &state,
            cards: &cards,
            settings: &settings,
            zones: vec!["adas-home", "public"],
            multicast: true,
            journal: &journal,
            now,
        };
        let text = write(&facts);

        let lower = text.to_lowercase();
        for secret in [
            "ada",
            "phone.",
            "fairphone",
            "attic",
            "192.",
            "10.77",
            "fe80",
            "a1b2",
            "example",
            "b7d2",
            "enp7s0",
            "wg-",
            "41234",
            "41235",
            "/home",
            "received",
            "7.23",
        ] {
            assert!(!lower.contains(secret), "{secret} is in\n{text}");
        }
        for said in [
            "firewalld: running, zone (named by the user), public",
            "Reached by a device: no, before on this network: never",
            "Shown to the user: probably the firewall",
            "  cable or other, private IPv4 /24, used",
            "  VPN, private IPv4 /24, ignored",
            "  phone, known, here",
            "    IPv4, this network, another port: it answered 5 s ago, it called never",
            "    a host name, another port",
            "Without encryption: 1",
            "an address typed by hand: FolderMissing",
        ] {
            assert!(text.contains(said), "{said} is not in\n{text}");
        }
    }
}
