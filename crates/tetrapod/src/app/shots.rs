//! Draws the window in all of its states, without a display. Every run checks
//! that each one can be drawn. To look at them, name a folder that exists:
//!
//! `TETRAPOD_SHOTS=/some/folder cargo test shots`

use super::demo::{self, LAPTOP, PHONE, TABLET, app, show, with_globals};
use super::driver::Driver;
use super::{App, Dragged, Edit, Knock, Message, Panel};
use crate::desktop::clipboard::Copied;
use crate::desktop::given::{Given, Why};
use crate::engine::address::Address;
use crate::engine::bulk::{Bulk, Weight};
use crate::engine::link::Link;
use crate::engine::state::{
    Because, Count, Direction, Fate, Here, Item, Kind, LeftOut, Odd, Offer, OfferedFile, Peer,
    Phase, Reception, Request, Search, Standing, State, Transfer, Tunnel, Unencrypted, Wait,
    WhyLeftOut,
};
use crate::engine::{Accept, Door, Event, Failure, Rule, Update, firewall};
use crate::i18n::{Locale, set_locale};
use colony_ui::preferences::Change;
use colony_ui::{FontSize, TextSize, set_reduced_motion};
use iced::widget::text_editor;
use iced::{Point, Size};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// The middles of the plates and of the ring in a window of the design.
const PHONE_AT: Point = Point::new(200.0, 572.0);
const LAPTOP_AT: Point = Point::new(504.0, 572.0);
const TABLET_AT: Point = Point::new(760.0, 572.0);
const RING_AT: Point = Point::new(874.0, 465.0);

/// Draws a window and saves it when the pictures were asked for, at the
/// pixels of the design's pictures.
fn save(driver: &mut Driver, name: &str) -> Vec<u8> {
    driver.app.scale = Some(1.5);
    driver.wait(0.4);
    if on_the_card() {
        // iced sends a picture larger than 2 MB to the card on another thread:
        // it is there for the next frame.
        let _ = driver.picture(1.5);
        std::thread::sleep(Duration::from_millis(300));
    }
    let (size, pixels) = driver.picture(1.5);
    if let Some(folder) = std::env::var_os("TETRAPOD_SHOTS") {
        let file = File::create(PathBuf::from(folder).join(format!("{name}.png"))).unwrap();
        let mut picture = png::Encoder::new(file, size.width, size.height);
        picture.set_color(png::ColorType::Rgba);
        let mut picture = picture.write_header().unwrap();
        picture.write_image_data(&pixels).unwrap();
    }
    pixels
}

fn shot(app: App, name: &str) -> Vec<u8> {
    save(&mut Driver::new(app), name)
}

fn sized(mut app: App, width: f32, height: f32) -> App {
    app.size = Size::new(width, height);
    app
}

/// Lets `app` do something, without the tasks that would touch the computer.
fn with(mut app: App, messages: impl IntoIterator<Item = Message>) -> App {
    for message in messages {
        let _ = app.update(message);
    }
    app
}

fn theme(family: &'static str, variant: &'static str) {
    colony_ui::set_active_theme(family, variant);
}

fn main_screen() -> App {
    app(demo::busy())
}

#[test]
fn shots_of_the_design() {
    with_globals(|| {
        // The sweep and the documents stand where the design has them.
        set_reduced_motion(true);
        shot(main_screen(), "main");
        shot(sized(main_screen(), 1920.0, 1080.0), "main-1920x1080");
        shot(sized(main_screen(), 3440.0, 1440.0), "main-3440x1440");
        for (family, variant, name) in [
            ("stellar_blade", "enya", "main-light-enya"),
            ("parchment", "light", "main-light-parchment"),
            ("catppuccin", "mocha", "main-dark-mocha"),
            ("gruvbox", "dark", "main-dark-gruvbox"),
        ] {
            theme(family, variant);
            shot(main_screen(), name);
        }
    });
}

/// Made-up photos for the ground of the ramp: a sea at sunset, a path, a
/// house front, a field. Nothing of the user's.
fn photo(kind: u8) -> iced::widget::image::Handle {
    let (width, height) = (96u32, 128u32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (u, v) = (x as f32 / width as f32, y as f32 / height as f32);
            let [r, g, b] = match kind {
                0 if v < 0.55 => {
                    let sun = ((u - 0.6).powi(2) + (v - 0.38).powi(2)).sqrt() < 0.07;
                    if sun {
                        [1.0, 0.93, 0.78]
                    } else {
                        [0.98, 0.62 + 0.2 * v, 0.42 + 0.3 * v]
                    }
                }
                0 => [0.25 + 0.3 * (1.0 - v), 0.3 + 0.2 * (1.0 - v), 0.45],
                1 if v < 0.4 => [0.55, 0.72, 0.9],
                1 => {
                    let path = (u - 0.5).abs() < 0.08 + 0.3 * (v - 0.4);
                    if path {
                        [0.78, 0.66, 0.5]
                    } else {
                        [0.35, 0.55, 0.25]
                    }
                }
                2 => {
                    let window = ((u * 4.0).fract() - 0.5).abs() < 0.2
                        && ((v * 5.0).fract() - 0.5).abs() < 0.25;
                    if window {
                        [0.2, 0.25, 0.35]
                    } else {
                        [0.86, 0.62, 0.46]
                    }
                }
                _ if v < 0.45 => [0.93, 0.78, 0.55],
                _ => [0.62 + 0.2 * u, 0.55, 0.2],
            };
            pixels.extend([r, g, b, 1.0].map(|c: f32| (c.clamp(0.0, 1.0) * 255.0) as u8));
        }
    }
    iced::widget::image::Handle::from_rgba(width, height, pixels)
}

/// Five files, 96 Mo, four of them photos, as in the approved picture.
fn five_files() -> crate::engine::state::Parcel {
    let mut parcel = demo::parcel();
    parcel.items = vec![
        demo::item(1, "Mer.jpg", 1, 4_200_000),
        demo::item(2, "Rapport.pdf", 1, 2_400_000),
        demo::item(3, "Facade.jpg", 1, 3_600_000),
        demo::item(4, "Chemin.jpg", 1, 3_800_000),
        demo::item(5, "Vacances.mp4", 1, 82_000_000),
    ];
    parcel
}

fn with_photos(mut app: App) -> App {
    for (index, item) in app.state.parcel.items.iter().enumerate() {
        if super::thumbs::is_photo(item) {
            let kind = [0, 0, 2, 1, 3][index.min(4)];
            app.thumbs.put(item, photo(kind));
        }
    }
    app
}

/// The window of the approved pictures, one for each of their states.
fn accueil() -> App {
    app(demo::calm())
}

fn glisse() -> Driver {
    let mut state = demo::calm();
    state.parcel = five_files();
    let files = Given::Files {
        paths: vec!["/home/ada/IMG_2044.jpg".into()],
        left: 0,
    };
    holding(with_photos(app(state)), files, PHONE_AT)
}

fn wayland() -> App {
    let mut state = waiting(Wait::Cut, 5, false);
    state.parcel = Default::default();
    state.transfers[0].bytes.done = 39_700_000;
    state.devices[1].standing = Standing::Impostor { known_as: None };
    state.devices.extend([4, 5, 6].map(demo::device));
    let second = Transfer {
        id: 12,
        peer: demo::peer(4),
        phase: Phase::Waiting(Wait::Away),
        bytes: Count {
            done: 0,
            total: 12_000_000,
        },
        ..state.transfers[0].clone()
    };
    state.transfers.push(second);
    let mut app = app(state);
    app.drops_on = super::DropsOn::Nothing;
    app
}

fn petite() -> App {
    sized(app(demo::calm()), 480.0, 640.0)
}

fn personne() -> App {
    sized(app(behind_a_firewall(demo::alone())), 480.0, 640.0)
}

/// "Demande": the laptop offers 18 files, of which one is not ticked.
fn demande() -> App {
    let mut names: Vec<(String, u64)> = [
        ("Vacances.zip", 412_000_000),
        ("Marché de Noël.mp4", 171_000_000),
        ("Rapport.pdf", 2_400_000),
        ("IMG_2041.jpg", 3_400_000),
        ("IMG_2042.jpg", 3_100_000),
        ("Essai.mov", 42_000_000),
        ("IMG_2043.jpg", 3_600_000),
    ]
    .map(|(name, bytes)| (name.to_string(), bytes))
    .to_vec();
    names.extend((2044..2055).map(|number| (format!("IMG_{number}.jpg"), 3_300_000)));
    let names: Vec<(&str, u64)> = names
        .iter()
        .map(|(name, bytes)| (name.as_str(), *bytes))
        .collect();
    let mut offer = demo::offered(&names);
    if let Offer::Files { folder, free, .. } = &mut offer {
        *folder = "/home/ada/Téléchargements/Tetrapod".into();
        *free = Some(212_000_000_000 + 631_000_000);
    }
    let request = Request {
        offer,
        until: demo::now() + Duration::from_secs(160),
        ..demo::request()
    };
    let state = asked(request);
    with(app(state), [Message::Tick(5)])
}

/// The transfers of "En route": 62 % to the phone, 24 % to the laptop, one
/// file for the tablet after them.
fn en_route(two: bool) -> App {
    let phone = Transfer {
        id: 30,
        title: "Plage".into(),
        files: Count {
            done: 15,
            total: 25,
        },
        bytes: Count {
            done: 59_520_000,
            total: 96_000_000,
        },
        speed: Some(12_000_000),
        ..demo::sending()
    };
    let laptop = Transfer {
        id: 31,
        peer: demo::peer(LAPTOP),
        title: "Vacances".into(),
        files: Count {
            done: 82,
            total: 340,
        },
        bytes: Count {
            done: 288_000_000,
            total: 1_200_000_000,
        },
        speed: Some(9_000_000),
        ..demo::sending()
    };
    let tablet = Transfer {
        id: 32,
        peer: demo::peer(TABLET),
        title: "Rapport.pdf".into(),
        phase: Phase::Waiting(Wait::Turn),
        files: Count { done: 0, total: 1 },
        bytes: Count {
            done: 0,
            total: 2_400_000,
        },
        speed: None,
        ..demo::sending()
    };
    // The engine lists them in the order they began.
    let transfers = if two {
        vec![laptop, phone, tablet]
    } else {
        vec![phone, tablet]
    };
    app(State {
        transfers,
        ..demo::calm()
    })
}

/// "C'est arrivé": 24 photos of 25, one changed on its way.
fn arrive() -> App {
    let done = Transfer {
        id: 30,
        title: "Plage".into(),
        phase: Phase::Done,
        files: Count {
            done: 24,
            total: 25,
        },
        bytes: Count {
            done: 96_000_000,
            total: 99_800_000,
        },
        failures: vec![crate::engine::state::FailedFile {
            name: "IMG_2044.jpg".into(),
            why: Failure::Changed,
        }],
        ..demo::sending()
    };
    app(State {
        transfers: vec![done],
        ..demo::calm()
    })
}

