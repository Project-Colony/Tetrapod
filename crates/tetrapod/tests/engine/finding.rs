//! Finding devices, and what the state says when something is in the way.

use crate::desk::{Desk, Phone, ReceivingPhone, file};
use localsend::discovery::{self, DiscoveryConfig};
use localsend::http::server::{ServerConfigV2, ServerHandle, start_with_port};
use localsend::model::discovery::ProtocolType;
use localsend::multicast::{DEFAULT_MULTICAST_GROUP, MulticastDevice};
use localsend::util::interface::InterfaceFilter;
use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tetrapod::computer::ThisComputer;
use tetrapod::engine::Yes;
use tetrapod::engine::cause::{Cause, cause};
use tetrapod::engine::computer::Computer;
use tetrapod::engine::network::Card;
use tetrapod::engine::state::{Kind, Phase, Reception, Search, Standing, Wait};
use tetrapod::engine::{Accept, Event, Failure, Setup, State};
use tokio::sync::oneshot;
use tokio::time::timeout;

async fn not_found(desk: &mut Desk, typed: &str) -> Failure {
    desk.engine.add_address(typed.to_string());
    desk.event(|event| match event {
        Event::NotFound { why, .. } => Some(why.clone()),
        Event::Added { peer, .. } => panic!("found {peer:?}"),
        _ => None,
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn an_address_typed_by_hand() {
    let mut desk = Desk::new("Desk").await;
    let phone = ReceivingPhone::new("Phone\u{202E}", None).await;
    let found = desk.meet(phone.handle.port()).await;
    assert_eq!((found.name.as_str(), found.kind), ("Phone", Kind::Phone));
    let port = phone.handle.port();
    desk.until("it is on the radar", |state| {
        matches!(&state.devices[..], [one] if one.here
            && one.standing == Standing::Unknown
            && one.model == "Samsung"
            && matches!(&one.links[..], [link] if link.address.port == port
                && link.answered.is_some()
                && link.called.is_none()))
    })
    .await;

    let own = format!("127.0.0.1:{}", desk.port());
    assert_eq!(not_found(&mut desk, &own).await, Failure::Itself);
    // Its own question does not make it one of the devices.
    desk.engine.search();
    desk.until("searched", |state| state.search == Search::Calling)
        .await;
    desk.until("only the phone", |state| {
        state.search == Search::Idle && state.devices.len() == 1 && !state.reached
    })
    .await;
    assert_eq!(
        not_found(&mut desk, "127.0.0.1:1").await,
        Failure::Unreachable
    );
    assert_eq!(
        not_found(&mut desk, "my phone").await,
        Failure::NotAnAddress
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_address_typed_during_a_change_of_network() {
    let quick = |setup: &mut Setup| setup.patience.glance = Duration::from_millis(20);
    let mut desk = Desk::with("Desk", quick).await;
    let phone = ReceivingPhone::new("Phone", None).await;
    // The search starts again while the device answers.
    for number in 2..8 {
        desk.place.connect_to([127, 0, 0, number].into(), 8);
        let peer = desk.meet(phone.handle.port()).await;
        assert_eq!(peer.name, "Phone");
        desk.engine.forget(peer.fingerprint);
    }
}

/// A device that speaks without encryption.
async fn plain_phone(name: &str) -> (ServerHandle, oneshot::Sender<()>) {
    let (event_tx, _events) = tokio::sync::mpsc::channel(8);
    let (stop, stopped) = oneshot::channel();
    let info = localsend::http::state::ClientInfo {
        alias: name.to_string(),
        version: "2.2".to_string(),
        device_model: None,
        device_type: None,
        token: "random".to_string(),
    };
    let config = ServerConfigV2 {
        pin: None,
        verify_checksums: false,
        event_tx,
    };
    let plain = start_with_port(
        0,
        None,
        info,
        None,
        Some(config),
        Default::default(),
        stopped,
    );
    (plain.await.unwrap(), stop)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_without_encryption_is_said_and_not_offered() {
    let (plain, stop) = plain_phone("Old phone").await;
    let mut desk = Desk::new("Desk").await;
    desk.place.connect();
    let address = format!("127.0.0.1:{}", plain.port());
    assert_eq!(not_found(&mut desk, &address).await, Failure::NotEncrypted);
    desk.engine.search();
    let is_there = |state: &State| {
        let alone = Cause::Unencrypted {
            address: "127.0.0.1".to_string(),
            alone: true,
        };
        state.devices.is_empty()
            && matches!(&state.unencrypted[..], [one] if one.name == "Old phone")
            && cause(state) == Some(alone)
    };
    desk.until("it is still there after a search", is_there)
        .await;

    drop(stop);
    plain.wait_stopped().await;
    desk.engine.search();
    desk.until("it left", |state| cause(state) == Some(Cause::Nobody))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_without_encryption_that_called_stays_through_the_searches() {
    let (plain, _stop) = plain_phone("Old phone").await;
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Old phone", &desk);
    phone.register(ProtocolType::Http, plain.port()).await;
    let is_there =
        |state: &State| matches!(&state.unencrypted[..], [one] if one.name == "Old phone");
    desk.until("it is there", is_there).await;
    for _ in 0..3 {
        desk.engine.search();
        desk.until("a search", |state| {
            assert!(is_there(state), "it left the radar");
            state.search == Search::Calling
        })
        .await;
        desk.until("the end of it", |state| {
            assert!(is_there(state), "it left the radar");
            state.search == Search::Idle
        })
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_call_from_outside_the_local_network_proves_nothing() {
    let mut desk = Desk::new("Desk").await;
    // 127.0.0.1 is now a container, or the end of a VPN.
    desk.place.run_firewalld();
    desk.place.connect_to([192, 168, 1, 10].into(), 24);
    let before = desk.port();
    desk.engine.search();
    desk.until("on the network", |state| {
        state.firewall.is_some()
            && state.search == Search::Idle
            && matches!(state.reception, Reception::Open { port } if port != before)
    })
    .await;
    let caller = Phone::new("Container", &desk);
    let offer = tokio::spawn(async move { caller.offer(vec![file("1", "a.txt", 1)]).await });
    let request = desk.request().await;
    desk.engine.accept(request.id, Yes::default());
    offer.await.unwrap().unwrap();
    desk.until("it is known", |state| {
        assert!(!state.reached);
        matches!(&state.devices[..], [one] if one.kept
            && !one.near
            && one.links.iter().any(|link| link.called.is_some()))
    })
    .await;
    assert_eq!(desk.state.reached_before, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_late_answer_of_the_firewall_is_about_the_network_before() {
    let mut desk = Desk::with("Desk", |setup| {
        setup.patience.glance = Duration::from_millis(50);
    })
    .await;
    let late = Duration::from_millis(600);
    *desk.place.zone_late.lock().unwrap() = late;
    desk.place.run_firewalld();
    desk.place.connect();
    while !desk.place.zone_late.lock().unwrap().is_zero() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    desk.place.connect_to([192, 168, 1, 10].into(), 24);
    let is_right = |state: &State| {
        let help = state.firewall.as_ref();
        help.is_some_and(|help| help.open[0].contains("192.168.1.0/24"))
    };
    desk.until("the new network", is_right).await;
    tokio::time::sleep(late).await;
    // Anything that makes the engine say where it is.
    desk.engine.report();
    let _ = desk
        .event(|event| matches!(event, Event::Report(_)).then_some(()))
        .await;
    desk.until("still the new network", is_right).await;
}

/// A port that nobody has now.
fn free_port() -> u16 {
    let taken = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    taken.local_addr().unwrap().port()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_came_to_one_port_proves_nothing_of_another() {
    let ports = [free_port(), free_port()];
    let start = async |root, port| {
        let mut desk = Desk::at(root, "Desk", |setup| {
            setup.settings.port = port;
            // The network is there from the start.
            setup.patience.glance = Duration::from_millis(50);
        })
        .await;
        desk.place.run_firewalld();
        desk.place.connect();
        desk.until("on the network", |state| {
            state.firewall.is_some() && state.reception == Reception::Open { port }
        })
        .await;
        desk
    };
    let mut desk = start(tempfile::tempdir().unwrap(), ports[0]).await;
    let phone = ReceivingPhone::new("Phone", None).await;
    desk.meet(phone.handle.port()).await;
    let is_closed = |state: &State| cause(state) == Some(Cause::Firewall);
    desk.until("the firewall", is_closed).await;
    desk.engine.rules_copied();
    let caller = Phone::new("Laptop", &desk);
    let offer = tokio::spawn(async move { caller.offer(vec![file("1", "a.txt", 1)]).await });
    let request = desk.request().await;
    desk.engine.accept(request.id, Yes::default());
    let session = offer.await.unwrap().unwrap().unwrap();
    assert!(!session.id.is_empty());
    desk.until("it works", |state| {
        state.reached && cause(state).is_none() && !state.transfers.is_empty()
    })
    .await;
    let transfer = desk.state.transfers[0].id;
    desk.engine.cancel(transfer);

    let mut settings = desk.settings.clone();
    let rule = |port: u16| format!("port=\"{port}\" protocol=\"tcp\"");
    for (port, works) in [(ports[1], false), (ports[0], true), (ports[1], false)] {
        settings.port = port;
        desk.engine.configure(settings.clone());
        desk.until("the other port", |state| {
            state.reception == Reception::Open { port }
                && state.search == Search::Idle
                && state.reached == works
                && is_closed(state) != works
        })
        .await;
        let help = desk.state.firewall.clone().unwrap();
        assert!(help.open[0].contains(&rule(port)));
        // What was opened for the first port can still be closed.
        let undo = help.undo.join("\n");
        assert!(undo.contains(&rule(ports[0])), "{undo}");
    }

    // Another day: the port of that call was open, the other one may not be.
    let mut root = desk.stop();
    for (port, works) in [(ports[1], false), (ports[0], true)] {
        let mut desk = start(root, port).await;
        desk.meet(phone.handle.port()).await;
        desk.until("what is known of this port", |state| {
            state.search == Search::Idle
                && !state.reached
                && state.reached_before.is_some() == works
                && is_closed(state) != works
        })
        .await;
        let undo = desk.state.firewall.clone().unwrap().undo.join("\n");
        assert!(undo.contains(&rule(ports[0])), "{undo}");
        root = desk.stop();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_never_calls_back_points_at_the_firewall() {
    let mut desk = Desk::new("Desk").await;
    desk.place.connect();
    desk.place.run_firewalld();
    let phone = ReceivingPhone::new("Phone", None).await;
    desk.meet(phone.handle.port()).await;
    desk.engine.search();
    desk.until("the firewall", |state| {
        cause(state) == Some(Cause::Firewall)
    })
    .await;
    let help = desk.state.firewall.clone().unwrap();
    assert!(help.open[0].contains("source address=\"127.0.0.0/8\""));

    // Another device gets through.
    let caller = Phone::new("Laptop", &desk);
    let offer = tokio::spawn(async move { caller.offer(vec![file("1", "a.txt", 1)]).await });
    let request = desk.request().await;
    desk.until("it works", |state| state.reached && cause(state).is_none())
        .await;
    desk.engine.accept(request.id, Yes::default());
    offer.await.unwrap().unwrap();
    desk.until("it is known", |state| {
        state.devices.iter().any(|one| {
            one.name == "Laptop" && one.kept && one.links.iter().any(|link| link.called.is_some())
        })
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_typed_address_is_tied_to_its_certificate() {
    let mut desk = Desk::new("Desk").await;
    let phone = ReceivingPhone::new("Phone", None).await;
    let port = phone.handle.port();
    let peer = desk.meet(port).await;
    desk.engine.sit(peer.fingerprint.clone(), 4);
    desk.until("it has its place", |state| {
        state.devices.iter().any(|one| one.seat == Some(4))
    })
    .await;
    let root = desk.stop();

    // It stays, and it is not trusted for that.
    let mut desk = Desk::at(root, "Desk", |_| {}).await;
    desk.until("it is back", |state| {
        matches!(&state.devices[..], [one] if one.here
            && one.kept
            && one.seat == Some(4)
            && one.standing == Standing::Unknown)
    })
    .await;

    // Another device takes its address and its name.
    drop(phone.stop);
    phone.handle.wait_stopped().await;
    let _other = ReceivingPhone::on(port, "Phone", None).await;
    desk.engine.search();
    desk.until("it is another device", |state| {
        state.search == Search::Idle
            && matches!(&state.devices[..], [first, other] if !first.here
                && first.links[0].is_silent()
                && other.here
                && other.standing == Standing::Impostor { known_as: None })
    })
    .await;
    desk.engine.add_address(format!("127.0.0.1:{port}"));
    let standing = desk.event(|event| match event {
        Event::Added { standing, .. } => Some(standing.clone()),
        _ => None,
    });
    assert_eq!(standing.await, Standing::Impostor { known_as: None });
    desk.engine
        .send_text(peer.fingerprint.clone(), "hello".to_string());
    let sent = desk.finished().await;
    assert_eq!(sent.phase, Phase::Stopped(Failure::SomeoneElse));

    desk.engine.forget(peer.fingerprint);
    desk.until(
        "it is gone",
        |state| matches!(&state.devices[..], [other] if other.standing == Standing::Unknown),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_of_network_or_a_sleep_opens_everything_again() {
    let quick = |setup: &mut Setup| setup.patience.glance = Duration::from_millis(50);
    let mut desk = Desk::with("Desk", quick).await;
    let mut port = desk.port();
    // Any free port was asked for, so another one means that it was opened
    // again.
    let is_new = |state: &State, before: u16| matches!(state.reception, Reception::Open { port } if port != before);
    assert_eq!(cause(&desk.state), Some(Cause::NoNetwork));

    desk.place.connect();
    desk.until("the network is there", |state| {
        state.me.addresses == ["127.0.0.2"] && is_new(state, port)
    })
    .await;
    port = desk.port();

    desk.place.wakes.notify_one();
    desk.until("it woke up", |state| is_new(state, port)).await;
    let phone = ReceivingPhone::new("Phone", None).await;
    desk.meet(phone.handle.port()).await;

    desk.place.cards.lock().unwrap().clear();
    desk.until("the network is gone", |state| {
        cause(state) == Some(Cause::NoNetwork)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_search_that_meets_another_network_opens_the_port_again_too() {
    let slow = |setup: &mut Setup| setup.patience.glance = Duration::from_secs(600);
    let mut desk = Desk::with("Desk", slow).await;
    let before = desk.port();
    desk.place.connect();
    desk.engine.search();
    desk.until("another port", |state| {
        state.me.addresses == ["127.0.0.2"]
            && matches!(state.reception, Reception::Open { port } if port != before)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_report_never_says_who_or_where() {
    let mut desk = Desk::new("Secret desk").await;
    desk.place.connect();
    let phone = ReceivingPhone::new("Secret phone", None).await;
    let port = phone.handle.port();
    let peer = desk.meet(port).await;
    desk.engine.report();
    let text = desk
        .event(|event| match event {
            Event::Report(text) => Some(text.to_string()),
            _ => None,
        })
        .await;
    for secret in [
        "Secret",
        "127.0",
        "eth0",
        &port.to_string(),
        peer.fingerprint.code(),
        desk.fingerprint().code(),
    ] {
        assert!(!text.contains(secret), "{secret} is in\n{text}");
    }
    assert!(
        text.contains("phone, unknown, typed by hand, here"),
        "{text}"
    );
    assert!(text.contains("an address typed by hand: well"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn trust_and_identity_survive_a_restart() {
    let mut desk = Desk::new("Desk").await;
    let phone = ReceivingPhone::new("Phone", None).await;
    let peer = desk.meet(phone.handle.port()).await;
    desk.engine
        .set_accept(peer.fingerprint.clone(), Accept::Always);
    desk.regards(&peer.fingerprint, Standing::Known(Accept::Always))
        .await;
    // A second search finds it at its address without being told.
    desk.engine.search();
    desk.until("searching", |state| state.search == Search::Calling)
        .await;
    desk.until("found again", |state| {
        state.search == Search::Idle && state.devices[0].here
    })
    .await;
    let me = desk.fingerprint();
    let root = desk.stop();

    let mut desk = Desk::at(root, "Desk", |_| {}).await;
    assert_eq!(desk.fingerprint(), me);
    desk.until(
        "the phone is back by itself",
        |state| matches!(&state.devices[..], [one] if one.here && state.search == Search::Idle),
    )
    .await;
    drop(phone);
    // Without a word: the state never says that it searches.
    desk.engine.refresh();
    desk.until("the phone is away", |state| {
        matches!(&state.devices[..], [one] if !one.here
            && one.name == "Phone"
            && one.standing == Standing::Known(Accept::Always))
    })
    .await;

    desk.engine.send_text(peer.fingerprint, "hello".to_string());
    desk.waits(Wait::Away).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_port_that_is_taken_stops_receiving_only() {
    let taken = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let mut desk = Desk::with("Desk", |setup| {
        setup.settings.port = port;
        setup.patience.glance = Duration::from_millis(50);
    })
    .await;
    let Reception::PortTaken {
        port: said,
        free: Some(free),
    } = desk.state.reception
    else {
        panic!("{:?}", desk.state.reception);
    };
    assert_eq!(said, port);
    assert!((port + 1..=port + 20).contains(&free));
    let phone = ReceivingPhone::new("Phone", None).await;
    desk.meet(phone.handle.port()).await;

    // The same port as soon as it is free, or another one.
    drop(taken);
    desk.until("open", |state| state.reception == Reception::Open { port })
        .await;
    let mut settings = desk.settings.clone();
    settings.name = Some("New name".to_string());
    settings.port = 0;
    desk.engine.configure(settings);
    desk.until("the new name is out", |state| {
        state.me.name == "New name"
            && matches!(state.reception, Reception::Open { port: new } if new != port)
    })
    .await;
    let mut other = Desk::new("Other").await;
    assert_eq!(other.meet(desk.port()).await.name, "New name");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_identity_waits_for_the_user() {
    let desk = Desk::new("Desk").await;
    let me = desk.fingerprint();
    let root = desk.stop();
    let path = root.path().join("data/identity.json");
    fs::write(&path, "{").unwrap();

    let mut desk = Desk::at(root, "Desk", |_| {}).await;
    let damaged = Failure::IdentityDamaged { path: path.clone() };
    assert_eq!(desk.state.reception, Reception::NoIdentity(damaged.clone()));
    // What is given meanwhile is not lost, and what cannot be done is said.
    let photo = desk.make(&[("photo.jpg", b"photo")]);
    let gone = photo.with_file_name("gone");
    desk.engine.add(vec![photo.clone(), gone.clone()]);
    desk.until(
        "it is counted",
        |state| matches!(&state.parcel.items[..], [one] if one.path == photo && !one.counting),
    )
    .await;
    let not_added = desk.event(|event| match event {
        Event::NotAdded { path, .. } => Some(path.clone()),
        _ => None,
    });
    assert_eq!(not_added.await, gone);
    assert_eq!(not_found(&mut desk, "#24").await, damaged);
    desk.engine.renew_identity();
    desk.until("open, with the file", |state| {
        matches!(state.reception, Reception::Open { .. }) && state.parcel.items.len() == 1
    })
    .await;
    assert_ne!(desk.fingerprint(), me);
    assert_eq!(
        fs::read_to_string(path.with_extension("damaged")).unwrap(),
        "{"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a network card with an address that carries multicast"]
async fn devices_find_each_other() {
    let port = 45_317;
    let search = |setup: &mut Setup| {
        setup.computer = Arc::new(ThisComputer);
        setup.others_port = port;
        setup.patience.search = Duration::from_secs(1);
    };
    let mut ada = Desk::with("Ada", search).await;
    let mut bob = Desk::with("Bob", search).await;
    bob.until("Ada is there", |state| {
        state
            .devices
            .iter()
            .any(|one| one.name == "Ada" && one.here)
    })
    .await;
    ada.until("Bob is there, and called this computer", |state| {
        let mut devices = state.devices.iter();
        let bob = devices.find(|one| one.name == "Bob" && one.here);
        bob.is_some_and(|bob| bob.links.iter().any(|link| link.called.is_some()))
    })
    .await;
    // Both are on this computer, where no firewall stands between them.
    assert!(!ada.state.reached);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a network card with a private address"]
async fn the_addresses_of_the_network_are_tried_once_when_nobody_answers() {
    let phone = ReceivingPhone::new("Phone", None).await;
    let port = phone.handle.port();
    let mut desk = Desk::with("Desk", |setup| {
        setup.computer = Arc::new(ThisComputer);
        setup.others_port = port;
    })
    .await;
    desk.until("nobody", |state| {
        state.search == Search::Idle && state.devices.is_empty()
    })
    .await;
    // Nobody looks at the window: nothing more is tried.
    desk.engine.refresh();
    let started = Instant::now();
    desk.engine.watched(true);
    desk.until("trying", |state| state.search == Search::Neighbours(253))
        .await;
    desk.until("found", |state| {
        state.search == Search::Idle && !state.devices.is_empty()
    })
    .await;
    println!("253 addresses in {:?}", started.elapsed());
    assert_eq!(desk.state.knocked, 253);
    assert_eq!(desk.state.devices[0].name, "Phone");

    // Opening the window again does not try them again, F5 does.
    drop(phone);
    desk.engine.watched(false);
    desk.engine.watched(true);
    desk.until("searching", |state| state.search == Search::Calling)
        .await;
    desk.until("nobody, without another try", |state| {
        assert!(!matches!(state.search, Search::Neighbours(_)));
        state.search == Search::Idle && state.devices.iter().all(|one| !one.here)
    })
    .await;
    desk.engine.search();
    desk.until("trying again", |state| {
        matches!(state.search, Search::Neighbours(_))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a network card with a private address"]
async fn a_device_without_encryption_is_found_at_its_address() {
    let (plain, _stop) = plain_phone("Old phone").await;
    let port = plain.port();
    let mut desk = Desk::with("Desk", |setup| {
        setup.computer = Arc::new(ThisComputer);
        setup.others_port = port;
    })
    .await;
    desk.engine.watched(true);
    desk.until("found", |state| {
        matches!(cause(state), Some(Cause::Unencrypted { alone: true, .. }))
    })
    .await;
    assert_eq!(desk.state.unencrypted[0].name, "Old phone");
}

/// The network of the sandbox, which can be taken away.
fn on_the_private_network(desk: &Desk) {
    let mut cards = ThisComputer.cards();
    cards.retain(Card::is_home);
    assert!(!cards.is_empty(), "no private address");
    *desk.place.cards.lock().unwrap() = cards;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a network card with a private address"]
async fn a_network_that_comes_and_goes_is_tried_once() {
    let port = free_port();
    let mut desk = Desk::with("Desk", |setup| {
        setup.others_port = port;
        setup.patience.glance = Duration::from_millis(50);
    })
    .await;
    desk.engine.watched(true);
    on_the_private_network(&desk);
    desk.until("tried", |state| state.knocked == 253).await;
    desk.place.cards.lock().unwrap().clear();
    desk.until("the network is gone", |state| {
        state.me.addresses.is_empty() && state.knocked == 0
    })
    .await;
    let quiet = |state: &State| {
        assert!(!matches!(state.search, Search::Neighbours(_)), "again");
        state.search == Search::Idle && state.knocked == 253
    };
    on_the_private_network(&desk);
    desk.until("it is back", quiet).await;
    let before = desk.port();
    desk.place.wakes.notify_one();
    desk.until("it slept", |state| {
        quiet(state) && matches!(state.reception, Reception::Open { port } if port != before)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a network card with a private address"]
async fn a_new_phone_is_looked_for_beside_a_known_one_when_the_port_may_be_closed() {
    let known = ReceivingPhone::new("Known", None).await;
    let new = ReceivingPhone::new("New", None).await;
    let mut desk = Desk::with("Desk", |setup| setup.others_port = new.handle.port()).await;
    desk.place.run_firewalld();
    on_the_private_network(&desk);
    desk.engine
        .add_address(format!("192.168.77.1:{}", known.handle.port()));
    desk.until("the known one", |state| state.devices.len() == 1)
        .await;
    desk.engine.watched(true);
    desk.until("both", |state| {
        state.devices.iter().filter(|one| one.here).count() == 2
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a network card with an address that carries multicast"]
async fn a_device_without_encryption_that_was_heard_stays_through_a_quiet_look() {
    let (plain, _stop) = plain_phone("Old phone").await;
    let port = free_port();
    let mut desk = Desk::with("Desk", |setup| {
        setup.computer = Arc::new(ThisComputer);
        setup.others_port = port;
    })
    .await;
    desk.until("nobody", |state| state.search == Search::Idle)
        .await;
    let identity = localsend::crypto::cert::generate_self_signed().unwrap();
    let (_stop_calling, stopped) = oneshot::channel();
    let phone = discovery::start(
        DiscoveryConfig {
            group: DEFAULT_MULTICAST_GROUP,
            group_v6: None,
            port,
            interface_filter: InterfaceFilter {
                whitelist: None,
                blacklist: None,
            },
            device: MulticastDevice {
                alias: "Old phone".to_string(),
                version: "2.2".to_string(),
                device_model: None,
                device_type: None,
                fingerprint: "random".to_string(),
                port: plain.port(),
                protocol: ProtocolType::Http,
                download: false,
            },
            identity: discovery::DeviceIdentity {
                cert_pem: identity.certificate_pem,
                private_key_pem: identity.private_key_pem,
            },
            timeout: Duration::from_secs(1),
            event_tx: None,
        },
        stopped,
    )
    .await;
    phone.announce().await;
    desk.until("it is heard", |state| !state.unencrypted.is_empty())
        .await;
    // It says nothing any more, and nothing calls it but the quiet looks.
    phone.set_answer_announcements(false);
    for _ in 0..3 {
        desk.engine.refresh();
        let heard = timeout(
            Duration::from_secs(2),
            desk.until("it left", |state| state.unencrypted.is_empty()),
        );
        assert!(heard.await.is_err(), "it left the radar");
    }
}
