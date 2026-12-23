//! Parcels that wait: a device that is away, busy, or cut in the middle.

use crate::desk::{Cable, Desk, Phone, ReceivingPhone, file, is_in, names_of};
use localsend::http::server::v2::PrepareUploadDecisionV2;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tempfile::tempdir;
use tetrapod::engine::state::{Fate, Phase, Standing, Wait};
use tetrapod::engine::{Accept, Event, Failure, State};
use tokio::sync::oneshot;
use tokio::time::timeout;

/// 300 files of 20 KB, each different.
fn camera(desk: &Desk) -> std::path::PathBuf {
    let files: Vec<(String, Vec<u8>)> = (0..300)
        .map(|number: u32| {
            let content = number.to_le_bytes().repeat(5_000);
            (format!("Camera/{number:03}.jpg"), content)
        })
        .collect();
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, content)| (name.as_str(), content.as_slice()))
        .collect();
    desk.make(&files)
}

/// Each file of `folder` by the end of its path, with its SHA-256, and how many
/// there are.
fn sums(folder: &Path, names: &[String]) -> (BTreeMap<String, String>, usize) {
    let sums = names.iter().map(|name| {
        let content = fs::read(folder.join(name)).unwrap();
        let end = name.rsplit('/').next().unwrap().to_string();
        (end, localsend::crypto::hash::sha256_hex(&content))
    });
    (sums.collect(), names.len())
}

/// Nothing may arrive twice, except a file whose answer was lost in the cut:
/// four travel at once.
fn has_all(desk: &Desk, camera: &Path) {
    let names: Vec<String> = (0..300).map(|number| format!("{number:03}.jpg")).collect();
    let (sent, _) = sums(camera, &names);
    let (received, count) = sums(&desk.downloads(), &desk.received());
    assert_eq!(received, sent);
    assert!((300..=304).contains(&count), "{count} files");
}

