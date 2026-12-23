//! What goes well, and how a transfer is stopped.

use crate::desk::{Desk, ReceivingPhone, is_in, names_of, trusting};
use localsend::http::server::v2::PrepareUploadDecisionV2;
use std::collections::HashSet;
use std::fs;
use std::time::{Duration, SystemTime};
use tetrapod::engine::Yes;
use tetrapod::engine::state::{Count, Fate, Offer, Phase, Standing, Wait};
use tetrapod::engine::{Accept, Event, Failure, State};

#[tokio::test(flavor = "multi_thread")]
async fn files_and_folders_arrive_whole_with_their_dates() {
    let mut ada = Desk::new("Ada's desk").await;
    let mut bob = Desk::new("Bob's desk").await;
    let big: Vec<u8> = (0..3_000_000_u32).flat_map(u32::to_le_bytes).collect();
    let camera = ada.make(&[
        ("Camera/1.jpg", b"one"),
        ("Camera/trip/été 2.jpg", b"two"),
        ("Camera/trip/empty", b""),
    ]);
    let film = ada.make(&[("film.mkv", &big)]);
    let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000);
    let file = fs::File::options().write(true).open(&film).unwrap();
    file.set_modified(old).unwrap();

    let to = ada.meet(bob.port()).await;
    assert_eq!(to.name, "Bob's desk");
    ada.regards(&to.fingerprint, Standing::Unknown).await;
    ada.send(&to.fingerprint, vec![camera.clone(), film.clone()])
        .await;

    let request = bob.request().await;
    assert_eq!(request.from.name, "Ada's desk");
    assert_eq!(request.from.fingerprint, ada.fingerprint());
    assert_eq!(request.standing, Standing::Unknown);
    let names = names_of(&request);
    assert_eq!(
        names,
        [
            "Camera/1.jpg",
            "Camera/trip/empty",
            "Camera/trip/été 2.jpg",
            "film.mkv"
        ]
    );
    bob.engine.accept(request.id, Yes::default());

    let sent = ada.finished().await;
    assert_eq!(sent.phase, Phase::Done, "{sent:?}");
    let count = |all| Count {
        done: all,
        total: all,
    };
    assert_eq!((sent.files, sent.bytes), (count(4), count(12_000_006)));
    assert_eq!(sent.failures, []);
    let got = bob.finished().await;
    assert_eq!((got.files, got.bytes), (sent.files, sent.bytes));
    assert_eq!(got.phase, Phase::Done);
    let mut received = got.received;
    received.sort();
    assert_eq!(
        received,
        [
            bob.downloads().join("Camera"),
            bob.downloads().join("film.mkv")
        ]
    );

    assert_eq!(bob.received(), names, "and nothing hidden is left");
    let film = bob.downloads().join("film.mkv");
    assert!(fs::read(&film).unwrap() == big);
    assert_eq!(fs::metadata(&film).unwrap().modified().unwrap(), old);

    // Each has said yes to the other.
    let ask = Standing::Known(Accept::Ask);
    ada.regards(&bob.fingerprint(), ask.clone()).await;
    bob.regards(&ada.fingerprint(), ask.clone()).await;
    // The address that worked is the one the radar had: written once.
    let known = fs::read_to_string(ada.root.path().join("data/known.json")).unwrap();
    assert_eq!(known.matches("\"host\"").count(), 1, "{known}");

    // The same again: nobody is asked, and nothing travels.
    ada.send(&to.fingerprint, vec![camera]).await;
    let count = bob
        .event(|event| match event {
            Event::NothingNew { count, .. } => Some(*count),
            Event::Asked(_) => panic!("asked"),
            _ => None,
        })
        .await;
    assert_eq!(count, 3);
    let sent = ada.finished().await;
    assert_eq!((sent.phase, sent.files.done), (Phase::Done, 0));
    assert_eq!(bob.received().len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn many_small_files_and_the_same_name_twice() {
    let mut ada = Desk::new("Ada").await;
    let mut bob = Desk::new("Bob").await;
    let files: Vec<(String, Vec<u8>)> = (0..400)
        .map(|number| {
            (
                format!("many/{number}.txt"),
                number.to_string().into_bytes(),
            )
        })
        .collect();
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, content)| (name.as_str(), content.as_slice()))
        .collect();
    let many = ada.make(&files);
    let first = ada.make(&[("a/same.txt", b"first")]).join("same.txt");
    let second = ada.make(&[("b/same.txt", b"second")]).join("same.txt");

    let to = ada.meet(bob.port()).await.fingerprint;
    ada.send(&to, vec![many, first, second]).await;
    let request = bob.request().await;
    bob.engine.accept(request.id, Yes::default());
    assert_eq!(bob.finished().await.files.done, 402);

    for number in [0, 57, 399] {
        let path = bob.downloads().join(format!("many/{number}.txt"));
        assert_eq!(fs::read_to_string(path).unwrap(), number.to_string());
    }
    let read = |name| fs::read_to_string(bob.downloads().join(name)).unwrap();
    assert_eq!(read("same.txt"), "first");
    assert_eq!(read("same (1).txt"), "second");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_text_is_read_without_a_file_and_a_long_one_is_a_file() {
    let mut ada = Desk::new("Ada").await;
    let mut bob = Desk::new("Bob").await;
    let to = ada.meet(bob.port()).await.fingerprint;

    let text = "https://example.org/é\nsecond line";
    ada.engine.send_text(to.clone(), text.to_string());
    let request = bob.request().await;
    assert_eq!(request.offer, Offer::Text(text.into()));
    bob.engine.accept(request.id, trusting());
    let read = |event: &Event| match event {
        Event::Text { text, .. } => Some(text.to_string()),
        Event::Asked(_) => panic!("asked again"),
        _ => None,
    };
    assert_eq!(bob.event(read).await, text);
    let sent = ada.finished().await;
    assert_eq!((sent.phase, sent.title.as_str()), (Phase::Done, text));
    assert_eq!(bob.received(), [""; 0]);

    // Now accepted always.
    ada.engine.send_text(to.clone(), "again".to_string());
    assert_eq!(bob.event(read).await, "again");

    let long = "x".repeat(16 * 1024 + 1);
    ada.engine.send_text(to, long.clone());
    assert_eq!(bob.finished().await.phase, Phase::Done);
    let file = fs::read_to_string(bob.downloads().join("message.txt"));
    assert_eq!(file.unwrap(), long);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_leaves_nothing() {
    let mut ada = Desk::new("Ada").await;
    let mut bob = Desk::new("Bob").await;
    let to = ada.meet(bob.port()).await.fingerprint;
    let path = ada.make(&[("a.txt", b"a")]);
    ada.send(&to, vec![path]).await;
    let request = bob.request().await;
    bob.engine.refuse(request.id);

    assert_eq!(ada.finished().await.phase, Phase::Stopped(Failure::Refused));
    bob.until("the card is gone", |state| state.request.is_none())
        .await;
    assert_eq!(bob.state.transfers, []);
    assert_eq!(bob.received(), [""; 0]);
    bob.regards(&ada.fingerprint(), Standing::Unknown).await;

    // Taken off the list once it was read.
    ada.engine.dismiss(ada.state.transfers[0].id);
    ada.until("dismissed", |state| state.transfers.is_empty())
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn either_side_can_stop() {
    let mut ada = Desk::new("Ada").await;
    let mut bob = Desk::new("Bob").await;
    let to = ada.meet(bob.port()).await.fingerprint;
    // Holes read as zeros: big without filling the disk of the tests.
    let path = ada.root.path().join("big.iso");
    let size = 1_500_000_000;
    fs::File::create(&path).unwrap().set_len(size).unwrap();

    for stopped_by_sender in [true, false] {
        ada.send(&to, vec![path.clone()]).await;
        if stopped_by_sender {
            let request = bob.request().await;
            bob.engine.accept(request.id, Yes::default());
        } else {
            // It was accepted, and Bob has not changed his mind.
            bob.goes_on().await;
        }
        let moving = |state: &State| {
            state
                .transfers
                .last()
                .is_some_and(|last| last.phase == Phase::Moving && last.bytes.done > 0)
        };
        let (here, there) = if stopped_by_sender {
            ada.until("it moves", moving).await;
            ada.engine.cancel(ada.state.transfers.last().unwrap().id);
            (ada.finished().await, bob.finished().await)
        } else {
            bob.until("it moves", moving).await;
            bob.engine.cancel(bob.state.transfers.last().unwrap().id);
            (bob.finished().await, ada.finished().await)
        };
        assert_eq!(here.phase, Phase::Stopped(Failure::Cancelled));
        assert_eq!(there.phase, Phase::Stopped(Failure::CancelledByPeer));
        assert!(here.bytes.done < size && there.bytes.done < size);
        assert_eq!(bob.received(), [""; 0], "no half file");
    }

    // The way is free again.
    let small = ada.make(&[("a.txt", b"a")]);
    ada.send(&to, vec![small]).await;
    let request = bob.request().await;
    bob.engine.accept(request.id, Yes::default());
    assert_eq!(ada.finished().await.phase, Phase::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sender_gives_up_before_the_answer() {
    let mut ada = Desk::new("Ada").await;
    let mut bob = Desk::new("Bob").await;
    let to = ada.meet(bob.port()).await.fingerprint;
    ada.engine.send_text(to, "never mind".to_string());
    let request = bob.request().await;
    ada.until("asking", |state| is_in(state, &Phase::Asking))
        .await;
    ada.engine.cancel(ada.state.transfers[0].id);

    let gone = bob
        .event(|event| match event {
            Event::Withdrawn(peer) => Some(peer.name.clone()),
            _ => None,
        })
        .await;
    assert_eq!(gone, "Ada");
    // Too late to say yes.
    bob.engine.accept(request.id, trusting());
    bob.until("the card is gone", |state| state.request.is_none())
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pin_of_the_other_device_is_asked() {
    let mut ada = Desk::new("Ada").await;
    let mut phone = ReceivingPhone::new("Phone", Some("4071")).await;
    let to = ada.meet(phone.handle.port()).await.fingerprint;
    ada.engine.send_text(to.clone(), "hello".to_string());

    let pin = |left| {
        let wrong = left < 3;
        move |state: &State| is_in(state, &Phase::Pin { wrong, left })
    };
    ada.until("a PIN", pin(3)).await;
    let id = ada.state.transfers[0].id;
    ada.engine.pin(id, "0000".to_string());
    ada.until("another PIN", pin(2)).await;
    ada.engine.pin(id, "4071".to_string());
    let (files, answer) = phone.offer().await;
    assert_eq!(files[0].preview.as_deref(), Some("hello"));
    answer
        .send(PrepareUploadDecisionV2::Accept(HashSet::new()))
        .unwrap();
    assert_eq!(ada.finished().await.phase, Phase::Done);

    // Three wrong ones in a row are the last, since the phone counts them too.
    ada.engine.dismiss(id);
    ada.until("dismissed", |state| state.transfers.is_empty())
        .await;
    ada.engine.send_text(to, "hello".to_string());
    ada.until("a PIN", pin(3)).await;
    let id = ada.state.transfers[0].id;
    for left in [3, 2, 1] {
        ada.until("a PIN", pin(left)).await;
        ada.engine.pin(id, "0000".to_string());
    }
    let stopped = ada.finished().await;
    assert_eq!(stopped.phase, Phase::Stopped(Failure::WrongPin));

    // Even the right one is not heard before its application starts again.
    ada.engine.send_again(id);
    ada.waits(Wait::Blocked).await;
    let phone = phone.close().await;
    let mut phone = phone.open().await;
    let (_, answer) = phone.offer().await;
    answer
        .send(PrepareUploadDecisionV2::Accept(HashSet::new()))
        .unwrap();
    assert_eq!(ada.finished().await.phase, Phase::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_takes_a_part_of_the_files() {
    let mut ada = Desk::new("Ada").await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let to = ada.meet(phone.handle.port()).await.fingerprint;
    let folder = ada.make(&[("d/1.txt", b"1"), ("d/2.jpg", b"22")]);
    ada.send(&to, vec![folder]).await;

    let (files, answer) = phone.offer().await;
    let kinds: Vec<_> = files.iter().map(|file| file.file_type.as_str()).collect();
    assert_eq!(kinds, ["text/plain", "image/jpeg"]);
    assert!(files[0].metadata.as_ref().unwrap().accessed.is_none());
    let wanted = HashSet::from([files[1].id.clone()]);
    answer
        .send(PrepareUploadDecisionV2::Accept(wanted))
        .unwrap();
    let saved = ada.root.path().join("phone.jpg");
    let target = loop {
        use localsend::http::server::v2::ServerEventV2::FileUpload;
        if let FileUpload { target_tx, .. } = phone.events.recv().await.unwrap() {
            break target_tx;
        }
    };
    let (result_tx, _result) = tokio::sync::oneshot::channel();
    target
        .send(
            localsend::http::server::common::save::FileUploadTarget::Path {
                path: saved.clone(),
                result_tx,
                progress_tx: None,
            },
        )
        .unwrap();

    let sent = ada.finished().await;
    assert_eq!(sent.phase, Phase::Done);
    assert_eq!(sent.files, Count { done: 1, total: 2 });
    assert_eq!(sent.bytes, Count { done: 2, total: 2 });
    assert_eq!((sent.left_there(), sent.is_whole()), (1, false));
    assert_eq!(fs::read(saved).unwrap(), b"22");
    assert_eq!(ada.state.parcel.fate, Fate::Ready, "a file stayed here");

    // None of them.
    let path = ada.make(&[("a.txt", b"a")]);
    ada.send(&to, vec![path]).await;
    let (_, answer) = phone.offer().await;
    answer
        .send(PrepareUploadDecisionV2::Accept(HashSet::new()))
        .unwrap();
    let sent = ada.finished().await;
    assert_eq!((sent.phase.clone(), sent.left_there()), (Phase::Done, 1));
    assert_eq!(sent.failures, []);
    assert_eq!(ada.state.parcel.fate, Fate::Ready);

    // The user can offer it again all the same.
    ada.engine.send_again(sent.id);
    let (files, answer) = phone.offer().await;
    assert_eq!(files[0].file_name, "a.txt");
    answer.send(PrepareUploadDecisionV2::Decline).unwrap();
    let refused = ada.finished().await;
    assert_eq!(refused.phase, Phase::Stopped(Failure::Refused));
}

#[tokio::test(flavor = "multi_thread")]
async fn sending_again_sends_the_same_files_whatever_is_ready_now() {
    let mut ada = Desk::new("Ada").await;
    let mut bob = Desk::new("Bob").await;
    let to = ada.meet(bob.port()).await.fingerprint;
    let photo = ada.make(&[("photo.jpg", b"photo")]);
    ada.send(&to, vec![photo]).await;
    let request = bob.request().await;
    bob.engine.refuse(request.id);
    let refused = ada.finished().await;

    // The list now holds something for someone else.
    let payslip = ada.make(&[("payslip.pdf", b"secret")]);
    ada.engine.clear();
    ada.engine.add(vec![payslip.clone()]);
    ada.engine.send_again(refused.id);
    let request = bob.request().await;
    assert_eq!(names_of(&request), ["photo.jpg"]);
    bob.engine.accept(request.id, Yes::default());
    let sent = ada.finished().await;
    assert_eq!((sent.id, sent.phase), (refused.id, Phase::Done));
    assert_eq!(ada.state.parcel.fate, Fate::Ready, "the payslip is here");
    assert_eq!(ada.state.parcel.items[0].path, payslip);

    // What arrived is marked, and the next file begins another parcel.
    ada.engine.send(to);
    let request = bob.request().await;
    bob.engine.accept(request.id, Yes::default());
    ada.until("sent", |state| state.parcel.fate == Fate::Sent)
        .await;
    let next = ada.make(&[("next.txt", b"next")]);
    ada.engine.add(vec![next.clone()]);
    ada.until("another parcel", |state| state.parcel.fate == Fate::Ready)
        .await;
    assert_eq!(ada.state.parcel.items.len(), 1);
    assert_eq!(ada.state.parcel.items[0].path, next);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_vanished_is_named_and_the_rest_goes() {
    let mut ada = Desk::new("Ada").await;
    let mut bob = Desk::new("Bob").await;
    let to = ada.meet(bob.port()).await.fingerprint;
    let gone = ada.make(&[("gone.txt", b"gone")]);
    let grows = ada.make(&[("grows.log", b"before")]);
    let stays = ada.make(&[("stays.txt", b"stays")]);
    ada.engine.add(vec![gone.clone(), grows.clone(), stays]);
    ada.until("counted", |state| {
        state.parcel.items.len() == 3 && !state.parcel.is_counting()
    })
    .await;
    fs::remove_file(gone).unwrap();
    ada.engine.send(to);

    let request = bob.request().await;
    assert_eq!(names_of(&request), ["grows.log", "stays.txt"]);
    // Between the offer and the yes of the other user.
    fs::write(grows, "after, and longer").unwrap();
    bob.engine.accept(request.id, Yes::default());

    let mut sent = ada.finished().await;
    assert_eq!(sent.phase, Phase::Done);
    assert_eq!(sent.files, Count { done: 1, total: 3 });
    sent.failures.sort_by(|a, b| a.name.cmp(&b.name));
    let failures: Vec<_> = sent
        .failures
        .iter()
        .map(|file| (file.name.as_str(), file.why.clone()))
        .collect();
    assert_eq!(
        failures,
        [
            ("gone.txt", Failure::Vanished),
            ("grows.log", Failure::Changed)
        ]
    );
    let got = bob.finished().await;
    assert_eq!(
        (got.phase, got.files.done, got.failures.len()),
        (Phase::Done, 1, 1)
    );
    assert_eq!(bob.received(), ["stays.txt"]);
}
