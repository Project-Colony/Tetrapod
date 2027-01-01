//! Does the scene slow a transfer down? Two engines on the loopback of the
//! sandbox send 4 GB to each other, once with the window drawing the flight at
//! 30 frames a second, once without, five times each. A measure to read, with
//! the graphics card and an optimised build:
//!
//! `TETRAPOD_RENDERER=wgpu WGPU_BACKEND=vulkan TMPDIR=<a folder on a disk>
//! cargo test --release speed -- --ignored --nocapture`
//!
//! The received file is removed after each run. The file sent is sparse: it
//! takes no room.

use super::demo::{self, with_globals};
use super::driver::Driver;
use crate::engine::computer::{Awake, Computer};
use crate::engine::network::{Card, CardKind};
use crate::engine::state::{Reception, State};
use crate::engine::{Accept, Engine, Event, Fingerprint, Places, Settings, Setup, Update, Updates};
use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use iced::futures::executor::block_on;
use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const BYTES: u64 = 4_000_000_000;
const RUNS: usize = 5;
const FRAME: Duration = Duration::from_millis(33);

/// A computer on the loopback, with no firewall and no sleep.
#[derive(Debug)]
struct Loopback;

impl Computer for Loopback {
    fn cards(&self) -> Vec<Card> {
        vec![Card {
            name: "eth0".to_string(),
            address: Ipv4Addr::new(127, 0, 0, 2),
            prefix: 8,
            kind: CardKind::Wired,
        }]
    }

    fn zone_of(&self, _card: String) -> BoxFuture<'static, Option<String>> {
        Box::pin(async { None })
    }

    fn wakes(&self) -> BoxStream<'static, ()> {
        Box::pin(futures_util::stream::pending())
    }

    fn stay_awake(&self) -> BoxFuture<'static, Option<Awake>> {
        Box::pin(async { None })
    }

    fn downloads(&self) -> PathBuf {
        unreachable!("the folder is in the settings")
    }
}

struct One {
    engine: Engine,
    updates: Updates,
    state: State,
    events: Vec<Event>,
    downloads: PathBuf,
}

impl One {
    fn start(root: &Path, name: &str, others_port: u16) -> One {
        let downloads = root.join("Downloads");
        fs::create_dir_all(&downloads).unwrap();
        let settings = Settings {
            name: Some(name.to_string()),
            folder: Some(downloads.clone()),
            port: 0,
            limit: u64::MAX / 4,
            day_limit: u64::MAX / 4,
            ..Settings::default()
        };
        let places = Places::inside(&root.join("data"));
        let mut setup = Setup::new(places, settings, std::sync::Arc::new(Loopback));
        setup.others_port = others_port;
        let (engine, updates) = Engine::start(setup).unwrap();
        let mut one = One {
            engine,
            updates,
            state: State::default(),
            events: Vec::new(),
            downloads,
        };
        one.until(|state| matches!(state.reception, Reception::Open { .. }));
        one
    }

    fn hear(&mut self) {
        match block_on(self.updates.next()).expect("the engine stopped") {
            Update::State(state) => self.state = *state,
            Update::Event(event) => self.events.push(*event),
        }
    }

    fn until(&mut self, reached: impl Fn(&State) -> bool) {
        while !reached(&self.state) {
            self.hear();
        }
    }

    fn event<T>(&mut self, pick: impl Fn(&Event) -> Option<T>) -> T {
        loop {
            while !self.events.is_empty() {
                if let Some(found) = pick(&self.events.remove(0)) {
                    return found;
                }
            }
            self.hear();
        }
    }

    fn port(&self) -> u16 {
        match self.state.reception {
            Reception::Open { port } => port,
            _ => unreachable!(),
        }
    }

    fn meet(&mut self, other: u16) -> Fingerprint {
        self.engine.add_address(format!("127.0.0.1:{other}"));
        self.event(|event| match event {
            Event::Added { peer, .. } => Some(peer.fingerprint.clone()),
            Event::NotFound { why, .. } => panic!("not found: {why:?}"),
            _ => None,
        })
    }

    /// Sends `file` to `to` and waits until it has arrived. How long it took.
    fn send(&mut self, to: &Fingerprint, file: &Path) -> Duration {
        self.engine.clear();
        self.engine.add(vec![file.to_path_buf()]);
        self.until(|state| !state.parcel.items.is_empty() && !state.parcel.is_counting());
        self.events.clear();
        let start = Instant::now();
        self.engine.send(to.clone());
        let done = self.event(|event| match event {
            Event::Finished(transfer) => Some(transfer.clone()),
            _ => None,
        });
        let took = start.elapsed();
        assert_eq!(done.bytes.done, BYTES, "{done:?}");
        took
    }
}

fn mean(times: &[Duration]) -> f64 {
    times.iter().map(Duration::as_secs_f64).sum::<f64>() / times.len() as f64
}