/// "Coupé": 143 files of 150 arrived before the phone stopped answering.
fn coupe() -> App {
    let cut = Transfer {
        id: 30,
        title: "Photos".into(),
        phase: Phase::Stopped(Failure::Cut),
        files: Count {
            done: 143,
            total: 150,
        },
        bytes: Count {
            done: 590_000_000,
            total: 620_000_000,
        },
        ..demo::sending()
    };
    app(State {
        transfers: vec![cut],
        ..demo::calm()
    })
}

/// "Ce qui attend": the phone cut at 62 %, the laptop away since yesterday.
fn attente() -> App {
    let mut state = waiting(Wait::Cut, 7, false);
    state.transfers[0].bytes.done = 39_680_000;
    state.devices[1].here = false;
    state.devices[1].last_seen = demo::now() - Duration::from_secs(20 * 3_600);
    state.transfers.push(Transfer {
        id: 12,
        peer: demo::peer(LAPTOP),
        title: "Vacances".into(),
        phase: Phase::Waiting(Wait::Away),
        files: Count {
            done: 0,
            total: 340,
        },
        bytes: Count {
            done: 0,
            total: 1_200_000_000,
        },
        speed: None,
        kept_until: Some(demo::now() + Duration::from_secs(7 * 86_400 - 60)),
        ..demo::sending()
    });
    opened(state, Panel::Waiting)
}

/// "Nom connu, autre certificat": a device named as the laptop, which is away.
fn imposteur() -> App {
    let mut state = demo::calm();
    state.devices[1].here = false;
    let mut other = demo::device(5);
    other.name = "PC portable".into();
    other.kind = crate::engine::state::Kind::Computer;
    other.standing = Standing::Impostor { known_as: None };
    let fingerprint = other.fingerprint.clone();
    state.devices.push(other);
    opened(state, Panel::Device(fingerprint))
}

/// "Code demandé": the phone asks for its PIN.
fn code() -> App {
    let asks = Transfer {
        phase: Phase::Pin {
            wrong: false,
            left: 3,
        },
        ..demo::sending()
    };
    app(State {
        transfers: vec![asks],
        ..demo::calm()
    })
}

/// "Carte d'un appareil": the laptop.
fn carte() -> App {
    opened(demo::calm(), Panel::Device(demo::fingerprint(LAPTOP)))
}

/// "Texte reçu": a short text with a link.
fn texte() -> App {
    let mut app = app(demo::calm());
    let text = "On se retrouve ici demain à 10 heures\nhttps://carte.example/lac";
    app.letters
        .push_back(super::Letter::new(demo::peer(LAPTOP), text.into()));
    app
}

fn pare_feu() -> App {
    opened(behind_a_firewall(demo::calm()), Panel::Firewall)
}

fn design(name: &str) -> Driver {
    match name {
        "glisse" => glisse(),
        "wayland" => Driver::new(wayland()),
        "petite" => Driver::new(petite()),
        "personne" => Driver::new(personne()),
        "demande" => Driver::new(demande()),
        "route-1" => Driver::new(en_route(false)),
        "route-2" => Driver::new(en_route(true)),
        "arrive" => Driver::new(arrive()),
        "coupe" => Driver::new(coupe()),
        "attente" => Driver::new(attente()),
        "imposteur" => Driver::new(imposteur()),
        "code" => Driver::new(code()),
        "carte" => Driver::new(carte()),
        "texte" => Driver::new(texte()),
        "pare-feu" => Driver::new(pare_feu()),
        "demande-petite" => Driver::new(sized(demande(), 480.0, 640.0)),
        "route-petite" => Driver::new(sized(en_route(true), 480.0, 640.0)),
        "petite-720" => Driver::new(sized(app(demo::calm()), 720.0, 960.0)),
        _ => Driver::new(accueil()),
    }
}

const DESIGN: [&str; 19] = [
    "accueil",
    "glisse",
    "wayland",
    "petite",
    "personne",
    "demande",
    "route-1",
    "route-2",
    "arrive",
    "coupe",
    "attente",
    "imposteur",
    "code",
    "carte",
    "texte",
    "pare-feu",
    "demande-petite",
    "route-petite",
    "petite-720",
];
const LARGER: [Change; 2] = [
    Change::FontSize(FontSize::Large),
    Change::TextSize(TextSize::Large),
];

/// Each state of pc.png, with the light theme, high contrast, larger texts and
/// in English, to set beside the approved pictures.
#[test]
fn shots_of_the_approved_pictures() {
    with_globals(|| {
        set_reduced_motion(true);
        for name in DESIGN {
            save(&mut design(name), name);
        }
        theme("stellar_blade", "enya");
        for name in DESIGN {
            save(&mut design(name), &format!("{name}-light"));
        }
        theme("stellar_blade", "kaya");
        for (changes, tag) in [
            (&[Change::HighContrast(true)][..], "contrast"),
            (&LARGER[..], "text-144"),
            (&LARGE[..], "text-168"),
        ] {
            for name in DESIGN {
                let mut driver = design(name);
                for change in changes {
                    let _ = driver.app.update(Message::Edit(Edit::Standard(*change)));
                }
                driver.app.notice = None;
                save(&mut driver, &format!("{name}-{tag}"));
            }
            crate::preferences::Prefs::default().standard.apply();
            set_reduced_motion(true);
        }
        set_locale(Locale::En);
        for name in DESIGN {
            let mut driver = design(name);
            let state = english(driver.app.state.clone());
            show(&mut driver.app, state);
            save(&mut driver, &format!("{name}-english"));
        }
    });
}

/// What a redraw of the whole window costs the processor with the still under
/// it, once the still is painted for the size of the window. Prints the times:
/// `cargo test cpu_cost -- --ignored --nocapture`.
#[test]
#[ignore = "a measure to read, not a check"]
fn cpu_cost_of_a_redraw_over_the_still() {
    with_globals(|| {
        set_reduced_motion(true);
        for (width, height, scale) in [
            (1100.0, 720.0, 1.0),
            (1100.0, 720.0, 1.5),
            (1920.0, 1080.0, 1.0),
            (2560.0, 1440.0, 1.0),
        ] {
            let median = |mut each: Vec<f64>| {
                each.sort_by(f64::total_cmp);
                each[each.len() / 2]
            };
            let time = |work: &mut dyn FnMut()| {
                work();
                median(
                    (0..7)
                        .map(|_| {
                            let start = std::time::Instant::now();
                            work();
                            start.elapsed().as_secs_f64() * 1000.0
                        })
                        .collect(),
                )
            };
            let mut app = sized(accueil(), width, height);
            app.scale = Some(scale);
            let mut driver = Driver::new(app);
            let redraw = time(&mut || {
                let _ = driver.picture(scale);
            });
            // The still alone, as tiny-skia copies it at the size of the window.
            let look = crate::ui::Look::current(Size::new(width, height));
            let deck = crate::ui::deck::Deck::new(Size::new(width, height), &look);
            let start = std::time::Instant::now();
            let still = crate::ui::scene::painted(
                &look,
                &deck,
                tetrapod_scene::Scene::Ramp,
                scale,
                crate::ui::scene::Shade::Plain,
            );
            let paint = start.elapsed().as_secs_f64() * 1000.0;
            let Some(iced::widget::image::Handle::Rgba {
                width: w,
                height: h,
                pixels,
                ..
            }) = still
            else {
                panic!("a still at this size");
            };
            let source = tiny_skia::Pixmap::from_vec(
                pixels.to_vec(),
                tiny_skia::IntSize::from_wh(w, h).unwrap(),
            )
            .unwrap();
            let mut target = tiny_skia::Pixmap::new(w, h).unwrap();
            let copy = time(&mut || {
                target.draw_pixmap(
                    0,
                    0,
                    source.as_ref(),
                    &tiny_skia::PixmapPaint::default(),
                    tiny_skia::Transform::identity(),
                    None,
                );
            });
            println!(
                "{width} x {height} at {scale} ({w} x {h} pixels): whole redraw {redraw:.1} ms, \
                 of which the still {copy:.1} ms; painting the still once {paint:.0} ms"
            );
        }
    });
}

