//! An invented network for the tests: the one of the design, and what goes
//! wrong with it.

use super::address::Address;
use super::firewall::{FirewallHelp, Opening, help, rules};
use super::link::Link;
use super::state::{
    Count, Device, Direction, Fate, Here, Item, Kind, Me, Offer, OfferedFile, OldFolder, Parcel,
    Peer, Phase, Reception, Request, Search, Standing, State, Transfer,
};
use super::{Accept, Fingerprint};
use std::time::{Duration, SystemTime};

pub fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

/// Each number gives another device. 3 has the code of the design.
pub fn fingerprint(number: u8) -> Fingerprint {
    let start = if number == 3 {
        "A3F9".to_string()
    } else {
        format!("{number:02X}7E")
    };
    Fingerprint::parse(&format!("{start}{}", "5C01".repeat(15))).unwrap()
}

pub const PHONE: u8 = 1;
pub const LAPTOP: u8 = 2;
pub const TABLET: u8 = 3;

pub fn device(number: u8) -> Device {
    let (name, kind, model, standing) = match number {
        PHONE => (
            "Téléphone",
            Kind::Phone,
            "Pixel 9",
            Standing::Known(Accept::Ask),
        ),
        LAPTOP => (
            "PC portable",
            Kind::Computer,
            "Linux",
            Standing::Known(Accept::Ask),
        ),
        TABLET => ("Tablette", Kind::Tablet, "Galaxy Tab", Standing::Unknown),
        4 => (
            "Serveur",
            Kind::Server,
            "Linux",
            Standing::Known(Accept::Always),
        ),
        _ => ("Appareil", Kind::Phone, "Android", Standing::Unknown),
    };
    let kept = matches!(standing, Standing::Known(_));
    Device {
        fingerprint: fingerprint(number),
        name: name.to_string(),
        kind,
        model: model.to_string(),
        standing,
        here: true,
        last_seen: now(),
        links: vec![Link {
            answered: Some(now() - Duration::from_secs(40)),
            called: Some(now() - Duration::from_secs(7_300)),
            called_port: Some(53317),
            ..Link::to(Address {
                host: format!("192.168.1.{}", 20 + number),
                port: 53317,
            })
        }],
        near: true,
        kept,
        seat: kept.then(|| number - 1),
        folder: None,
        completes: false,
        is_silenced: false,
    }
}

pub fn peer(number: u8) -> Peer {
    let device = device(number);
    Peer {
        fingerprint: device.fingerprint,
        name: device.name,
        kind: device.kind,
    }
}

pub fn item(id: u64, name: &str, files: u64, bytes: u64) -> Item {
    Item {
        id,
        path: format!("/home/ada/{name}").into(),
        name: name.to_string(),
        folder: files > 1,
        files,
        bytes,
        counting: false,
        left_out: [].into(),
        going_to: Vec::new(),
    }
}

pub fn parcel() -> Parcel {
    Parcel {
        items: vec![
            item(1, "Vacances", 9, 61_400_000),
            item(2, "Billets de train.pdf", 1, 412_000),
            item(3, "plan-du-quartier.png", 1, 2_100_000),
            item(4, "Recettes.odt", 1, 88_000),
        ],
        fate: Fate::Ready,
    }
}

/// The parcel when it waits for the phone, as the engine shows it then.
pub fn parked() -> Parcel {
    let mut parcel = parcel();
    parcel.fate = Fate::Parked;
    for item in &mut parcel.items {
        item.going_to = vec![fingerprint(PHONE)];
    }
    parcel
}

/// 62 % of 84 MB, at 9 MB/s.
pub fn sending() -> Transfer {
    Transfer {
        id: 10,
        direction: Direction::Sending,
        peer: peer(PHONE),
        title: "Vacances".to_string(),
        text: None,
        files: Count { done: 7, total: 12 },
        bytes: Count {
            done: 39_700_000,
            total: 64_000_000,
        },
        speed: Some(9_000_000),
        silent: None,
        phase: Phase::Moving,
        failures: Vec::new(),
        known: 0,
        refused: 0,
        folder: None,
        received: Vec::new(),
        renewed: Vec::new(),
        kept_until: None,
        ticket: None,
        was_heard: false,
        unkept: None,
    }
}

pub fn received() -> Transfer {
    Transfer {
        id: 11,
        direction: Direction::Receiving,
        peer: peer(LAPTOP),
        title: "photos.zip".to_string(),
        files: Count { done: 1, total: 1 },
        bytes: Count {
            done: 84_000_000,
            total: 84_000_000,
        },
        phase: Phase::Done,
        folder: Some("/home/ada/Téléchargements".into()),
        received: vec!["/home/ada/Téléchargements/photos.zip".into()],
        ..sending()
    }
}

pub fn offered(names: &[(&str, u64)]) -> Offer {
    let files: Vec<_> = names
        .iter()
        .map(|(name, bytes)| OfferedFile {
            name: name.to_string(),
            bytes: *bytes,
            here: Here::New,
            odd: None,
            elsewhere: None,
        })
        .collect();
    Offer::Files {
        files: files.into(),
        folder: "/home/ada/Téléchargements".into(),
        free: Some(212_000_000_000),
        old: [].into(),
    }
}

/// The folder of a phone, of which most of the photos came another day, with a
/// file that hides and one that never comes in.
pub fn camera() -> Offer {
    let photo = |number: u16, here| OfferedFile {
        name: format!("Camera/IMG_{number:04}.jpg"),
        bytes: 3_200_000,
        here,
        odd: None,
        elsewhere: None,
    };
    let new = (313..=326).map(|number| photo(number, Here::New));
    let old = (1..=312).map(|number| photo(number, Here::Already));
    Offer::Files {
        files: new.chain(old).collect(),
        folder: "/home/ada/Téléchargements".into(),
        free: Some(212_000_000_000),
        old: [OldFolder {
            sent: "Camera".to_string(),
            name: "Camera".to_string(),
            new: "Camera (1)".to_string(),
            is_usual: false,
        }]
        .into(),
    }
}

pub fn request() -> Request {
    Request {
        id: 20,
        from: peer(LAPTOP),
        standing: Standing::Known(Accept::Ask),
        offer: offered(&[("photos.zip", 84_000_000)]),
        since: now(),
        until: now() + Duration::from_secs(180),
        is_guest: false,
        because: None,
        problem: None,
    }
}

/// A network with nobody on it.
pub fn alone() -> State {
    State {
        me: Me {
            name: "atelier".to_string(),
            fingerprint: Some(fingerprint(99)),
            addresses: vec!["192.168.1.12".to_string()],
        },
        reception: Reception::Open { port: 53317 },
        reached: true,
        ..State::default()
    }
}

/// The commands for a usual home.
pub fn firewall() -> FirewallHelp {
    help(&rules(&[home()], 53317, 53317), &[])
}

pub fn home() -> Opening {
    Opening {
        zone: "public".to_string(),
        network: "192.168.1.0/24".to_string(),
    }
}

/// The three devices of the design, at rest.
pub fn calm() -> State {
    State {
        devices: vec![device(PHONE), device(LAPTOP), device(TABLET)],
        ..alone()
    }
}

/// Everything the design shows.
pub fn busy() -> State {
    State {
        search: Search::Calling,
        parcel: parcel(),
        transfers: vec![sending()],
        request: Some(request()),
        ..calm()
    }
}