/// The middle one: a run slowed by another program on the computer does not
/// count more than any other.
fn median(times: &[Duration]) -> f64 {
    let mut sorted: Vec<f64> = times.iter().map(Duration::as_secs_f64).collect();
    sorted.sort_by(f64::total_cmp);
    sorted[sorted.len() / 2]
}

#[test]
#[ignore = "a measure to read, with the graphics card and an optimised build"]
fn a_transfer_is_as_fast_with_the_scene_moving() {
    with_globals(|| {
        let root = tempfile::tempdir().unwrap();
        let mut sender = One::start(&root.path().join("a"), "Bureau", 21_001);
        let mut receiver = One::start(&root.path().join("b"), "Portable", 21_002);
        let to = sender.meet(receiver.port());
        let from = receiver.meet(sender.port());
        sender.engine.set_accept(to.clone(), Accept::Ask);
        receiver.engine.set_accept(from, Accept::Always);
        let file = root.path().join("a").join("Sauvegarde.img");
        fs::File::create(&file).unwrap().set_len(BYTES).unwrap();

        // The window of a flight, drawn by the graphics card when there is one.
        let mut app = demo::app(demo::calm());
        let mut state = app.state.clone();
        state.transfers = vec![crate::engine::state::Transfer {
            speed: Some(300_000_000),
            ..demo::sending()
        }];
        demo::show(&mut app, state);
        app.read_scene_now();
        let mut driver = Driver::new(app);
        println!(
            "the scene is drawn by the graphics card: {}",
            driver.app.scene_alive(true)
        );

        let mut plain = Vec::new();
        let mut drawn = Vec::new();
        let mut frames = 0u32;
        let mut drawing = Duration::ZERO;
        // What a frame takes to draw, against the time between two.
        let mut busy = Duration::ZERO;
        // A first transfer warms the disk and the caches; it is not counted.
        let warm = sender.send(&to, &file);
        receiver.until(|state| state.transfers.iter().all(|one| one.is_over()));
        for entry in fs::read_dir(&receiver.downloads).unwrap() {
            fs::remove_file(entry.unwrap().path()).unwrap();
        }
        println!("warm-up: {:.2} s", warm.as_secs_f64());
        for run in 0..RUNS {
            // Each in turn first, so that a slow moment of the computer falls
            // on both alike.
            let order = if run % 2 == 0 {
                [false, true]
            } else {
                [true, false]
            };
            for with_scene in order {
                let finished = AtomicBool::new(false);
                let took = std::thread::scope(|scope| {
                    let sending = scope.spawn(|| {
                        let took = sender.send(&to, &file);
                        finished.store(true, Ordering::SeqCst);
                        took
                    });
                    if with_scene {
                        let start = Instant::now();
                        let mut next = Instant::now();
                        while !finished.load(Ordering::SeqCst) {
                            let one = Instant::now();
                            driver.picture(1.0);
                            busy += one.elapsed();
                            frames += 1;
                            next += FRAME;
                            std::thread::sleep(next.saturating_duration_since(Instant::now()));
                        }
                        drawing += start.elapsed();
                    }
                    sending.join().unwrap()
                });
                // The file arrived whole; it goes, to leave the disk as it was.
                receiver.until(|state| state.transfers.iter().all(|one| one.is_over()));
                for entry in fs::read_dir(&receiver.downloads).unwrap() {
                    let path = entry.unwrap().path();
                    assert_eq!(fs::metadata(&path).unwrap().len(), BYTES);
                    fs::remove_file(&path).unwrap();
                }
                println!(
                    "run {run}, {}: {:.2} s, {:.0} MB/s",
                    if with_scene {
                        "scene at 30 fps"
                    } else {
                        "no scene"
                    },
                    took.as_secs_f64(),
                    BYTES as f64 / 1e6 / took.as_secs_f64()
                );
                if with_scene {
                    drawn.push(took);
                } else {
                    plain.push(took);
                }
            }
        }
        let (without, with) = (median(&plain), median(&drawn));
        let on_average = (mean(&drawn) / mean(&plain) - 1.0) * 100.0;
        // Each run with the scene against the one beside it in time: what the
        // rest of the computer did weighs on both alike.
        let mut ratios: Vec<f64> = drawn
            .iter()
            .zip(&plain)
            .map(|(with, without)| with.as_secs_f64() / without.as_secs_f64())
            .collect();
        ratios.sort_by(f64::total_cmp);
        let slower = (ratios[ratios.len() / 2] - 1.0) * 100.0;
        println!(
            "median without the scene {without:.2} s, with it {with:.2} s; runs side by side: \
             {slower:+.2} % ({on_average:+.2} % on average), {:.1} frames a second drawn, {:.1} ms each",
            f64::from(frames) / drawing.as_secs_f64().max(1e-3),
            busy.as_secs_f64() * 1e3 / f64::from(frames.max(1))
        );
        assert!(slower < 2.0, "{slower:.2} % slower with the scene");
    });
}