/// Waits until `part` of the files have arrived, then cuts.
async fn cut_at(desk: &mut Desk, cable: &Cable, part: f64) {
    desk.until("a part has arrived", |state| {
        let last = state.transfers.last();
        last.is_some_and(|last| last.files.done as f64 >= part * 300.0)
    })
    .await;
    cable.cut();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_that_was_cut_leaves_again_without_what_arrived() {
    let mut ada = Desk::behind_a_firewall(tempdir().unwrap(), "Ada").await;
    let mut bob = Desk::new("Bob").await;
    let cable = Cable::to(bob.port()).await;
    let camera = camera(&ada);
    let to = ada.meet(cable.port).await.fingerprint;
    ada.send(&to, vec![camera.clone()]).await;
    let request = bob.request().await;
    bob.engine.accept(request.id, false, None);
    cut_at(&mut ada, &cable, 0.4).await;
    ada.waits(Wait::Cut).await;
    let cut = ada.state.transfers[0].clone();
    assert!((120..300).contains(&cut.files.done), "{cut:?}");
    assert!((0.35..0.99).contains(&cut.part_done()), "the ring keeps it");
    // It said yes: what is left may wait for it.
    ada.regards(&to, Standing::Known(Accept::Ask)).await;

    cable.mend();
    let request = bob.request().await;
    let names = names_of(&request);
    assert_eq!(names.len() as u64, 300 - cut.files.done);
    bob.engine.accept(request.id, false, None);
    let sent = ada.finished().await;
    assert_eq!((sent.id, &sent.phase), (cut.id, &Phase::Done));
    assert_eq!((sent.files.done, sent.is_whole()), (300, true));
    assert_eq!(sent.bytes.done, sent.bytes.total);
    bob.until("nothing is left", |state| {
        state.transfers.iter().all(|one| one.is_over())
    })
    .await;
    has_all(&bob, &camera);
    ada.until("sent", |state| state.parcel.fate == Fate::Sent)
        .await;
    let outbox = ada.root.path().join("data/outbox");
    assert_eq!(fs::read_dir(outbox).unwrap().count(), 0);
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_killed_goes_on_where_it_was() {
    let mut ada = Desk::behind_a_firewall(tempdir().unwrap(), "Ada").await;
    let mut bob = Desk::new("Bob").await;
    let cable = Cable::to(bob.port()).await;
    let camera = camera(&ada);
    let to = ada.meet(cable.port).await.fingerprint;
    ada.send(&to, vec![camera.clone()]).await;
    let request = bob.request().await;
    bob.engine.accept(request.id, false, None);
    cut_at(&mut ada, &cable, 0.5).await;
    ada.waits(Wait::Cut).await;
    let done = ada.state.transfers[0].files.done;

    // What a power cut leaves: the disk as it was, and no goodbye.
    let other = tempdir().unwrap();
    copy_folder(&ada.root.path().join("data"), &other.path().join("data"));
    let home = ada.stop();
    let mut ada = Desk::behind_a_firewall(other, "Ada").await;
    ada.waits(Wait::Cut).await;
    let found = ada.state.transfers[0].clone();
    assert_eq!((found.files.done, found.files.total), (done, 300));
    assert_eq!(found.title, "Camera/000.jpg");
    assert!(found.kept_until.is_some());

    cable.mend();
    let request = bob.request().await;
    assert_eq!(names_of(&request).len() as u64, 300 - done);
    bob.engine.accept(request.id, false, None);
    assert!(ada.finished().await.is_whole());
    bob.until("nothing is left", |state| {
        state.transfers.iter().all(|one| one.is_over())
    })
    .await;
    has_all(&bob, &camera);
    drop(home);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_closed_goes_on_the_next_time() {
    let mut ada = Desk::new("Ada").await;
    let mut bob = Desk::new("Bob").await;
    let to = ada.meet(bob.port()).await.fingerprint;
    let path = ada.make(&[("a.txt", b"a")]);
    ada.send(&to, vec![path]).await;
    bob.request().await;
    ada.until("asking", |state| is_in(state, &Phase::Asking))
        .await;
    // A new number for the next one, whatever waits.
    let first = ada.state.transfers[0].id;
    // It never said yes, so it is known only because the user says so.
    ada.engine.set_accept(to.clone(), Accept::Ask);
    ada.regards(&to, Standing::Known(Accept::Ask)).await;
    let root = ada.stop();
    bob.until("the question is gone", |state| state.request.is_none())
        .await;

    let mut ada = Desk::at(root, "Ada", |_| {}).await;
    let request = bob.request().await;
    assert_eq!(names_of(&request), ["a.txt"]);
    ada.engine.send_text(to, "hello".to_string());
    ada.until("two transfers", |state| state.transfers.len() == 2)
        .await;
    assert_eq!(ada.state.transfers[0].id, first);
    assert!(ada.state.transfers[1].id > first);
    assert!(
        is_in(&ada.state, &Phase::Waiting(Wait::Turn)),
        "one at a time"
    );
    bob.engine.accept(request.id, false, None);
    assert_eq!(ada.finished().await.phase, Phase::Done);
    let request = bob.request().await;
    bob.engine.accept(request.id, false, None);
    assert_eq!(ada.finished().await.phase, Phase::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_going_to_a_stranger_does_not_wait_for_it_after_a_restart() {
    let mut ada = Desk::new("Ada").await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let to = ada.meet(phone.handle.port()).await.fingerprint;
    let path = ada.make(&[("a.txt", b"a")]);
    ada.send(&to, vec![path]).await;
    let _question = phone.offer().await;
    let mut ada = Desk::at(ada.stop(), "Ada", |_| {}).await;
    let over = ada.finished().await;
    assert_eq!(over.phase, Phase::Stopped(Failure::Closed));
    assert_eq!(over.title, "a.txt");
    let nothing = timeout(Duration::from_millis(500), phone.offer()).await;
    assert!(nothing.is_err(), "a stranger is asked only by the user");
    ada.engine.send_again(over.id);
    let (files, _answer) = phone.offer().await;
    assert_eq!(files[0].file_name, "a.txt");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_parcel_waits_for_a_phone_that_is_away() {
    let mut ada = Desk::new("Ada").await;
    let phone = ReceivingPhone::new("Phone", None).await;
    let to = ada.know(phone.handle.port()).await;
    let phone = phone.close().await;
    let port = phone.port;
    ada.engine.search();
    ada.until("it is away", |state| !state.devices[0].here)
        .await;
    let paths = ["stays", "goes", "before"].map(|content| {
        let name = format!("{content}.txt");
        ada.make(&[(&name, content.as_bytes())])
    });
    ada.send(&to, paths.to_vec()).await;
    ada.waits(Wait::Away).await;
    ada.until("it is listed", |state| state.transfers[0].files.total == 3)
        .await;
    ada.until("parked", |state| state.parcel.fate == Fate::Parked)
        .await;
    assert_eq!(ada.place.asked_awake.load(Ordering::SeqCst), 0);

    // Another phone with its name, at its address, gets nothing.
    let mut thief = ReceivingPhone::on(port, "Phone", None).await;
    let nothing = timeout(Duration::from_millis(1_200), thief.offer()).await;
    assert!(nothing.is_err(), "the files went to a stranger");
    assert_eq!(ada.state.transfers[0].wait(), Some(Wait::Away));
    thief.close().await;

    fs::remove_file(&paths[1]).unwrap();
    fs::write(&paths[2], "changed since").unwrap();
    let mut phone = phone.open().await;
    let (files, answer) = phone.offer().await;
    let offered: Vec<_> = files
        .iter()
        .map(|file| (file.file_name.as_str(), file.size))
        .collect();
    assert_eq!(offered, [("before.txt", 13), ("stays.txt", 5)]);
    answer
        .send(PrepareUploadDecisionV2::Accept(HashSet::new()))
        .unwrap();
    let sent = ada.finished().await;
    assert_eq!(sent.renewed, ["before.txt"]);
    let failures: Vec<_> = sent
        .failures
        .iter()
        .map(|file| (file.name.as_str(), file.why.clone()))
        .collect();
    assert_eq!(failures, [("goes.txt", Failure::Vanished)]);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_can_no_longer_be_read_is_named_and_can_be_tried_again() {
    use std::os::unix::fs::PermissionsExt;
    let mut ada = Desk::new("Ada").await;
    let mut bob = Desk::new("Bob").await;
    let to = ada.meet(bob.port()).await.fingerprint;
    let open = ada.make(&[("open.txt", b"open")]);
    let secret = ada.make(&[("secret.txt", b"secret")]);
    let mode = |mode| fs::set_permissions(&secret, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o000);
    if fs::read(&secret).is_ok() {
        // Root reads everything.
        return;
    }
    ada.send(&to, vec![open, secret.clone()]).await;
    let request = bob.request().await;
    bob.engine.accept(request.id, false, None);
    let sent = ada.finished().await;
    assert_eq!((sent.phase, sent.files.done), (Phase::Done, 1));
    assert_eq!(sent.failures[0].name, "secret.txt");
    assert_eq!(sent.failures[0].why, Failure::Unreadable);

    mode(0o600);
    ada.engine.send_again(sent.id);
    let request = bob.request().await;
    assert_eq!(names_of(&request), ["secret.txt"], "only that one");
    bob.engine.accept(request.id, false, None);
    let whole = ada.finished().await;
    assert_eq!((whole.id, whole.is_whole()), (sent.id, true));
    assert_eq!(whole.files.done, 2);
    bob.until("nothing is left", |state| {
        state.transfers.len() == 2 && state.transfers.iter().all(|one| one.is_over())
    })
    .await;
    assert_eq!(bob.received(), ["open.txt", "secret.txt"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_busy_phone_is_tried_again_and_a_refusal_is_final() {
    let mut ada = Desk::new("Ada").await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let to = ada.know(phone.handle.port()).await;
    // Somebody else asked first.
    let tom = Phone::to("Tom", &to, phone.handle.port());
    let asking = tokio::spawn(async move { tom.offer(vec![file("1", "a", 1)]).await });
    let (_, answer) = phone.offer().await;

    ada.engine.send_text(to.clone(), "hello".to_string());
    ada.waits(Wait::Busy).await;
    // Two more tries.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(ada.state.transfers[0].wait(), Some(Wait::Busy));
    answer.send(PrepareUploadDecisionV2::Decline).unwrap();
    assert_eq!(asking.await.unwrap().unwrap_err(), 403);
    let (files, answer) = phone.offer().await;
    assert_eq!(files[0].preview.as_deref(), Some("hello"));
    answer.send(PrepareUploadDecisionV2::Decline).unwrap();
    let refused = ada.finished().await;
    assert_eq!(refused.phase, Phase::Stopped(Failure::Refused));
    let nothing = timeout(Duration::from_millis(800), phone.offer()).await;
    assert!(nothing.is_err(), "asked again after a refusal");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_falls_asleep_during_the_question_is_asked_again() {
    let mut ada = Desk::with("Ada", |setup| {
        setup.patience.alive = Duration::from_millis(100);
    })
    .await;
    // It only answers: a phone never calls here.
    let mut phone = ReceivingPhone::new("Phone", None).await;
    // Its application is still there, and nothing gets to it any more.
    let cable = Cable::to(phone.handle.port()).await;
    let to = ada.know(cable.port).await;
    ada.engine.send_text(to, "hello".to_string());
    let (_, answer) = phone.offer().await;
    cable.stall();
    ada.waits(Wait::Away).await;
    assert!(answer.is_closed() || answer.send(PrepareUploadDecisionV2::Decline).is_ok());
    cable.mend();
    let (files, answer) = phone.offer().await;
    assert_eq!(files[0].preview.as_deref(), Some("hello"));
    answer
        .send(PrepareUploadDecisionV2::Accept(HashSet::new()))
        .unwrap();
    assert_eq!(ada.finished().await.phase, Phase::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pin_is_asked_once_and_never_written() {
    let mut ada = Desk::new("Ada").await;
    let phone = ReceivingPhone::new("Phone", Some("40718")).await;
    let to = ada.know(phone.handle.port()).await;
    let path = ada.make(&[("a.txt", b"a")]);
    ada.send(&to, vec![path]).await;
    let asks = Phase::Pin {
        wrong: false,
        left: 3,
    };
    ada.until("a PIN", |state| is_in(state, &asks)).await;
    assert_eq!(ada.place.awake.load(Ordering::SeqCst), 0, "nothing travels");
    let id = ada.state.transfers[0].id;
    ada.engine.pin(id, "40718".to_string());
    ada.until("the question", |state| is_in(state, &Phase::Asking))
        .await;
    let root = ada.stop();
    let mut files = vec![root.path().join("data")];
    while let Some(path) = files.pop() {
        if path.is_dir() {
            files.extend(
                fs::read_dir(path)
                    .unwrap()
                    .map(|entry| entry.unwrap().path()),
            );
        } else {
            let content = fs::read_to_string(&path).unwrap();
            assert!(!content.contains("40718"), "{}", path.display());
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_devices_at_once_and_one_lock() {
    let mut ada = Desk::new("Ada").await;
    let mut phones = Vec::new();
    let mut all = Vec::new();
    for name in ["One", "Two", "Three"] {
        let phone = ReceivingPhone::new(name, None).await;
        all.push(ada.know(phone.handle.port()).await);
        phones.push(phone);
    }
    for device in &all {
        ada.engine.send_text(device.clone(), "hello".to_string());
    }
    let (_, first) = phones[0].offer().await;
    let (_, second) = phones[1].offer().await;
    ada.until("the third one waits", |state| {
        let phases: Vec<_> = state.transfers.iter().map(|one| &one.phase).collect();
        phases == [&Phase::Asking, &Phase::Asking, &Phase::Waiting(Wait::Turn)]
    })
    .await;
    let awake = |desk: &Desk| {
        let place = &desk.place;
        let now = place.awake.load(Ordering::SeqCst);
        (now, place.asked_awake.load(Ordering::SeqCst))
    };
    let held = async {
        while awake(&ada).0 == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    timeout(Duration::from_secs(5), held).await.unwrap();
    assert_eq!(awake(&ada), (1, 1), "one for the two of them");

    let yes = || PrepareUploadDecisionV2::Accept(HashSet::new());
    first.send(yes()).unwrap();
    let (_, third) = phones[2].offer().await;
    assert_eq!(awake(&ada), (1, 1), "from the first to the last");
    second.send(yes()).unwrap();
    third.send(yes()).unwrap();
    ada.until("all is over", |state| {
        state.transfers.iter().all(|one| one.phase == Phase::Done)
    })
    .await;
    assert_eq!(awake(&ada), (0, 1), "the computer can sleep");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_parcel_that_waits_can_be_taken_back() {
    let mut ada = Desk::new("Ada").await;
    let phone = ReceivingPhone::new("Phone", None).await;
    let to = ada.know(phone.handle.port()).await;
    let _phone = phone.close().await;
    ada.engine.search();
    ada.until("it is away", |state| !state.devices[0].here)
        .await;
    let path = ada.make(&[("a.txt", b"a")]);
    ada.send(&to, vec![path.clone()]).await;
    ada.waits(Wait::Away).await;
    let outbox = ada.root.path().join("data/outbox");
    // Not the copy of a file that is being written again.
    let kept = || {
        let files = fs::read_dir(&outbox).unwrap().map(|file| file.unwrap());
        let is_kept = |file: &fs::DirEntry| file.path().extension().is_some_and(|it| it != "tmp");
        files.filter(is_kept).count()
    };
    assert_eq!(kept(), 1);
    ada.engine.cancel(ada.state.transfers[0].id);
    let over = ada.finished().await;
    assert_eq!(over.phase, Phase::Stopped(Failure::Cancelled));
    assert_eq!(kept(), 0);
    ada.until("ready again", |state| state.parcel.fate == Fate::Ready)
        .await;

    // Files that were chosen elsewhere, with the number of who asks.
    ada.engine.post(7, to.clone(), vec![path], false);
    ada.until("it waits", |state| {
        let mut transfers = state.transfers.iter();
        transfers.any(|one| one.ticket == Some(7) && one.wait() == Some(Wait::Away))
    })
    .await;
    assert_eq!(ada.state.parcel.fate, Fate::Ready, "not from the parcel");
    ada.engine.forget(to);
    let over = ada.finished().await;
    assert_eq!((over.ticket, kept()), (Some(7), 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_parcel_that_waited_too_long_asks_the_user() {
    let mut ada = Desk::with("Ada", |setup| {
        setup.patience.outbox.kept = Duration::from_secs(1);
    })
    .await;
    let phone = ReceivingPhone::new("Phone", None).await;
    let to = ada.know(phone.handle.port()).await;
    let phone = phone.close().await;
    ada.engine.search();
    ada.until("it is away", |state| !state.devices[0].here)
        .await;
    let path = ada.make(&[("a.txt", b"a")]);
    ada.send(&to, vec![path]).await;
    let asked = ada
        .event(|event| match event {
            Event::Outdated(transfer) => Some(transfer.id),
            _ => None,
        })
        .await;
    ada.waits(Wait::Outdated).await;
    let mut phone = phone.open().await;
    let nothing = timeout(Duration::from_millis(800), phone.offer()).await;
    assert!(nothing.is_err(), "nothing leaves without an answer");
    ada.engine.keep(asked);
    let (files, _answer) = phone.offer().await;
    assert_eq!(files[0].file_name, "a.txt");
}

/// 5 000 files of 2 KiB. What is asked is that they all arrive; the time is
/// printed, for `--nocapture`.
#[tokio::test(flavor = "multi_thread")]
async fn five_thousand_small_files() {
    let mut ada = Desk::behind_a_firewall(tempdir().unwrap(), "Ada").await;
    let mut bob = Desk::new("Bob").await;
    let content = [7; 2_048];
    let names: Vec<String> = (0..5_000).map(|number| format!("many/{number}")).collect();
    let files: Vec<(&str, &[u8])> = names
        .iter()
        .map(|name| (name.as_str(), &content[..]))
        .collect();
    let many = ada.make(&files);
    let cable = Cable::to(bob.port()).await;
    let to = ada.meet(cable.port).await.fingerprint;
    ada.send(&to, vec![many]).await;
    let request = bob.request().await;
    let opened = cable.opened.load(Ordering::SeqCst);
    let start = Instant::now();
    bob.engine.accept(request.id, false, None);
    ada.until("all have left", |state: &State| {
        let last = state.transfers.last();
        last.is_some_and(|last| last.files.done == 5_000)
    })
    .await;
    let time = start.elapsed();
    let opened = cable.opened.load(Ordering::SeqCst) - opened;
    println!("5000 files of 2 KiB in {time:.2?}, on {opened} new connections");
    assert!((1..=8).contains(&opened), "{opened}: they are not kept");
    assert_eq!(bob.finished().await.files.done, 5_000);
}

/// The receiving screen of a phone that was cut stays open, and it no longer
/// recognises this computer.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_still_waits_for_what_was_cut_is_told_apart() {
    let mut ada = Desk::behind_a_firewall(tempdir().unwrap(), "Ada").await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let cable = Cable::to(phone.handle.port()).await;
    let to = ada.know(cable.port).await;
    let path = ada.make(&[("a.txt", b"a")]);
    ada.send(&to, vec![path]).await;
    let (files, answer) = phone.offer().await;
    let all = files.iter().map(|file| file.id.clone()).collect();
    answer.send(PrepareUploadDecisionV2::Accept(all)).unwrap();
    // Nobody takes the file, then the network goes away.
    ada.until("it moves", |state| is_in(state, &Phase::Moving))
        .await;
    cable.cut();
    ada.waits(Wait::Cut).await;
    // The phone closes the old one when it hears of it, and asks again.
    cable.mend();
    let (files, answer): (_, oneshot::Sender<_>) = phone.offer().await;
    assert_eq!(files[0].file_name, "a.txt");
    answer.send(PrepareUploadDecisionV2::Decline).unwrap();
    assert_eq!(ada.finished().await.phase, Phase::Stopped(Failure::Refused));
}
