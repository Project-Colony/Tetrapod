//! Finding devices, and what the state says when something is in the way.

use crate::desk::{Desk, ReceivingPhone};
use std::fs;
use std::time::Duration;
use tetrapod::engine::state::{Kind, Reception, Search, Standing};
use tetrapod::engine::{Accept, Event, Failure};

async fn not_found(desk: &mut Desk, typed: &str) -> Failure {
    desk.engine.add_address(typed.to_string());
    desk.event(|event| match event {
        Event::NotFound { why, .. } => Some(why.clone()),
        Event::Added(peer) => panic!("found {peer:?}"),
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
            && one.addresses == [format!("127.0.0.1:{port}")])
    })
    .await;

    let own = format!("127.0.0.1:{}", desk.port());
    assert_eq!(not_found(&mut desk, &own).await, Failure::Itself);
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
async fn a_device_without_encryption_is_said_and_not_offered() {
    use localsend::http::server::{ServerConfigV2, start_with_port};
    let (event_tx, _events) = tokio::sync::mpsc::channel(8);
    let (_stop, stopped) = tokio::sync::oneshot::channel();
    let info = localsend::http::state::ClientInfo {
        alias: "Phone".to_string(),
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
    )
    .await
    .unwrap();
    let mut desk = Desk::new("Desk").await;
    let address = format!("127.0.0.1:{}", plain.port());
    assert_eq!(not_found(&mut desk, &address).await, Failure::NotEncrypted);
    assert_eq!(desk.state.devices, []);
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
    let sent = desk.finished().await;
    assert_eq!(
        sent.phase,
        tetrapod::engine::state::Phase::Stopped(Failure::Unreachable)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_port_that_is_taken_stops_receiving_only() {
    let taken = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let mut desk = Desk::with("Desk", |setup| setup.settings.port = port).await;
    assert_eq!(desk.state.reception, Reception::PortTaken { port });
    let phone = ReceivingPhone::new("Phone", None).await;
    desk.meet(phone.handle.port()).await;

    // Another port, or the same once it is free.
    drop(taken);
    desk.engine.configure(desk.settings.clone());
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
    let search = |setup: &mut tetrapod::engine::Setup| {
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
    ada.until("Bob is there, and reached this computer", |state| {
        state.reached
            && state
                .devices
                .iter()
                .any(|one| one.name == "Bob" && one.here)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a network card with a private address"]
async fn the_neighbours_are_found_without_multicast() {
    let phone = ReceivingPhone::new("Phone", None).await;
    let port = phone.handle.port();
    let mut desk = Desk::with("Desk", |setup| setup.others_port = port).await;
    desk.until("nobody", |state| {
        state.search == Search::Idle && state.devices.is_empty()
    })
    .await;
    desk.engine.search_neighbours();
    desk.until("found", |state| {
        state.search == Search::Neighbours && !state.devices.is_empty()
    })
    .await;
    desk.until("over", |state| state.search == Search::Idle)
        .await;
    assert_eq!(desk.state.devices[0].name, "Phone");
}
