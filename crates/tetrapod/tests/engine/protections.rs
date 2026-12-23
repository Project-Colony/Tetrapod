//! Senders that are wrong, hostile or gone.

use crate::desk::{Desk, Phone, ReceivingPhone, file, names_of, trusting};
use bytes::Bytes;
use futures_util::StreamExt;
use localsend::reqwest::Body;
use std::fs;
use std::io;
use std::time::Duration;
use tetrapod::engine::Yes;
use tetrapod::engine::state::{Phase, Standing};
use tetrapod::engine::{Accept, Door, Event, Failure, MOST_FILES};

/// A body that never ends.
fn stalled(start: &'static [u8]) -> Body {
    let start = futures_util::stream::iter([Ok::<_, io::Error>(Bytes::from_static(start))]);
    Body::wrap_stream(start.chain(futures_util::stream::pending()))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_silent_sender_does_not_keep_the_place() {
    let mut desk = Desk::with("Desk", |setup| {
        setup.patience.silence = Duration::from_secs(1);
    })
    .await;
    let phone = Phone::new("Phone", &desk);
    let offer = phone.offer(vec![file("1", "a.bin", 10), file("2", "b.bin", 3)]);
    let accept = async {
        let request = desk.request().await;
        desk.engine.accept(request.id, Yes::default());
    };
    let (session, ()) = tokio::join!(offer, accept);
    let session = session.unwrap().unwrap();
    phone.upload(&session, "2", "abc").await.unwrap();
    tokio::select! {
        result = phone.upload(&session, "1", stalled(b"half")) => assert!(result.is_err()),
        over = desk.finished() => {
            assert_eq!(over.phase, Phase::Stopped(Failure::Silent));
            assert_eq!(over.files.done, 1);
            assert_eq!(over.received, [desk.downloads().join("b.bin")]);
        }
    }
    assert_eq!(
        desk.received(),
        ["b.bin"],
        "the whole file stays, not the half"
    );

    let other = Phone::new("Other", &desk);
    let offer = other.offer(vec![file("1", "c.bin", 1)]);
    let refuse = async {
        let request = desk.request().await;
        desk.engine.refuse(request.id);
    };
    assert_eq!(
        tokio::join!(offer, refuse).0.unwrap_err(),
        403,
        "asked again"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_nobody_answers_ends() {
    let mut desk = Desk::with("Desk", |setup| {
        setup.patience.user = Duration::from_millis(500);
    })
    .await;
    let phone = Phone::new("Phone", &desk);
    let answer = phone.offer(vec![file("1", "a", 1)]).await;
    assert_eq!(answer.unwrap_err(), 403);
    let missed = desk
        .event(|event| match event {
            Event::Missed(request) => Some(request.from.name.clone()),
            _ => None,
        })
        .await;
    assert_eq!(missed, "Phone");
}

#[tokio::test(flavor = "multi_thread")]
async fn hostile_names_stay_in_the_folder_and_off_the_screen() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Ada\u{1b}[2J\u{202E}\nfake", &desk);
    let names = [
        "../../.bashrc",
        "/etc/passwd",
        r"C:\Windows\x",
        "$(touch x).png",
        "photo\u{202E}gnp.exe",
        "a.txt",
        "../a.txt",
        "",
        "-rf",
        "new\nline",
    ];
    let long = "n".repeat(300);
    let files: Vec<_> = names
        .into_iter()
        .chain([long.as_str()])
        .enumerate()
        .map(|(id, name)| file(&id.to_string(), name, 1))
        .collect();
    let ids: Vec<String> = files.iter().map(|file| file.id.clone()).collect();

    let accept = async {
        let request = desk.request().await;
        desk.engine.accept(request.id, Yes::default());
        request
    };
    let (session, request) = tokio::join!(phone.offer(files), accept);
    assert_eq!(request.from.name, "Ada[2J fake");
    let shown = names_of(&request);
    assert!(shown.contains(&"photognp.exe".to_string()));
    assert!(
        !shown
            .iter()
            .any(|name| name.contains(['\n', '\u{202E}', '\\'])
                || name.contains("..")
                || name.starts_with(['/', '-']))
    );

    let session = session.unwrap().unwrap();
    let uploads = ids.iter().map(|id| phone.upload(&session, id, "x"));
    for result in futures_util::future::join_all(uploads).await {
        result.unwrap();
    }
    let got = desk.finished().await;
    assert_eq!((got.phase, got.files.done), (Phase::Done, 11));
    assert_eq!(
        desk.received(),
        [
            "$(touch x).png",
            ".bashrc",
            "Windows/x",
            "_rf",
            "a (1).txt",
            "a.txt",
            "etc/passwd",
            "newline",
            &"n".repeat(255),
            "photognp.exe",
            "untitled",
        ]
    );
    assert!(!desk.root.path().join(".bashrc").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn lies_about_the_size_are_caught() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);

    // More than a number can hold, and more files than allowed: no question.
    let absurd = vec![file("1", "a", u64::MAX), file("2", "b", 2)];
    assert_eq!(phone.offer(absurd).await.unwrap_err(), 403);
    let many = (0..=MOST_FILES).map(|id| file(&id.to_string(), "a", 0));
    assert_eq!(phone.offer(many.collect()).await.unwrap_err(), 403);
    for why in [Failure::ImpossibleSize, Failure::TooManyFiles] {
        let refused = desk
            .event(|event| match event {
                Event::TurnedAway { why, .. } => Some(why.clone()),
                Event::Asked(_) => panic!("asked"),
                _ => None,
            })
            .await;
        assert_eq!(refused, why);
    }

    let files = vec![
        file("1", "long", 3),
        file("2", "short", 3),
        file("3", "good", 3),
    ];
    let accept = async {
        let request = desk.request().await;
        desk.engine.accept(request.id, Yes::default());
    };
    let (session, ()) = tokio::join!(phone.offer(files), accept);
    let session = session.unwrap().unwrap();
    assert!(phone.upload(&session, "1", "four").await.is_err());
    assert_eq!(phone.upload(&session, "2", "ab").await.unwrap_err(), 500);
    phone.upload(&session, "3", "abc").await.unwrap();

    let got = desk.finished().await;
    let failures: Vec<_> = got
        .failures
        .iter()
        .map(|file| (file.name.as_str(), file.why.clone()))
        .collect();
    assert_eq!(
        failures,
        [("long", Failure::Damaged), ("short", Failure::Cut)]
    );
    assert_eq!(desk.received(), ["good"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_disk_without_room_keeps_the_question_open() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    let huge = vec![file("1", "huge", u64::MAX / 2)];
    let decide = async {
        let request = desk.request().await;
        desk.engine.accept(request.id, trusting());
        desk.until("no room", |state| {
            let problem = state.request.as_ref().and_then(|one| one.problem.clone());
            matches!(problem, Some(Failure::NoRoom { .. }))
        })
        .await;
        // On a disk that was unplugged.
        let gone = desk.root.path().join("gone");
        desk.engine.put_request_in(request.id, gone);
        desk.engine.accept(request.id, trusting());
        desk.until("still a problem", |state| {
            state
                .request
                .as_ref()
                .is_some_and(|one| one.problem.is_some())
        })
        .await;
        desk.regards(&request.from.fingerprint, Standing::Unknown)
            .await;
        desk.engine.refuse(request.id);
    };
    let (answer, ()) = tokio::join!(phone.offer(huge), decide);
    assert_eq!(answer.unwrap_err(), 403);
    assert_eq!(desk.received(), [""; 0]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_checksum_that_does_not_match_can_be_tried_again() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    let mut offered = file("1", "a.bin", 5);
    offered.sha256 = Some(localsend::crypto::hash::sha256_hex(b"right"));
    let accept = async {
        let request = desk.request().await;
        desk.engine.accept(request.id, Yes::default());
    };
    let (session, ()) = tokio::join!(phone.offer(vec![offered]), accept);
    let session = session.unwrap().unwrap();
    assert_eq!(phone.upload(&session, "1", "wrong").await.unwrap_err(), 422);
    assert!(!desk.received().contains(&"a.bin".to_string()));
    phone.upload(&session, "1", "right").await.unwrap();

    let got = desk.finished().await;
    assert_eq!((got.phase, got.files.done), (Phase::Done, 1));
    assert_eq!(got.failures, []);
    assert_eq!(fs::read(desk.downloads().join("a.bin")).unwrap(), b"right");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_name_of_a_known_device_opens_nothing() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Ada's phone", &desk);
    let hello = || {
        let mut text = file("1", "message.txt", 5);
        text.file_type = "text/plain".to_string();
        text.preview = Some("hello".to_string());
        vec![text]
    };
    let always = async {
        let request = desk.request().await;
        assert_eq!(request.standing, Standing::Unknown);
        desk.engine.accept(request.id, trusting());
    };
    assert_eq!(tokio::join!(phone.offer(hello()), always).0, Ok(None));
    assert_eq!(phone.offer(hello()).await, Ok(None), "without a question");

    let thief = Phone::new("ADA’s phone ", &desk);
    let decide = async {
        let request = desk.request().await;
        assert_eq!(request.standing, Standing::Impostor { known_as: None });
        assert_eq!(request.from.fingerprint, thief.fingerprint());
        // Even a wrong click does not make it trusted.
        desk.engine.accept(request.id, trusting());
    };
    assert_eq!(tokio::join!(thief.offer(hello()), decide).0, Ok(None));
    let again = async {
        let request = desk.request().await;
        assert_eq!(request.standing, Standing::Impostor { known_as: None });
        desk.engine.refuse(request.id);
    };
    assert_eq!(tokio::join!(thief.offer(hello()), again).0, Err(403));
    let known = Standing::Known(Accept::Always);
    desk.regards(&phone.fingerprint(), known).await;

    // Its certificate does not allow it to claim the one of the phone.
    let mut liar = Phone::new("Ada's phone", &desk);
    liar.claim(&phone);
    assert_eq!(liar.offer(hello()).await, Err(403));

    desk.engine.forget(phone.fingerprint());
    // The next offer goes another way, and could overtake this order.
    desk.regards(&phone.fingerprint(), Standing::Unknown).await;
    let asked = async {
        let request = desk.request().await;
        assert_eq!(request.standing, Standing::Unknown);
        desk.engine.refuse(request.id);
    };
    assert_eq!(tokio::join!(phone.offer(hello()), asked).0, Err(403));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_known_device_that_takes_the_name_of_another_is_announced() {
    let mut desk = Desk::new("Desk").await;
    let mine = Phone::new("My phone", &desk);
    let mut tom = Phone::new("Tom", &desk);
    for phone in [&mine, &tom] {
        let accept = async {
            let request = desk.request().await;
            assert_eq!(request.standing, Standing::Unknown);
            desk.engine.accept(request.id, Yes::default());
        };
        let (session, ()) = tokio::join!(phone.offer(vec![file("1", "a", 1)]), accept);
        let session = session.unwrap().unwrap();
        phone.upload(&session, "1", "x").await.unwrap();
        desk.finished().await;
    }
    // Not even one that enters without a question keeps that right.
    desk.engine.set_accept(tom.fingerprint(), Accept::Always);
    desk.regards(&tom.fingerprint(), Standing::Known(Accept::Always))
        .await;

    tom.rename("My phone");
    let known_as = Some("Tom".to_string());
    // Twice: seeing it once must not make its new name the usual one.
    for _ in 0..2 {
        let refuse = async {
            let request = desk.request().await;
            let known_as = known_as.clone();
            assert_eq!(request.standing, Standing::Impostor { known_as });
            desk.engine.refuse(request.id);
        };
        let offer = tom.offer(vec![file("1", "b", 1)]);
        assert_eq!(tokio::join!(offer, refuse).0, Err(403));
    }
    desk.regards(&tom.fingerprint(), Standing::Impostor { known_as })
        .await;
    desk.regards(&mine.fingerprint(), Standing::Known(Accept::Ask))
        .await;

    // The user says that it is fine.
    desk.engine.set_accept(tom.fingerprint(), Accept::Ask);
    desk.regards(&tom.fingerprint(), Standing::Known(Accept::Ask))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_sent_to_a_device_that_took_the_address() {
    let mut desk = Desk::new("Desk").await;
    let phone = ReceivingPhone::new("Phone", None).await;
    let port = phone.handle.port();
    let to = desk.meet(port).await.fingerprint;
    drop(phone);
    // Another device, on the same address and with the same name.
    let mut thief = loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if std::net::TcpListener::bind(("0.0.0.0", port)).is_ok() {
            break ReceivingPhone::on(port, "Phone", None).await;
        }
    };
    desk.engine.send_text(to, "secret".to_string());
    assert_eq!(
        desk.finished().await.phase,
        Phase::Stopped(Failure::SomeoneElse)
    );
    let heard = tokio::time::timeout(Duration::from_millis(300), thief.offer()).await;
    assert!(heard.is_err(), "it heard the offer");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_door_and_the_limit() {
    let mut desk = Desk::with("Desk", |setup| {
        setup.settings.door = Door::Known;
        setup.settings.limit = 10;
    })
    .await;
    let phone = Phone::new("Phone", &desk);
    assert_eq!(phone.offer(vec![file("1", "a", 1)]).await, Err(403));

    // The device was seen while it knocked, so it can be let in.
    desk.until("it is on the radar", |state| !state.devices.is_empty())
        .await;
    desk.engine.set_accept(phone.fingerprint(), Accept::Always);
    desk.regards(&phone.fingerprint(), Standing::Known(Accept::Always))
        .await;
    let session = phone.offer(vec![file("1", "a", 1)]).await.unwrap().unwrap();
    phone.upload(&session, "1", "a").await.unwrap();
    let alone = desk
        .event(|event| match event {
            Event::AcceptedAlone { transfer, .. } => Some(transfer.title.clone()),
            Event::Asked(_) => panic!("asked"),
            _ => None,
        })
        .await;
    assert_eq!(alone, "a");
    desk.finished().await;

    let refuse = async {
        let request = desk.request().await;
        desk.engine.refuse(request.id);
    };
    let over = phone.offer(vec![file("1", "b", 11)]);
    assert_eq!(
        tokio::join!(over, refuse).0,
        Err(403),
        "asked: over the limit"
    );

    let mut settings = desk.settings.clone();
    settings.door = Door::Nobody;
    desk.engine.configure(settings);
    desk.engine.clear();
    // The order of the settings is only known to be read once a later one is.
    desk.engine.forget(phone.fingerprint());
    desk.regards(&phone.fingerprint(), Standing::Unknown).await;
    desk.engine.set_accept(phone.fingerprint(), Accept::Always);
    desk.regards(&phone.fingerprint(), Standing::Known(Accept::Always))
        .await;
    assert_eq!(phone.offer(vec![file("1", "a", 1)]).await, Err(403));
    assert_eq!(desk.received(), ["a"]);
}

/// `TETRAPOD_SMALL_DISK` names a folder on a disk of 1.2 GB or a little more, which the
/// test fills up during the transfer.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a small disk, see TETRAPOD_SMALL_DISK"]
async fn a_disk_that_fills_up_ends_the_transfer() {
    let disk = std::path::PathBuf::from(std::env::var_os("TETRAPOD_SMALL_DISK").unwrap());
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    let size = 80_000_000;
    let files = vec![file("1", "small", 3), file("2", "big", size)];
    let accept = async {
        let request = desk.request().await;
        desk.engine.put_request_in(request.id, disk.clone());
        desk.engine.accept(request.id, Yes::default());
    };
    let (session, ()) = tokio::join!(phone.offer(files), accept);
    let session = session.unwrap().unwrap();
    phone.upload(&session, "1", "abc").await.unwrap();
    // Something else fills the disk meanwhile.
    let ballast = fs::File::create(disk.join("ballast")).unwrap();
    let free = fs4::available_space(&disk).unwrap();
    fs4::FileExt::allocate(&ballast, free - 30_000_000).unwrap();
    let zeros =
        futures_util::stream::repeat_with(|| Ok::<_, io::Error>(Bytes::from(vec![0; 1 << 20])))
            .take(size as usize >> 20);
    assert!(
        phone
            .upload(&session, "2", Body::wrap_stream(zeros))
            .await
            .is_err()
    );

    let over = desk.finished().await;
    let Phase::Stopped(Failure::NoRoom { needed, .. }) = over.phase else {
        panic!("{over:?}")
    };
    assert_eq!(needed, size, "the one that did not fit");
    assert_eq!(over.received, [disk.join("small")]);
    let mut left: Vec<_> = fs::read_dir(&disk)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["ballast", "small"], "no half file");
}