/// Opens Preferences on a category, with some of its sections.
fn preferences(app: App, category: usize, sections: &[&'static str]) -> App {
    let sections = sections.iter().map(|key| Message::Edit(Edit::Section(key)));
    let open = Message::Edit(Edit::Category(category));
    with(app, [open].into_iter().chain(sections))
}

fn opened(state: State, panel: Panel) -> App {
    with(app(state), [Message::Open(panel)])
}

fn told(state: State, event: Event) -> App {
    with(
        app(state),
        [Message::Engine(Update::Event(Box::new(event)))],
    )
}

fn loaded() -> State {
    State {
        parcel: demo::parcel(),
        ..demo::calm()
    }
}

fn during(transfer: Transfer) -> State {
    State {
        transfers: vec![transfer],
        ..loaded()
    }
}

fn asked(request: Request) -> State {
    State {
        request: Some(request),
        ..demo::calm()
    }
}

fn everyone_away() -> State {
    let mut away = demo::calm();
    for device in &mut away.devices {
        device.here = false;
        device.last_seen = demo::now() - Duration::from_secs(7_300);
    }
    away
}

fn behind_a_firewall(state: State) -> State {
    State {
        firewall: Some(demo::firewall()),
        reached: false,
        ..state
    }
}

/// A phone at home, somewhere else, and through a tunnel.
fn links() -> Vec<Link> {
    let ago = |seconds| Some(demo::now() - Duration::from_secs(seconds));
    let to = |host: &str| {
        Link::to(Address {
            host: host.to_string(),
            port: 53317,
        })
    };
    vec![
        Link {
            answered: ago(20),
            ..to("192.168.1.21")
        },
        Link {
            answered: ago(260_000),
            called: ago(250_000),
            failed: ago(10),
            ..to("telephone.example.ts.net")
        },
        Link {
            answered: ago(900_000),
            ..to("2001:db8:85a3:8d3:1319:8a2e:370:7348")
        },
    ]
}

/// The card of a report, with one that looks like the real ones.
fn reported(state: State) -> App {
    let text = "Tetrapod 0.1.0, LocalSend core 1.19.1\n\
        linux x86_64, Hyprland, wayland\n\
        Receiving: open on the usual port\n\
        Who can send: everyone, with an agreement\n\
        Multicast: yes\n\
        firewalld: running, zone public\n\
        Reached by a device: no, before on this network: never\n\
        Shown to the user: nobody\n\
        Network cards: 1\n  cable or other, private IPv4 /24, used\n\
        Devices: 1\n  phone, known, away\n    \
        IPv4, this network, usual port: it answered 2 days ago, silent now, it called never\n\
        Without encryption: 0\n\
        Last events:\n  12 s ago: the usual port is open\n  \
        12 s ago: search started by itself, 1 known addresses\n  \
        7 s ago: search over: 0 here, 0 without encryption";
    let report = Event::Report(text.into());
    with(
        opened(state, Panel::Report),
        [Message::Engine(Update::Event(Box::new(report)))],
    )
}

const LONG: &str = "Le très vieux téléphone de la cuisine, celui avec l'écran fendu";

#[test]
fn shots_of_the_controls() {
    with_globals(|| {
        set_reduced_motion(true);
        let plain = shot(app(loaded()), "calm-with-files");
        let mut seen = vec![plain];
        for (name, x, y) in [
            ("hover-device", LAPTOP_AT.x, LAPTOP_AT.y),
            ("hover-unknown", TABLET_AT.x, TABLET_AT.y),
            ("hover-ring", RING_AT.x, RING_AT.y),
            ("hover-footer", 70.0, 672.0),
            ("hover-drawing", 598.0, 548.0),
            ("hover-title", 80.0, 52.0),
        ] {
            let mut driver = Driver::new(app(loaded()));
            driver.point_at(x, y);
            seen.push(save(&mut driver, name));
        }
        let mut driver = Driver::new(app(loaded()));
        driver.point_at(LAPTOP_AT.x, LAPTOP_AT.y);
        driver.hold();
        seen.push(save(&mut driver, "pressed-device"));
        for stops in 1..=8 {
            let mut driver = Driver::new(app(loaded()));
            (0..stops).for_each(|_| driver.tab());
            seen.push(save(&mut driver, &format!("focus-{stops}")));
        }
        let mut driver = Driver::new(main_screen());
        driver.click_on(super::CARD);
        let mut driver = Driver::new(main_screen());
        driver.focus(super::CARD);
        save(&mut driver, "focus-accept");
        for (index, picture) in seen.iter().enumerate() {
            assert!(!seen[..index].contains(picture), "picture {index} is new");
        }
    });
}

#[test]
fn shots_of_finding() {
    with_globals(|| {
        shot(app(State::default()), "starting");
        let calling = State {
            search: Search::Calling,
            ..demo::alone()
        };
        let mut driver = Driver::new(app(calling));
        driver.wait(1.5);
        save(&mut driver, "first-search");
        shot(app(demo::alone()), "nobody");
        shot(app(behind_a_firewall(demo::alone())), "nobody-firewall");
        shot(app(everyone_away()), "everyone-away");
        shot(app(behind_a_firewall(demo::calm())), "firewall-probably");
        shot(app(demo::calm()), "calm");
        let neighbours = State {
            search: Search::Neighbours(253),
            ..demo::alone()
        };
        shot(app(neighbours), "neighbours");

        let mut no_network = demo::alone();
        no_network.me.addresses.clear();
        shot(app(no_network), "no-network");
        let mut through_vpn = demo::calm();
        through_vpn.me.addresses.clear();
        through_vpn.tunnel = Some(Tunnel::Tailscale);
        shot(app(through_vpn), "only-through-tailscale");
        let taken = State {
            reception: Reception::PortTaken {
                port: 53317,
                free: Some(53318),
            },
            ..demo::calm()
        };
        shot(app(taken), "port-taken");
        let anywhere = State {
            knocked: 253,
            ..demo::alone()
        };
        shot(app(anywhere.clone()), "nobody-anywhere");
        let mut driver = Driver::new(app(anywhere.clone()));
        driver.focus(crate::screens::plates::ADD);
        save(&mut driver, "nobody-focus-add");
        let tunnel = State {
            tunnel: Some(Tunnel::Other),
            ..anywhere.clone()
        };
        shot(app(tunnel), "nobody-tunnel");
        let mut tailscale = everyone_away();
        tailscale.tunnel = Some(Tunnel::Tailscale);
        shot(app(behind_a_firewall(tailscale)), "nobody-tailscale");
        let plain = Unencrypted {
            name: "Vieux téléphone".to_string(),
            kind: Kind::Phone,
            address: "192.168.1.77".to_string(),
            port: 53317,
        };
        let mut only_plain = anywhere;
        only_plain.unencrypted.push(plain.clone());
        shot(app(only_plain), "only-unencrypted");
        let mut one_plain = demo::calm();
        one_plain.unencrypted.push(plain.clone());
        shot(app(one_plain), "one-unencrypted");
        let mut far = demo::calm();
        far.devices.extend([4, 5, 6, 7].map(demo::device));
        for device in &mut far.devices {
            device.here = false;
            device.standing = Standing::Known(crate::engine::Accept::Ask);
            device.last_seen = demo::now() - Duration::from_secs(200_000);
        }
        shot(app(far), "seven-away");
        let damaged = State {
            reception: Reception::NoIdentity(Failure::IdentityDamaged {
                path: "/home/ada/.local/share/Colony/Tetrapod/identity.json".into(),
            }),
            ..State::default()
        };
        shot(app(damaged.clone()), "no-identity");
        shot(opened(damaged, Panel::Identity), "no-identity-card");

        let mut crowd = demo::calm();
        crowd.devices.extend((4..=14).map(demo::device));
        shot(app(crowd.clone()), "fourteen-devices");
        shot(opened(crowd, Panel::Others), "device-list");
        let mut strange = demo::calm();
        strange.devices[1].name = LONG.to_string();
        strange.devices[2].name = "Téléphone".to_string();
        strange.devices[2].standing = Standing::Impostor { known_as: None };
        strange.devices.push(demo::device(4));
        strange.unencrypted.push(plain);
        shot(app(strange.clone()), "strange-devices");
        shot(
            opened(strange, Panel::Unencrypted("192.168.1.77".to_string())),
            "card-unencrypted",
        );
    });
}

#[test]
fn shots_of_the_cards() {
    with_globals(|| {
        shot(opened(loaded(), Panel::Parcel), "card-parcel");
        shot(opened(demo::calm(), Panel::Parcel), "card-parcel-empty");
        let mut counting = loaded();
        let folder = &mut counting.parcel.items[0];
        folder.name = "Un dossier dont le nom est vraiment très long, presque une phrase".into();
        folder.counting = true;
        counting.parcel.items[1].left_out = [LeftOut {
            path: "/home/ada/lien".into(),
            why: WhyLeftOut::Link,
        }]
        .into();
        shot(opened(counting, Panel::Parcel), "card-parcel-counting");

        let phone = demo::fingerprint(PHONE);
        let tablet = demo::fingerprint(TABLET);
        shot(opened(loaded(), Panel::Device(phone.clone())), "card-known");
        shot(
            opened(loaded(), Panel::Device(tablet.clone())),
            "card-unknown",
        );
        let forget = [
            Message::Open(Panel::Device(phone.clone())),
            Message::Forget(phone.clone()),
        ];
        shot(with(app(demo::calm()), forget), "card-forget");
        let mut one_way = demo::calm();
        one_way.devices[0].links = links();
        let one_way = opened(one_way, Panel::Device(phone.clone()));
        shot(with(one_way, []), "card-ways");
        let mut one_way = demo::calm();
        one_way.devices[0].links = links();
        let one_way = opened(one_way, Panel::Device(phone.clone()));
        shot(with(one_way, [Message::AllLinks]), "card-ways-all");
        let mut typed = demo::calm();
        typed.devices[2].kept = true;
        shot(opened(typed, Panel::Device(tablet.clone())), "card-typed");
        let mut impostor = demo::calm();
        impostor.devices[2].standing = Standing::Impostor { known_as: None };
        shot(
            opened(impostor.clone(), Panel::Device(tablet.clone())),
            "card-impostor",
        );
        impostor.devices[2].standing = Standing::Impostor {
            known_as: Some("Tablette de Tom".to_string()),
        };
        shot(
            opened(impostor, Panel::Device(tablet.clone())),
            "card-renamed",
        );
        // A text is being written when an unknown device is pressed.
        let mut write = opened(loaded(), Panel::Write(None));
        write.draft = text_editor::Content::with_text("https://example.org/une-page");
        let write = with(write, [Message::Press(super::Spot::Device(tablet))]);
        assert!(matches!(write.panel, Some(Panel::Write(Some(_)))));
        shot(write, "card-write-unknown");
        let mut away = loaded();
        away.devices[0].here = false;
        away.devices[0].last_seen = demo::now() - Duration::from_secs(4_000);
        away.devices[0].links[0].answered = Some(demo::now() - Duration::from_secs(4_000));
        away.devices[0].links[0].failed = Some(demo::now());
        shot(opened(away, Panel::Device(phone.clone())), "card-away");
        let running = opened(during(demo::sending()), Panel::Device(phone.clone()));
        shot(running, "card-running");
        shot(opened(during(demo::sending()), Panel::Quit), "card-quit");

        let firewall = behind_a_firewall(demo::calm());
        shot(opened(firewall.clone(), Panel::Firewall), "card-firewall");
        let undo = with(opened(firewall.clone(), Panel::Firewall), [Message::Undo]);
        shot(undo, "card-firewall-undo");
        let another_port = State {
            firewall: Some(firewall::help(
                &firewall::rules(&[demo::home()], 53318, 53317),
                &firewall::rules(&[demo::home()], 53317, 53317),
            )),
            ..firewall.clone()
        };
        let undo = with(opened(another_port, Panel::Firewall), [Message::Undo]);
        shot(undo, "card-firewall-undo-older");
        let added = Event::Added {
            peer: demo::peer(LAPTOP),
            standing: Standing::Impostor { known_as: None },
        };
        shot(told(demo::calm(), added), "message-impostor");
        let before = State {
            reached_before: Some(demo::now() - Duration::from_secs(300_000)),
            ..firewall.clone()
        };
        shot(opened(before, Panel::Firewall), "card-firewall-before");
        let works = State {
            reached: true,
            ..firewall
        };
        shot(opened(works, Panel::Firewall), "card-firewall-reached");
        shot(reported(demo::calm()), "card-report");
        shot(opened(demo::calm(), Panel::Firewall), "card-firewall-works");
        shot(opened(demo::calm(), Panel::Address), "card-address");
        let mut wrong = opened(demo::calm(), Panel::Address);
        wrong.address = "192.168.1.300".to_string();
        wrong.address_state = Knock::Failed(Failure::NotAnAddress);
        shot(wrong, "card-address-wrong");

        shot(opened(demo::calm(), Panel::Write(None)), "card-write-empty");
        let mut write = opened(demo::calm(), Panel::Write(Some(phone)));
        write.draft =
            text_editor::Content::with_text("https://example.org/une-page\nÀ lire ce soir.");
        let mut driver = Driver::new(write);
        driver.focus(super::DRAFT);
        save(&mut driver, "card-write");
    });
}

#[test]
fn shots_of_the_transfers() {
    with_globals(|| {
        set_reduced_motion(true);
        let of = |phase: Phase| Transfer {
            phase,
            ..demo::sending()
        };
        let asking = Transfer {
            bytes: Count {
                done: 0,
                total: 64_000_000,
            },
            ..of(Phase::Asking)
        };
        shot(app(during(asking)), "waiting-for-an-answer");
        shot(
            app(during(of(Phase::Pin {
                wrong: false,
                left: 3,
            }))),
            "card-pin",
        );
        let mut wrong = app(during(of(Phase::Pin {
            wrong: true,
            left: 2,
        })));
        wrong.pin = "1234".to_string();
        shot(wrong, "card-pin-wrong");
        let silent = Transfer {
            silent: Some(Duration::from_secs(8)),
            ..demo::sending()
        };
        shot(app(during(silent)), "silent");
        shot(app(during(of(Phase::Stopped(Failure::Cut)))), "cut");
        shot(app(during(of(Phase::Stopped(Failure::Refused)))), "refused");
        let done = Transfer {
            files: Count {
                done: 12,
                total: 12,
            },
            ..of(Phase::Done)
        };
        let mut sent = during(done);
        sent.parcel.fate = Fate::Sent;
        shot(app(sent.clone()), "sent");
        let laptop = Panel::Device(demo::fingerprint(LAPTOP));
        shot(opened(sent, laptop), "card-send-again");
        let chosen = Transfer {
            files: Count { done: 1, total: 3 },
            ..of(Phase::Done)
        };
        shot(app(during(chosen)), "sent-partly");
        let nothing = Transfer {
            files: Count { done: 0, total: 12 },
            bytes: Count::default(),
            ..of(Phase::Done)
        };
        shot(app(during(nothing)), "nothing-taken");
        let failures = |count: usize| -> Vec<_> {
            let whys = [Failure::Changed, Failure::Vanished, Failure::NotSaved];
            let failures = (0..count).map(|number| crate::engine::state::FailedFile {
                name: format!("Vacances/IMG_{:04}.jpg", 400 + number),
                why: whys[number % 3].clone(),
            });
            failures.collect()
        };
        let failed = Transfer {
            files: Count {
                done: 305,
                total: 312,
            },
            failures: failures(7),
            renewed: vec!["Vacances/plan.pdf".to_string()],
            ..of(Phase::Done)
        };
        shot(app(during(failed)), "sent-failures");
        let renewed = Transfer {
            files: Count {
                done: 12,
                total: 12,
            },
            renewed: ["plan.pdf", "liste.txt", "notes.odt", "carte.png"]
                .map(String::from)
                .into(),
            ..of(Phase::Done)
        };
        shot(app(during(renewed)), "sent-renewed");
        let gone = Transfer {
            files: Count { done: 0, total: 7 },
            failures: failures(7),
            ..of(Phase::Stopped(Failure::Vanished))
        };
        shot(app(during(gone)), "not-sent-failures");
        let busy = Transfer {
            files: Count { done: 5, total: 12 },
            ..of(Phase::Stopped(Failure::Busy))
        };
        shot(app(during(busy)), "given-up");
        let nobody = Transfer {
            bytes: Count { done: 0, total: 9 },
            ..of(Phase::Stopped(Failure::NoAnswer))
        };
        shot(app(during(nobody.clone())), "no-answer");
        theme("parchment", "light");
        shot(app(during(nobody)), "no-answer-parchment");
        theme("stellar_blade", "kaya");
        let coming = Transfer {
            id: 12,
            direction: Direction::Receiving,
            peer: demo::peer(LAPTOP),
            title: "photos.zip".to_string(),
            files: Count { done: 0, total: 1 },
            speed: Some(41_000_000),
            ..demo::sending()
        };
        let mut both = during(demo::sending());
        both.transfers.push(coming);
        shot(app(both), "both-ways");
        shot(app(during(demo::received())), "received");
        let failures = [
            ("IMG_0412.jpg", Failure::Damaged),
            ("IMG_0413.jpg", Failure::Vanished),
        ];
        let failures = failures.map(|(name, why)| crate::engine::state::FailedFile {
            name: name.to_string(),
            why,
        });
        let partly = Transfer {
            title: "Camera".to_string(),
            received: vec!["/home/ada/Téléchargements/Camera".into()],
            files: Count {
                done: 310,
                total: 312,
            },
            failures: failures.into(),
            ..demo::received()
        };
        let mut several = during(partly);
        several.transfers.push(demo::received());
        shot(app(several), "received-partly");
    });
}

/// Holds something over the window, at `at`.
fn holding(app: App, given: Given, at: Point) -> Driver {
    let dragged = [
        Dragged::Able(true),
        Dragged::Over(1),
        Dragged::Holds(1, given),
        Dragged::At(1, at),
    ];
    Driver::new(with(app, dragged.map(Message::Dragged)))
}

#[test]
fn shots_of_dropping() {
    with_globals(|| {
        let files = || Given::Files {
            paths: vec!["/home/ada/Vacances".into(), "/home/ada/a.pdf".into()],
            left: 0,
        };
        let (phone, laptop, tablet, centre) = (PHONE_AT, LAPTOP_AT, TABLET_AT, RING_AT);
        let mut away = demo::calm();
        away.devices[1].here = false;
        away.devices[1].last_seen = demo::now() - Duration::from_secs(7_300);
        let mut impostor = demo::calm();
        impostor.devices[2].standing = Standing::Impostor { known_as: None };
        for (state, at, name) in [
            (demo::calm(), phone, "drop-known"),
            (away, laptop, "drop-away"),
            (demo::calm(), tablet, "drop-unknown"),
            (impostor.clone(), tablet, "drop-impostor"),
            (demo::calm(), centre, "drop-centre"),
            (loaded(), Point::new(560.0, 240.0), "drop-elsewhere"),
            (during(demo::sending()), phone, "drop-busy"),
        ] {
            save(&mut holding(app(state), files(), at), name);
        }
        let text = Given::Text("https://example.org".to_string());
        save(&mut holding(app(demo::calm()), text, phone), "drop-text");
        let mut ready = Driver::new(with(
            app(demo::calm()),
            [Message::Dragged(Dragged::Able(true))],
        ));
        save(&mut ready, "drop-ready");
        let small = sized(app(demo::calm()), 640.0, 700.0);
        let spot = super::Spot::Device(demo::fingerprint(PHONE));
        let seat = Driver::new(sized(app(demo::calm()), 640.0, 700.0))
            .bounds(&super::control(&spot))
            .unwrap()
            .center();
        save(&mut holding(small, files(), seat), "drop-640x700");
        theme("parchment", "light");
        let light = app(demo::calm());
        save(&mut holding(light, files(), phone), "drop-parchment");
        theme("stellar_blade", "kaya");
        set_reduced_motion(true);
        let still = app(demo::calm());
        save(&mut holding(still, files(), phone), "drop-still");

        let dropped = |state: State| {
            let mut app = app(state);
            app.held = vec!["/home/ada/Vacances".into(), "/home/ada/a.pdf".into()];
            let tablet = demo::fingerprint(TABLET);
            with(app, [Message::Open(Panel::Confirm(tablet))])
        };
        shot(dropped(demo::calm()), "card-stranger");
        shot(dropped(impostor), "card-stranger-impostor");
        let refused = with(
            app(demo::calm()),
            [
                Message::Dragged(Dragged::Able(true)),
                Message::Dragged(Dragged::Over(1)),
            ],
        );
        let nothing = [
            Dragged::Holds(1, Given::Nothing(Why::Elsewhere)),
            Dragged::Dropped(1),
        ];
        shot(
            with(refused, nothing.map(Message::Dragged)),
            "message-elsewhere",
        );
    });
}

/// A parcel of `count` files and folders.
fn parcel_of(count: u64) -> State {
    let mut state = demo::calm();
    state.parcel.items = (1..=count)
        .map(|id| match id % 5 {
            1 => demo::item(id, &format!("Dossier {id}"), 12, 40_000_000),
            _ => demo::item(id, &format!("IMG_{:04}.jpg", 300 + id), 1, 3_100_000),
        })
        .collect();
    state
}

#[test]
fn shots_of_the_open_parcel() {
    with_globals(|| {
        let open = |state: State| opened(state, Panel::Parcel);
        let mut parcel = Driver::new(open(loaded()));
        parcel.wait(0.5);
        save(&mut parcel, "parcel-open");
        let mut parcel = Driver::new(open(loaded()));
        parcel.wait(0.5);
        parcel.focus(&crate::screens::cards::item_control(2));
        parcel.wait(0.1);
        save(&mut parcel, "parcel-open-focus");
        let taken_out = with(open(loaded()), [Message::RemoveItem(3)]);
        shot(taken_out, "parcel-taken-out");
        for count in [1, 2, 8, 9, 40, 200] {
            shot(open(parcel_of(count)), &format!("parcel-{count}"));
        }

        // A project with what it builds, and a key.
        let mut heavy = loaded();
        let item = &mut heavy.parcel.items[0];
        item.name = "tetrapod".to_string();
        item.files = 9_412;
        item.bytes = 12_400_000_000;
        item.bulk = [
            Weight {
                bulk: Bulk::Target,
                files: 9_000,
                bytes: 11_800_000_000,
            },
            Weight {
                bulk: Bulk::Git,
                files: 300,
                bytes: 210_000_000,
            },
        ]
        .into();
        item.secrets.add("tetrapod/.env");
        item.secrets.add("tetrapod/tests/id_ed25519");
        shot(open(heavy.clone()), "parcel-heavy");
        heavy.parcel.without = vec![Bulk::Target];
        heavy.parcel.items[0].bytes -= 11_800_000_000;
        heavy.parcel.items[0].files -= 9_000;
        shot(open(heavy), "parcel-heavy-left");
        let waiting = opened(waiting(Wait::Away, 0, true), Panel::Parcel);
        shot(waiting, "parcel-open-parked");
        shot(open(during(demo::sending())), "parcel-open-sending");
        for (width, height) in [
            (1920.0, 1080.0),
            (640.0, 700.0),
            (400.0, 700.0),
            (360.0, 320.0),
        ] {
            let app = sized(open(loaded()), width, height);
            shot(app, &format!("parcel-{width}x{height}"));
        }
        theme("parchment", "light");
        shot(open(parcel_of(9)), "parcel-parchment");
        theme("stellar_blade", "kaya");
        shot(
            with(
                open(loaded()),
                [Message::Edit(Edit::Standard(Change::HighContrast(true)))],
            ),
            "parcel-high-contrast",
        );
        let _ = with(
            app(demo::calm()),
            [Message::Edit(Edit::Standard(Change::HighContrast(false)))],
        );

        let mut secret = waiting_for_an_answer();
        secret.now = Some(demo::now());
        shot(secret, "card-secrets");
        let picture = Copied::Picture("/data/Image 2026-12-22 18.42.png".into());
        shot(
            with(app(loaded()), [Message::Pasted(picture)]),
            "message-picture",
        );
        let path = Given::Path {
            path: "/home/ada/Documents/plan.pdf".into(),
            text: "~/Documents/plan.pdf".to_string(),
        };
        let pasted = [Message::Pasted(Copied::Given(path))];
        shot(with(app(loaded()), pasted), "message-path");
    });
}

fn waiting_for_an_answer() -> App {
    let mut state = waiting(Wait::Secrets, 0, false);
    for name in ["site/.env", "site/deploy/id_ed25519", "coffre.kdbx"] {
        state.transfers[0].secrets.add(name);
    }
    app(state)
}

#[test]
fn shots_of_the_exchanges() {
    with_globals(|| {
        let phone = demo::fingerprint(PHONE);
        let mut state = demo::calm();
        state.devices[0].exchanges = demo::exchanges();
        shot(
            opened(state.clone(), Panel::Device(phone.clone())),
            "card-known-exchanges",
        );
        let list = with(app(state.clone()), [Message::OpenExchanges(phone.clone())]);
        shot(list, "exchanges");
        let chosen = |is_there| {
            [
                Message::OpenExchanges(phone.clone()),
                Message::ChooseExchange(phone.clone(), 6),
                Message::ExchangeSeen(6, is_there),
            ]
        };
        shot(with(app(state.clone()), chosen(true)), "exchanges-chosen");
        shot(with(app(state.clone()), chosen(false)), "exchanges-gone");
        let mut empty = with(app(demo::calm()), [Message::OpenExchanges(phone.clone())]);
        empty.prefs.transfers.remembers = false;
        shot(empty, "exchanges-off");
        let erased = [
            Message::OpenExchanges(phone.clone()),
            Message::ClearExchanges(phone.clone()),
        ];
        shot(with(app(state.clone()), erased), "exchanges-cleared");
        let compare = Panel::Compare(demo::fingerprint(TABLET));
        shot(opened(demo::calm(), compare.clone()), "card-compare");
        let answer = Message::Compared(demo::fingerprint(TABLET), false);
        shot(
            with(opened(demo::calm(), compare.clone()), [answer]),
            "card-compare-other",
        );
        shot(
            sized(opened(demo::calm(), compare), 400.0, 700.0),
            "card-compare-400x700",
        );
        shot(
            preferences(app(demo::calm()), 0, &["files"]),
            "preferences-files",
        );
        shot(
            preferences(app(state.clone()), 4, &[]),
            "preferences-memory",
        );
        set_locale(Locale::En);
        shot(
            with(app(state), [Message::OpenExchanges(phone)]),
            "exchanges-english",
        );
    });
}

/// What waits for the phone, `kept` for four more days. The tests of the engine
/// check that it shows the parcel in this way.
fn waiting(wait: Wait, done: u64, away: bool) -> State {
    let has_begun = done > 0;
    let mut state = loaded();
    state.parcel = demo::parked();
    state.devices[0].here = !away;
    state.devices[0].last_seen = demo::now() - Duration::from_secs(7_300);
    state.transfers = vec![Transfer {
        phase: Phase::Waiting(wait),
        files: Count { done, total: 12 },
        bytes: Count {
            done: if has_begun { 39_700_000 } else { 0 },
            total: 64_000_000,
        },
        speed: None,
        kept_until: Some(demo::now() + Duration::from_secs(4 * 86_400 - 60)),
        ..demo::sending()
    }];
    if wait == Wait::Turn {
        // Two others are on their way.
        state.parcel.fate = Fate::Ready;
        state.devices.push(demo::device(4));
        for (id, number) in [(8, LAPTOP), (9, 4)] {
            let before = Transfer {
                id,
                peer: demo::peer(number),
                ..demo::sending()
            };
            state.transfers.insert(0, before);
        }
    }
    state
}

#[test]
fn shots_of_what_waits() {
    with_globals(|| {
        set_reduced_motion(true);
        let phone = || Panel::Device(demo::fingerprint(PHONE));
        let full = Failure::Storage {
            path: "/home/ada/.local/share/Colony/Tetrapod/outbox/9.json".into(),
            detail: "No space left on device".to_string(),
        };
        let away = waiting(Wait::Away, 0, true);
        shot(app(away.clone()), "waiting-away");
        shot(opened(away.clone(), phone()), "waiting-away-card");
        let mut several = away.clone();
        several.transfers.push(Transfer {
            id: 11,
            title: "Lettre au syndic.pdf".to_string(),
            files: Count { done: 0, total: 1 },
            bytes: Count {
                done: 0,
                total: 210_000,
            },
            ..several.transfers[0].clone()
        });
        several.transfers.push(Transfer {
            id: 12,
            text: Some("https://example.org".into()),
            ..several.transfers[1].clone()
        });
        shot(app(several.clone()), "waiting-several");
        shot(opened(several, phone()), "waiting-several-card");
        let mut text = away.clone();
        text.transfers[0].text = Some("https://example.org".into());
        shot(opened(text.clone(), phone()), "waiting-text-card");
        shot(opened(text.clone(), Panel::Quit), "waiting-text-quit");
        text.transfers.push(Transfer {
            id: 13,
            peer: demo::peer(LAPTOP),
            ..text.transfers[0].clone()
        });
        text.transfers.push(Transfer {
            id: 14,
            text: None,
            unkept: Some(full.clone()),
            ..text.transfers[0].clone()
        });
        shot(opened(text, Panel::Quit), "waiting-several-quit");
        let mut unkept = away.clone();
        unkept.transfers[0].unkept = Some(full);
        shot(opened(unkept, phone()), "waiting-unkept-card");

        let cut = waiting(Wait::Cut, 5, true);
        shot(app(cut.clone()), "waiting-cut");
        shot(opened(cut, phone()), "waiting-cut-card");
        for (wait, name) in [
            (Wait::Busy, "waiting-busy"),
            (Wait::Turn, "waiting-turn"),
            (Wait::Blocked, "waiting-blocked"),
        ] {
            shot(opened(waiting(wait, 0, false), phone()), name);
        }
        shot(app(waiting(Wait::Busy, 0, false)), "waiting-busy-home");
        shot(app(waiting(Wait::Turn, 0, false)), "waiting-turn-home");
        for (wait, done, name) in [
            (Wait::Cut, 5, "waiting-cut-hover"),
            (Wait::Busy, 0, "waiting-busy-hover"),
        ] {
            let mut driver = Driver::new(app(waiting(wait, done, false)));
            driver.point_at(846.0, 154.0);
            save(&mut driver, name);
        }
        // Each device of the design, with what waits for it.
        let mut each = waiting(Wait::Cut, 5, true);
        each.devices.push(demo::device(4));
        each.transfers = [PHONE, LAPTOP, 4]
            .map(|number| Transfer {
                id: u64::from(number),
                peer: demo::peer(number),
                ..each.transfers[0].clone()
            })
            .into();
        shot(app(each), "waiting-each");
        let stuck = waiting(Wait::Stuck, 5, false);
        shot(app(stuck.clone()), "waiting-stuck");
        shot(opened(stuck, phone()), "waiting-stuck-card");
        shot(app(waiting(Wait::Outdated, 5, true)), "waiting-outdated");

        let mut driver = Driver::new(app(away.clone()));
        driver.focus(crate::screens::header::WAITING);
        save(&mut driver, "waiting-focus");
        let forget = [
            Message::Open(phone()),
            Message::AllLinks,
            Message::Forget(demo::fingerprint(PHONE)),
        ];
        shot(with(app(away.clone()), forget), "waiting-forget");
        for (width, height) in [(400.0, 700.0), (1920.0, 1080.0), (640.0, 700.0)] {
            let cut = sized(app(waiting(Wait::Cut, 5, true)), width, height);
            shot(cut, &format!("waiting-{width}x{height}"));
            let away = sized(app(waiting(Wait::Away, 0, true)), width, height);
            shot(away, &format!("waiting-away-{width}x{height}"));
        }
        theme("parchment", "light");
        shot(app(waiting(Wait::Cut, 5, true)), "waiting-parchment");
        theme("stellar_blade", "kaya");
        set_locale(Locale::En);
        shot(
            opened(waiting(Wait::Cut, 5, true), phone()),
            "waiting-english",
        );
    });
}

#[test]
fn shots_of_several_devices() {
    with_globals(|| {
        set_reduced_motion(true);
        let mut state = loaded();
        state.devices.push(demo::device(4));
        let picking = |state: State| {
            let mut app = app(state);
            app.picked = vec![demo::fingerprint(PHONE), demo::fingerprint(LAPTOP)];
            app
        };
        shot(picking(state.clone()), "picked");
        let mut driver = Driver::new(picking(state.clone()));
        driver.point_at(LAPTOP_AT.x, LAPTOP_AT.y);
        save(&mut driver, "picked-hover");
        let mut nothing = state.clone();
        nothing.parcel = Default::default();
        shot(picking(nothing), "picked-nothing");
        let mut away = state.clone();
        away.devices[1].here = false;
        let mut driver = Driver::new(app(away));
        driver.point_at(LAPTOP_AT.x, LAPTOP_AT.y);
        save(&mut driver, "hover-away");
        // Two leave, the third one waits for its turn.
        state.transfers = [(PHONE, Phase::Moving), (LAPTOP, Phase::Asking)]
            .into_iter()
            .chain([(4, Phase::Waiting(Wait::Turn))])
            .enumerate()
            .map(|(id, (number, phase))| {
                let done = if phase == Phase::Moving {
                    39_700_000
                } else {
                    0
                };
                Transfer {
                    id: id as u64,
                    peer: demo::peer(number),
                    phase,
                    bytes: Count {
                        done,
                        total: 64_000_000,
                    },
                    ..demo::sending()
                }
            })
            .collect();
        shot(app(state), "three-at-once");
    });
}

#[test]
fn shots_of_the_requests() {
    with_globals(|| {
        let many: Vec<(String, u64)> = (1..=312)
            .map(|number| (format!("Camera/IMG_{number:04}.jpg"), 3_100_000))
            .collect();
        let many: Vec<_> = many.iter().map(|(name, size)| (&**name, *size)).collect();
        let unknown = Request {
            from: demo::peer(TABLET),
            standing: Standing::Unknown,
            offer: demo::offered(&many),
            ..demo::request()
        };
        shot(app(asked(unknown.clone())), "request-unknown");
        let details = || with(app(asked(unknown.clone())), [Message::Details]);
        shot(details(), "request-details");
        // The first time, there is no folder to complete yet.
        let trusting = [Message::Options(true), Message::Trust(super::Trust::Month)];
        shot(with(details(), trusting), "request-trusting");
        let guest = Request {
            is_guest: true,
            offer: demo::offered(&[("photos.zip", 84_000_000)]),
            ..unknown.clone()
        };
        shot(app(asked(guest.clone())), "request-guest");
        shot(
            with(app(asked(guest)), [Message::Details]),
            "request-guest-details",
        );
        let last = Request {
            until: demo::now() + Duration::from_secs(38),
            ..demo::request()
        };
        shot(app(asked(last)), "request-last-minute");
        let impostor = Request {
            standing: Standing::Impostor { known_as: None },
            from: Peer {
                name: "PC portable".to_string(),
                ..demo::peer(TABLET)
            },
            ..demo::request()
        };
        shot(app(asked(impostor)), "request-impostor");
        let full = Request {
            problem: Some(Failure::NoRoom {
                needed: 84_000_000,
                free: 900_000_000,
            }),
            ..demo::request()
        };
        shot(app(asked(full)), "request-no-room");
        let long = Request {
            from: Peer {
                name: LONG.to_string(),
                ..demo::peer(LAPTOP)
            },
            offer: demo::offered(&[(
                "Compte rendu de la réunion de copropriété du 12 décembre 2026, version finale.pdf",
                2_400_000,
            )]),
            ..demo::request()
        };
        shot(app(asked(long)), "request-long-names");
        let text = Request {
            offer: Offer::Text("https://example.org".into()),
            ..demo::request()
        };
        shot(app(asked(text)), "request-text");
        let mut soon = app(asked(demo::request()));
        soon.answer.ready = None;
        shot(soon, "request-too-soon");

        let text = Event::Text {
            from: demo::peer(PHONE),
            text: "Le code de la porte est 4821.\n\nLe magasin ferme à 19 h, pensez au pain."
                .into(),
        };
        shot(told(demo::calm(), text), "text-arrived");
        let missed = Event::Missed(demo::request());
        shot(told(demo::calm(), missed), "request-missed");
        let mut behind = loaded();
        behind.request = Some(demo::request());
        let behind = with(app(behind), [Message::Open(Panel::Parcel)]);
        shot(behind, "request-behind");
        let gone = Event::Withdrawn(demo::peer(LAPTOP));
        shot(told(demo::calm(), gone), "message");
    });
}

/// The phone offers a folder that it has sent before.
fn from_phone(offer: Offer) -> Request {
    Request {
        from: demo::peer(PHONE),
        offer,
        ..demo::request()
    }
}

fn odd(name: &str, odd: Option<Odd>, here: Here) -> OfferedFile {
    OfferedFile {
        name: name.to_string(),
        bytes: 24_000,
        here,
        odd,
        elsewhere: None,
    }
}

#[test]
fn shots_of_what_comes_again() {
    with_globals(|| {
        set_reduced_motion(true);
        let camera = || app(asked(from_phone(demo::camera())));
        shot(camera(), "request-again");
        let into = Message::Completes(true);
        shot(with(camera(), [into.clone()]), "request-again-complete");
        let details = [into, Message::Details, Message::Tick(1)];
        shot(with(camera(), details.clone()), "request-again-details");
        let options = details.iter().cloned().chain([Message::Options(true)]);
        shot(with(camera(), options), "request-again-options");
        shot(with(camera(), [Message::TickAll(14)]), "request-again-all");
        let narrow = sized(with(camera(), details.clone()), 400.0, 700.0);
        shot(narrow, "narrow-request-details");
        shot(sized(camera(), 360.0, 320.0), "low-request");
        shot(
            changed(with(camera(), details.clone()), LARGE),
            "text-168-request",
        );
        crate::preferences::Prefs::default().standard.apply();
        set_reduced_motion(true);
        theme("parchment", "light");
        shot(with(camera(), details), "request-parchment");
        theme("stellar_blade", "kaya");

        let strange = Offer::Files {
            files: [
                odd("projet/.bashrc", Some(Odd::Hidden), Here::New),
                odd("projet/facture gpj.exe", Some(Odd::Renamed), Here::New),
                OfferedFile {
                    elsewhere: Some(Arc::from(Path::new("/mnt/livres/Bandes dessinées"))),
                    ..odd("tome 12.cbz", None, Here::New)
                },
                odd("projet/.git/config", Some(Odd::Hidden), Here::Refused),
                odd("projet/.git/hooks/post-checkout", None, Here::Refused),
            ]
            .into(),
            folder: "/home/ada/Téléchargements".into(),
            free: Some(212_000_000_000),
            old: [].into(),
        };
        let strange = app(asked(from_phone(strange)));
        shot(strange, "request-strange");
        let mut moved = app(asked(from_phone(demo::offered(&[("a.pdf", 4_000_000)]))));
        moved.answer.has_moved = true;
        shot(with(moved, [Message::Details]), "request-moved");
        for (because, name) in [
            (Because::Large, "request-large"),
            (Because::Day, "request-day"),
        ] {
            let request = Request {
                standing: Standing::Known(Accept::Always),
                because: Some(because),
                ..from_phone(demo::offered(&[("film.mkv", 7_400_000_000)]))
            };
            shot(app(asked(request)), name);
        }
        // The folder of this phone, on a disk that is not plugged in: nothing in
        // it can be completed, nor is anything there already.
        let photos: Vec<_> = (1..=14)
            .map(|number| (format!("Camera/IMG_{number:04}.jpg"), 3_200_000))
            .collect();
        let photos: Vec<_> = photos.iter().map(|(name, size)| (&**name, *size)).collect();
        let mut missing = Request {
            problem: Some(Failure::FolderMissing {
                path: "/mnt/disque/Photos".into(),
            }),
            ..from_phone(demo::offered(&photos))
        };
        if let Offer::Files { folder, free, .. } = &mut missing.offer {
            *folder = "/mnt/disque/Photos".into();
            *free = None;
        }
        shot(app(asked(missing)), "request-no-disk");

        let text = "La réservation : https://example.org/reservation/4821?jour=2026-12-24\n\
            et le plan https://bank.example@xn--pln-8ka.example/plan";
        let text = Event::Text {
            from: demo::peer(PHONE),
            text: text.into(),
        };
        shot(told(demo::calm(), text), "text-with-links");
        let nothing = Event::NothingNew {
            peer: demo::peer(PHONE),
            count: 312,
        };
        shot(told(demo::calm(), nothing), "nothing-new");
        let silenced = Event::Silenced(demo::peer(TABLET));
        shot(told(demo::calm(), silenced), "silenced");
        let folder = Transfer {
            title: "Camera/IMG_0313.jpg".to_string(),
            files: Count {
                done: 14,
                total: 14,
            },
            received: vec!["/home/ada/Téléchargements/Camera".into()],
            ..demo::received()
        };
        shot(app(during(folder.clone())), "received-folder");
        let known = Transfer {
            known: 312,
            refused: 2,
            ..folder
        };
        shot(app(during(known)), "received-known");

        let phone = || Panel::Device(demo::fingerprint(PHONE));
        let mut trusted = demo::calm();
        let end = demo::now() + Duration::from_secs(12 * 86_400 + 60);
        trusted.devices[0].standing = Standing::Known(Accept::Until(end));
        trusted.devices[0].folder = Some("/home/ada/Images/Téléphone".into());
        shot(opened(trusted.clone(), phone()), "card-trusted");
        trusted.devices[0].is_silenced = true;
        trusted.devices[0].completes = true;
        shot(opened(trusted.clone(), phone()), "card-silenced");
        let mut stranger = demo::calm();
        stranger.devices[2].is_silenced = true;
        let tablet = Panel::Device(demo::fingerprint(TABLET));
        shot(opened(stranger, tablet), "card-silenced-stranger");
        shot(preferences(app(trusted), 4, &[]), "preferences-trust");

        let guest = |app: App| {
            let mut app = app;
            app.prefs.transfers.door = Door::Known;
            with(app, [Message::Moment(true)])
        };
        shot(guest(app(demo::calm())), "door-open");
        let mut receiving = guest(app(demo::calm()));
        receiving.prefs.transfers.rules = vec![
            Rule {
                extensions: "cbz, cbr".to_string(),
                folder: "/mnt/livres/Bandes dessinées".into(),
            },
            Rule {
                extensions: String::new(),
                folder: "/home/ada/Images".into(),
            },
        ];
        let receiving = preferences(receiving, 3, &[]);
        shot(sized(receiving, 1160.0, 860.0), "preferences-rules");

        set_locale(Locale::En);
        let asked = || app(english(asked(from_phone(demo::camera()))));
        let into = Message::Completes(true);
        // In assets/screenshots.
        shot(with(asked(), [into.clone()]), "english-request");
        shot(with(asked(), [into, Message::Details]), "request-english");
    });
}

const LARGE: [Change; 2] = [
    Change::FontSize(FontSize::Large),
    Change::TextSize(TextSize::XLarge),
];

fn changed(app: App, changes: impl IntoIterator<Item = Change>) -> App {
    let changes = changes.into_iter();
    let mut app = with(
        app,
        changes.map(|change| Message::Edit(Edit::Standard(change))),
    );
    app.notice = None;
    app
}

#[test]
fn shots_of_the_accessibility() {
    with_globals(|| {
        set_reduced_motion(true);
        let reset = || {
            crate::preferences::Prefs::default().standard.apply();
            set_reduced_motion(true);
        };
        shot(changed(main_screen(), LARGE), "text-168");
        let nobody = app(behind_a_firewall(demo::alone()));
        shot(changed(nobody, LARGE), "text-168-nobody");
        let parcel = opened(loaded(), Panel::Parcel);
        shot(changed(parcel, LARGE), "text-168-parcel");
        reset();
        let dyslexia = [Change::DyslexiaFont(true)];
        shot(changed(main_screen(), dyslexia), "dyslexia");
        reset();
        let contrast = [Change::HighContrast(true)];
        shot(changed(main_screen(), contrast), "high-contrast");
        theme("stellar_blade", "enya");
        shot(main_screen(), "high-contrast-light");
        reset();
        // With its movements, one second after the start.
        set_reduced_motion(false);
        let mut driver = Driver::new(main_screen());
        driver.wait(1.0);
        save(&mut driver, "in-motion");
    });
}

#[test]
fn shots_of_the_windows() {
    with_globals(|| {
        set_reduced_motion(true);
        for (width, height) in [
            (900.0, 560.0),
            (640.0, 700.0),
            (400.0, 700.0),
            (360.0, 320.0),
            (1160.0, 340.0),
            (760.0, 1200.0),
        ] {
            let name = format!("window-{width}x{height}");
            shot(sized(main_screen(), width, height), &name);
        }
        let narrow = |app| sized(app, 400.0, 700.0);
        shot(narrow(app(loaded())), "narrow-calm");
        shot(narrow(app(demo::alone())), "narrow-nobody");
        shot(
            narrow(opened(behind_a_firewall(demo::alone()), Panel::Guide)),
            "narrow-guide",
        );
        shot(narrow(opened(loaded(), Panel::Others)), "narrow-list");
        shot(narrow(reported(demo::calm())), "narrow-report");
        let phone = Panel::Device(demo::fingerprint(PHONE));
        shot(narrow(opened(loaded(), phone)), "narrow-device");
        shot(narrow(opened(loaded(), Panel::Parcel)), "narrow-parcel");
        let large = narrow(app(loaded()));
        shot(changed(large, LARGE), "narrow-text-168");
        let low = sized(opened(loaded(), Panel::Parcel), 360.0, 320.0);
        shot(low, "low-parcel");
    });
}

/// The invented network, for a reader of English.
fn english(mut state: State) -> State {
    let named = |name: &mut String| {
        let words = [
            ("Téléphone", "Phone"),
            ("PC portable", "Laptop"),
            ("Tablette", "Tablet"),
        ];
        let found = words.iter().find(|(french, _)| french == name);
        if let Some((_, english)) = found {
            *name = english.to_string();
        }
    };
    for device in &mut state.devices {
        named(&mut device.name);
    }
    for transfer in &mut state.transfers {
        named(&mut transfer.peer.name);
    }
    if let Some(request) = &mut state.request {
        named(&mut request.from.name);
        if let Offer::Files { folder, .. } = &mut request.offer {
            *folder = "/home/ada/Downloads".into();
        }
    }
    state
}

#[test]
fn shots_of_preferences_and_english() {
    with_globals(|| {
        set_reduced_motion(true);
        let state = || behind_a_firewall(demo::calm());
        let general = preferences(app(state()), 0, &["startup", "shortcuts"]);
        shot(sized(general, 1160.0, 1000.0), "preferences");
        shot(preferences(app(state()), 1, &[]), "preferences-appearance");
        shot(preferences(app(state()), 3, &[]), "preferences-receiving");
        let mut renamed = state();
        renamed.devices[1].standing = Standing::Impostor {
            known_as: Some("PC de Tom".to_string()),
        };
        renamed.request = Some(demo::request());
        shot(preferences(app(renamed), 4, &[]), "preferences-devices");
        let network = preferences(app(state()), 5, &[]);
        shot(sized(network, 1160.0, 900.0), "preferences-network");
        shot(preferences(app(state()), 6, &[]), "preferences-about");
        let narrow = preferences(sized(app(state()), 420.0, 700.0), 3, &[]);
        shot(narrow, "preferences-narrow");
        theme("stellar_blade", "enya");
        shot(preferences(app(state()), 3, &[]), "preferences-light");
        theme("stellar_blade", "kaya");

        set_locale(Locale::En);
        let state = || english(behind_a_firewall(demo::calm()));
        // english-parcel and english-nobody are in assets/screenshots, with the
        // card pictures of the approved states in English.
        shot(app(english(demo::busy())), "english");
        let files = Given::Files {
            paths: vec!["/home/ada/Holidays".into()],
            left: 0,
        };
        let phone = Point::new(846.0, 154.0);
        let calm = app(english(demo::calm()));
        save(&mut holding(calm, files, phone), "english-drop");
        let mut heavy = demo::calm();
        heavy.parcel.items = vec![
            demo::item(1, "plan.pdf", 1, 2_100_000),
            demo::item(2, "Holidays", 9, 38_000_000),
            Item {
                bulk: Arc::new([Weight {
                    bulk: Bulk::NodeModules,
                    files: 9_403,
                    bytes: 210_000_000,
                }]),
                ..demo::item(3, "site", 9_441, 214_000_000)
            },
            demo::item(4, "tickets.pdf", 1, 400_000),
        ];
        shot(opened(english(heavy), Panel::Parcel), "english-parcel");
        let mut alone = behind_a_firewall(demo::alone());
        alone.me.name = "desk".to_string();
        shot(app(alone), "english-nobody");
        let mut parked = english(waiting(Wait::Cut, 5, true));
        let phone = Panel::Device(demo::fingerprint(PHONE));
        parked.me.name = "desk".to_string();
        shot(opened(parked, phone), "english-waiting");
        shot(opened(state(), Panel::Firewall), "english-firewall");
        shot(reported(state()), "english-report");
        shot(preferences(app(state()), 3, &[]), "english-preferences");
        shot(app(english(demo::calm())), "english-calm");
    });
}

/// The window at `seconds` of the scene's clock, drawn and saved.
fn at_time(driver: &mut Driver, seconds: f32, name: &str) -> Vec<u8> {
    driver.app.scene_at = Some(Duration::from_secs_f32(seconds));
    save(driver, name)
}

/// A window that rests at 100 s of the scene's clock, with every picture of
/// the scene read.
fn resting(mut app: App) -> App {
    app.scene_at = Some(Duration::from_secs(100));
    app.play = tetrapod_scene::Play::new(Duration::from_secs(90), crate::screens::story_of(&app));
    app.read_scene_now();
    app
}

/// Mean difference of two pictures of the same size, in levels of 255.
fn difference(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let sum: u64 = a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .map(|(p, q)| (0..3).map(|c| u64::from(p[c].abs_diff(q[c]))).sum::<u64>())
        .sum();
    sum as f64 / (a.len() / 4 * 3) as f64
}

fn on_the_card() -> bool {
    std::env::var("TETRAPOD_RENDERER").is_ok_and(|renderer| renderer == "wgpu")
}

/// At rest the graphics card draws each scene as its still: the window is the
/// same as the one that shows the still itself, within 3 levels on average.
/// With the processor both are the still.
#[test]
fn the_scene_at_rest_is_its_still() {
    with_globals(|| {
        type State = (&'static str, fn() -> App);
        let states: [State; 6] = [
            ("accueil", accueil),
            ("rampe", || {
                let mut state = demo::calm();
                state.parcel = five_files();
                app(state)
            }),
            ("attente", attente),
            ("demande", demande),
            // A flight rests when nothing has moved for a while.
            ("route", || {
                let mut app = en_route(true);
                let mut state = app.state.clone();
                for transfer in &mut state.transfers {
                    transfer.silent = Some(Duration::from_secs(6));
                }
                show(&mut app, state);
                app
            }),
            ("arrive", arrive),
        ];
        let mut worst = Vec::new();
        for (family, variant) in [("stellar_blade", "kaya"), ("stellar_blade", "enya")] {
            theme(family, variant);
            for (name, state) in states {
                let live = save(
                    &mut Driver::new(resting(state())),
                    &format!("rest-{name}-{variant}-card"),
                );
                let mut still = resting(state());
                still.stills_only = true;
                let still = save(
                    &mut Driver::new(still),
                    &format!("rest-{name}-{variant}-still"),
                );
                let levels = difference(&live, &still);
                worst.push(format!("{name} {variant}: {levels:.2}"));
                assert!(levels < 3.0, "{name} in {variant}: {levels:.2} levels");
            }
        }
        println!("at rest, card against still: {}", worst.join(", "));
        if !on_the_card() {
            println!("(drawn by the processor: both are the still)");
        }
    });
}

/// The take-off, at the times of the approved film (decollage-planche.png):
/// pressed at 1.0 s, the other device answers at 3.3 s, then the bytes go at
/// 12 MB/s and everything has left at 8.4 s.
#[test]
fn shots_of_the_take_off_at_the_times_of_the_film() {
    with_globals(|| {
        let mut state = demo::calm();
        state.parcel = five_files();
        let mut driver = Driver::new(resting(with_photos(app(state))));
        driver.app.sent_photos = driver.app.ramp_photos();
        let at = |seconds: f32| Duration::from_secs_f32(seconds);
        driver.app.play = tetrapod_scene::Play::new(at(0.0), crate::screens::story_of(&driver.app));
        let sending = |phase: Phase, done: f32| Transfer {
            phase,
            files: Count {
                done: (done * 5.0) as u64,
                total: 5,
            },
            bytes: Count {
                done: (done * 96_000_000.0) as u64,
                total: 96_000_000,
            },
            speed: Some(12_000_000),
            ..demo::sending()
        };
        let moment = |driver: &mut Driver, seconds: f32, transfer: Option<Transfer>| {
            driver.app.scene_at = Some(at(seconds));
            if let Some(transfer) = transfer {
                let mut state = driver.app.state.clone();
                state.parcel.items.clear();
                state.transfers = vec![transfer];
                show(&mut driver.app, state);
            }
        };
        type Moment = (f32, &'static str, Option<(Phase, f32)>);
        let film: [Moment; 12] = [
            (0.3, "accueil", None),
            (1.0, "vous-touchez", Some((Phase::Preparing, 0.0))),
            (1.5, "les-photos-montent", None),
            (2.4, "la-rampe-se-ferme", None),
            (3.3, "les-moteurs-s-allument", Some((Phase::Moving, 0.0))),
            (3.9, "decollage", None),
            (4.7, "au-dessus-du-nuage", Some((Phase::Moving, 0.20))),
            (5.5, "virage-vers-la-lumiere", Some((Phase::Moving, 0.39))),
            (6.5, "la-lumiere-de-bureau", Some((Phase::Moving, 0.63))),
            (7.4, "en-route", Some((Phase::Moving, 0.82))),
            (8.4, "approche", Some((Phase::Moving, 1.0))),
            (9.2, "arrive", Some((Phase::Done, 1.0))),
        ];
        let mut last: Option<Vec<u8>> = None;
        for (index, (seconds, name, transfer)) in film.into_iter().enumerate() {
            moment(
                &mut driver,
                seconds,
                transfer.map(|(phase, done)| sending(phase, done)),
            );
            let picture = at_time(&mut driver, seconds, &format!("film-{index:02}-{name}"));
            // The processor draws stills: only the texts change there.
            if let Some(before) = last.as_ref().filter(|_| on_the_card()) {
                assert!(difference(before, &picture) > 0.0, "{name} moved");
            }
            last = Some(picture);
        }
    });
}

/// The flight at 12 and 100 MB/s, half a second apart, and the arrival.
#[test]
fn shots_of_the_flight_and_the_arrival() {
    with_globals(|| {
        for (speed, tag) in [(12_000_000, "12"), (100_000_000, "100")] {
            let mut app = en_route(false);
            app.state.transfers[0].speed = Some(speed);
            let mut driver = Driver::new(resting(app));
            driver.app.play = tetrapod_scene::Play::new(
                Duration::from_secs(90),
                crate::screens::story_of(&driver.app),
            );
            let one = at_time(&mut driver, 100.0, &format!("vol-{tag}-a"));
            let two = at_time(&mut driver, 100.5, &format!("vol-{tag}-b"));
            if on_the_card() {
                assert!(
                    difference(&one, &two) > 0.5,
                    "the ground goes by at {tag} MB/s"
                );
            }
        }
        let mut driver = Driver::new(resting(en_route(false)));
        let story = crate::screens::story_of(&driver.app);
        driver.app.play = tetrapod_scene::Play::new(Duration::from_secs(90), story);
        let mut arrived = driver.app.state.clone();
        arrived.transfers = arrive().state.transfers;
        driver.app.scene_at = Some(Duration::from_secs(100));
        show(&mut driver.app, arrived);
        for (seconds, tag) in [(100.3, "a"), (100.9, "b"), (103.0, "c"), (106.0, "d")] {
            at_time(&mut driver, seconds, &format!("arrivee-{tag}"));
        }
    });
}

/// The vapour of the home once the window is touched, a visitor coming down
/// over the plates, then its files coming in: drawn from the layers, with the
/// still of each beside it.
#[test]
fn shots_of_the_vapour_and_of_a_visitor() {
    with_globals(|| {
        let mut driver = Driver::new(resting(accueil()));
        driver.app.play.touch(Duration::from_secs(100));
        for (seconds, tag) in [(100.0, "a"), (103.0, "b"), (106.0, "c")] {
            at_time(&mut driver, seconds, &format!("vapeur-{tag}"));
        }
        let mut driver = Driver::new(resting(accueil()));
        let request = demande().state;
        show(&mut driver.app, request);
        for (seconds, tag) in [(100.2, "a"), (100.8, "b"), (103.0, "c"), (113.0, "d")] {
            at_time(&mut driver, seconds, &format!("visiteur-{tag}"));
        }
        let coming = Transfer {
            phase: Phase::Moving,
            bytes: Count {
                done: 60,
                total: 100,
            },
            ..demo::received()
        };
        let mut state = driver.app.state.clone();
        state.request = None;
        state.transfers = vec![coming];
        driver.app.scene_at = Some(Duration::from_secs(114));
        show(&mut driver.app, state);
        let story = driver.app.play.story();
        let frame = driver.app.play.frame(Duration::from_secs(115));
        assert_eq!(story.told, tetrapod_scene::Told::Settling, "{story:?}");
        assert!(frame.visitor_jets > 0.99, "{story:?} {frame:?}");
        at_time(&mut driver, 115.0, "visiteur-e");
    });
}

/// Each state of the approved pictures drawn by the graphics card, two seconds
/// after a touch of the window: the vapour drifts, a flight goes by, the rest
/// lies still. `prepare` sets the variant. The processor draws the stills of
/// `shots_of_the_approved_pictures` instead.
fn on_the_card_in(tag: &str, prepare: impl Fn(&mut Driver)) {
    if !on_the_card() {
        println!("drawn by the processor: see shots_of_the_approved_pictures");
        return;
    }
    for name in DESIGN {
        let mut driver = design(name);
        prepare(&mut driver);
        driver.app.notice = None;
        driver.app.scene_at = Some(Duration::from_secs(100));
        driver.app.play = tetrapod_scene::Play::new(
            Duration::from_secs(90),
            crate::screens::story_of(&driver.app),
        );
        driver.app.read_scene_now();
        driver.app.play.touch(Duration::from_secs(100));
        at_time(&mut driver, 102.0, &format!("card-{name}{tag}"));
    }
}

#[test]
fn shots_of_the_approved_pictures_on_the_card() {
    with_globals(|| on_the_card_in("", |_| {}));
}

#[test]
fn shots_of_the_approved_pictures_on_the_card_in_a_light_theme() {
    with_globals(|| {
        theme("stellar_blade", "enya");
        on_the_card_in("-light", |_| {});
    });
}

#[test]
fn shots_of_the_approved_pictures_on_the_card_with_large_texts() {
    with_globals(|| {
        on_the_card_in("-text-168", |driver| {
            for change in LARGE {
                let _ = driver.app.update(Message::Edit(Edit::Standard(change)));
            }
        });
    });
}

#[test]
fn shots_of_the_approved_pictures_on_the_card_in_english() {
    with_globals(|| {
        set_locale(Locale::En);
        on_the_card_in("-english", |driver| {
            let state = english(driver.app.state.clone());
            show(&mut driver.app, state);
        });
    });
}

/// The take-off of the film up to `until` seconds: pressed at 1.0 s, the
/// other device answers at 3.3 s.
fn take_off(until: f32) -> Driver {
    let at = Duration::from_secs_f32;
    let mut state = demo::calm();
    state.parcel = five_files();
    let mut driver = Driver::new(resting(with_photos(app(state))));
    driver.app.sent_photos = driver.app.ramp_photos();
    driver.app.play = tetrapod_scene::Play::new(at(0.0), crate::screens::story_of(&driver.app));
    for (seconds, phase) in [(1.0, Phase::Preparing), (3.3, Phase::Moving)] {
        if seconds > until {
            break;
        }
        driver.app.scene_at = Some(at(seconds));
        let mut state = driver.app.state.clone();
        state.parcel.items.clear();
        state.transfers = vec![Transfer {
            phase,
            files: Count { done: 0, total: 5 },
            bytes: Count {
                done: 0,
                total: 96_000_000,
            },
            speed: Some(12_000_000),
            ..demo::sending()
        }];
        show(&mut driver.app, state);
    }
    driver.app.scene_at = Some(at(until));
    driver
}

/// A visitor that came down at 100 s over the home, its request answered and
/// its files coming in from 114 s.
fn visitor(coming: bool) -> Driver {
    let mut driver = Driver::new(resting(accueil()));
    show(&mut driver.app, demande().state);
    if coming {
        let mut state = driver.app.state.clone();
        state.request = None;
        state.transfers = vec![Transfer {
            phase: Phase::Moving,
            bytes: Count {
                done: 60,
                total: 100,
            },
            ..demo::received()
        }];
        driver.app.scene_at = Some(Duration::from_secs(114));
        show(&mut driver.app, state);
    }
    driver
}

/// What texts lie over a moment of the scene.
#[derive(Clone, Copy)]
enum Over {
    Home(tetrapod_scene::Scene, crate::ui::deck::Head),
    Panel,
    Journey(usize),
}

type Moment = (&'static str, f32, fn() -> Driver, Over);

/// The moments of the scene that move, with the texts over them.
fn moving_moments() -> [Moment; 13] {
    use crate::ui::deck::Head;
    use tetrapod_scene::Scene;
    [
        (
            "vapour",
            103.0,
            || vapour(accueil()),
            Over::Home(Scene::Home, Head::Name),
        ),
        (
            "vapour on the ramp",
            103.0,
            || {
                let mut state = demo::calm();
                state.parcel = five_files();
                vapour(with_photos(app(state)))
            },
            Over::Home(Scene::Ramp, Head::News),
        ),
        ("engines", 3.3, || take_off(3.3), Over::Journey(1)),
        ("lift", 3.9, || take_off(3.9), Over::Journey(1)),
        ("dust rises", 4.3, || take_off(4.3), Over::Journey(1)),
        ("dust closed", 4.7, || take_off(4.7), Over::Journey(1)),
        ("dust opens", 5.5, || take_off(5.5), Over::Journey(1)),
        (
            "flight at 100 MB/s",
            100.0,
            || {
                let mut app = en_route(false);
                app.state.transfers[0].speed = Some(100_000_000);
                flying(app)
            },
            Over::Journey(1),
        ),
        (
            "two flights",
            100.0,
            || flying(en_route(true)),
            Over::Journey(2),
        ),
        (
            "arrival",
            100.3,
            || {
                let mut driver = flying(en_route(false));
                let mut arrived = driver.app.state.clone();
                arrived.transfers = arrive().state.transfers;
                show(&mut driver.app, arrived);
                driver
            },
            Over::Journey(1),
        ),
        ("visitor comes down", 100.8, || visitor(false), Over::Panel),
        ("visitor hovers", 103.0, || visitor(false), Over::Panel),
        ("visitor settles", 115.0, || visitor(true), Over::Journey(1)),
    ]
}

/// A window at rest, touched at 100 s.
fn vapour(app: App) -> Driver {
    let mut driver = Driver::new(resting(app));
    driver.app.play.touch(Duration::from_secs(100));
    driver
}

/// A window whose flight began at 90 s.
fn flying(app: App) -> Driver {
    let mut driver = Driver::new(resting(app));
    driver.app.play = tetrapod_scene::Play::new(
        Duration::from_secs(90),
        crate::screens::story_of(&driver.app),
    );
    driver.app.scene_at = Some(Duration::from_secs(100));
    driver
}

/// The texts over the scene while it moves, drawn by the graphics card: over
/// the vapour, the take-off and its dust, the flights, the arrival and a
/// visitor. Measured the way `ui::scene` measures them over the stills, in
/// every theme of `light`, at 4.5:1. The processor draws only stills, which
/// that test measures already.
fn texts_over_the_moving_scene(light: bool) {
    use crate::ui::deck::Deck;
    use crate::ui::scene::measure::{self, Under};
    if !on_the_card() {
        println!("drawn by the processor: the stills are measured in ui::scene");
        return;
    }
    // The renderer of the card is let go before a failure is told.
    let worst = with_globals(|| {
        let themes: Vec<(&str, &str)> = colony_ui::theme::THEME_FAMILIES
            .iter()
            .flat_map(|family| family.variants.iter().map(move |v| (family.key, v.key)))
            .filter(|(family, variant)| {
                colony_ui::set_active_theme(family, variant);
                crate::ui::Look::current(DRAWN).mode.light()
                    == if light {
                        tetrapod_scene::Light::Matin
                    } else {
                        tetrapod_scene::Light::Soir
                    }
            })
            .collect();
        let half = 0.5;
        let mut worst: Vec<(f32, String)> = Vec::new();
        for (moment, seconds, make, over) in moving_moments() {
            let mut driver = make();
            driver.app.scene_at = Some(Duration::from_secs_f32(seconds));
            driver.app.backdrop = true;
            for (family, variant) in &themes {
                theme(family, variant);
                driver.app.read_scene_now();
                assert!(
                    driver.app.scene_alive(true),
                    "{moment} in {variant}: the card draws the scene"
                );
                let look = crate::ui::Look::current(driver.app.size);
                let deck = Deck::new(driver.app.size, &look);
                let texts = match over {
                    Over::Home(scene, head) => measure::home(&look, &deck, scene, head, false),
                    Over::Panel => measure::panel(&look, &deck),
                    Over::Journey(columns) => measure::journey(&look, &deck, columns),
                };
                let (size, pixels) = driver.picture(half);
                let ground = Under::drawn(&pixels, size.width as usize, size.height as usize, half);
                for (ratio, text) in measure::below(&ground, &texts, 4.5) {
                    worst.push((
                        ratio,
                        format!("{family} {variant}, {moment}: {text} {ratio:.2}"),
                    ));
                }
            }
            // One picture of each moment, in the first theme, to look at.
            if std::env::var_os("TETRAPOD_SHOTS").is_some() {
                theme(themes[0].0, themes[0].1);
                driver.app.read_scene_now();
                driver.app.backdrop = false;
                let moment: String = moment
                    .chars()
                    .map(|c| if c.is_alphanumeric() { c } else { '-' })
                    .collect();
                let name = format!("moving-{}-{moment}", themes[0].1);
                save(&mut driver, &name);
            }
        }
        worst.sort_by(|a, b| a.0.total_cmp(&b.0));
        worst
    });
    let shown: Vec<_> = worst
        .iter()
        .take(16)
        .map(|(_, what)| what.as_str())
        .collect();
    assert!(
        worst.is_empty(),
        "{} texts under 4.5:1 over the moving scene, the worst:\n{}",
        worst.len(),
        shown.join("\n")
    );
}

const DRAWN: Size = crate::ui::look::DRAWN_FOR;

#[test]
fn the_texts_are_read_over_the_moving_scene_in_dark_themes() {
    texts_over_the_moving_scene(false);
}

#[test]
fn the_texts_are_read_over_the_moving_scene_in_light_themes() {
    texts_over_the_moving_scene(true);
}
