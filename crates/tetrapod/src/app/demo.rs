//! An invented network for the tests: the one of the design, and what goes
//! wrong with it.

use super::{App, Message};
use crate::engine::address::Address;
use crate::engine::link::Link;
use crate::engine::state::{
    Count, Device, Direction, Item, Kind, Me, Offer, OfferedFile, Parcel, Peer, Phase, Reception,
    Request, Search, Standing, State, Transfer,
};
use crate::engine::{Accept, Fingerprint, Update};
use crate::i18n::{Locale, set_locale};
use crate::preferences::Prefs;
use crate::ui::look::DRAWN_FOR;
use iced::advanced::graphics::text::font_system;
use std::borrow::Cow;
use std::sync::{Mutex, Once, PoisonError};
use std::time::{Duration, SystemTime};

/// Runs `test` alone: the theme, the sizes and the language belong to the whole
/// process. It starts and ends as the design is: Kaya, in French.
pub fn with_globals<T>(test: impl FnOnce() -> T) -> T {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    static FONTS: Once = Once::new();
    let _lock = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    FONTS.call_once(|| {
        let mut fonts = font_system().write().unwrap();
        for font in colony_ui::fonts::BYTES {
            fonts.load_font(Cow::Borrowed(font));
        }
    });
    let reset = || {
        Prefs::default().standard.apply();
        set_locale(Locale::Fr);
    };
    reset();
    let result = test();
    super::driver::let_go();
    reset();
    result
}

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
            ..Link::to(Address {
                host: format!("192.168.1.{}", 20 + number),
                port: 53317,
            })
        }],
        kept,
        seat: kept.then(|| number - 1),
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
        sent: false,
    }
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
        folder: None,
        received: Vec::new(),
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
        })
        .collect();
    Offer::Files {
        bytes: files.iter().map(|file| file.bytes).sum(),
        files: files.into(),
        folder: "/home/ada/Téléchargements".into(),
        free: Some(212_000_000_000),
    }
}

pub fn request() -> Request {
    Request {
        id: 20,
        from: peer(LAPTOP),
        standing: Standing::Known(Accept::Ask),
        offer: offered(&[("photos.zip", 84_000_000)]),
        since: now(),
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

/// A window with this state, whose request can be answered.
pub fn app(state: State) -> App {
    let mut app = App {
        size: DRAWN_FOR,
        focused: true,
        has_icon: true,
        now: Some(now()),
        ..App::default()
    };
    show(&mut app, state);
    app
}

/// Gives another state to the window, as the engine does.
pub fn show(app: &mut App, state: State) {
    let request = state.request.as_ref().map(|request| request.id);
    let _ = app.update(Message::Engine(Update::State(Box::new(state))));
    if let Some(id) = request {
        let _ = app.update(Message::Ready(id));
    }
}
