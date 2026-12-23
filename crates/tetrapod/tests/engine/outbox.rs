//! Parcels that wait: a device that is away, busy, or cut in the middle.

use crate::desk::{Cable, ClosedPhone, Desk, Phone, ReceivingPhone, file, is_in, names_of};
use localsend::http::server::common::save::FileUploadTarget;
use localsend::http::server::v2::{PrepareUploadDecisionV2, ServerEventV2};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tempfile::tempdir;
use tetrapod::engine::state::{Fate, Phase, Standing, Wait};
use tetrapod::engine::{Accept, Event, Failure, Fingerprint, Post, State, TakeUp, Yes, at_rest};
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

fn posted(ticket: u64, paths: Vec<PathBuf>) -> Post {
    Post {
        paths,
        ticket: Some(ticket),
        ..Post::default()
    }
}

fn later(ticket: u64, paths: Vec<PathBuf>) -> Post {
    Post {
        later: true,
        ..posted(ticket, paths)
    }
}

/// 300 files of 20 KB, each different.
fn camera(desk: &Desk) -> PathBuf {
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

/// All of it, once and in one folder. A file whose answer was lost in the cut is
/// offered again, and the other side knows it.
fn has_all(desk: &Desk, camera: &Path) {
    let names: Vec<String> = (0..300).map(|number| format!("{number:03}.jpg")).collect();
    let (sent, _) = sums(camera, &names);
    let (received, count) = sums(&desk.downloads(), &desk.received());
    assert_eq!(received, sent);
    assert_eq!(count, 300);
    let received = desk.received();
    assert!(received.iter().all(|name| name.starts_with("Camera/")));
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
    bob.engine.accept(request.id, Yes::default());
    cut_at(&mut ada, &cable, 0.4).await;
    ada.waits(Wait::Cut).await;
    let cut = ada.state.transfers[0].clone();
    assert!((120..300).contains(&cut.files.done), "{cut:?}");
    assert!((0.35..0.99).contains(&cut.part_done()), "the ring keeps it");
    // It said yes: what is left may wait for it.
    ada.regards(&to, Standing::Known(Accept::Ask)).await;

    cable.mend();
    let rest = bob.goes_on().await;
    assert!(rest.files.total <= 300 - cut.files.done);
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
    bob.engine.accept(request.id, Yes::default());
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
    assert!(bob.goes_on().await.files.total <= 300 - done);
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
    bob.engine.accept(request.id, Yes::default());
    assert_eq!(ada.finished().await.phase, Phase::Done);
    // Known by now: its text is shown at once.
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
        eprintln!("SKIPPED: this user reads everything, as root does");
        return;
    }
    ada.send(&to, vec![open, secret.clone()]).await;
    let request = bob.request().await;
    bob.engine.accept(request.id, Yes::default());
    let sent = ada.finished().await;
    assert_eq!((sent.phase, sent.files.done), (Phase::Done, 1));
    assert_eq!(sent.failures[0].name, "secret.txt");
    assert_eq!(sent.failures[0].why, Failure::Unreadable);

    mode(0o600);
    ada.engine.send_again(sent.id);
    let rest = bob.goes_on().await;
    assert_eq!((rest.title.as_str(), rest.files.total), ("secret.txt", 1));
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
    ada.engine.post(to.clone(), posted(7, vec![path]));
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
    bob.engine.accept(request.id, Yes::default());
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

/// A known phone that is off, and a computer that has noticed it.
async fn away(ada: &mut Desk) -> (Fingerprint, ClosedPhone) {
    let phone = ReceivingPhone::new("Phone", None).await;
    let to = ada.know(phone.handle.port()).await;
    let phone = phone.close().await;
    ada.engine.search();
    ada.until("it is away", |state| !state.devices[0].here)
        .await;
    (to, phone)
}

/// Whether the first transfer has so many files, listed.
fn lists(state: &State, count: u64) -> bool {
    let first = state.transfers.first();
    first.is_some_and(|first| first.files.total == count)
}

fn was_heard(state: &State) -> bool {
    state.transfers.first().is_some_and(|first| first.was_heard)
}

/// The phone says yes to the next offer. Gives the names in it.
async fn say_yes(phone: &mut ReceivingPhone) -> Vec<String> {
    let (files, answer) = phone.offer().await;
    let all = files.iter().map(|file| file.id.clone()).collect();
    answer.send(PrepareUploadDecisionV2::Accept(all)).unwrap();
    files.into_iter().map(|file| file.file_name).collect()
}

/// What the window shows of the device decides what a click does, so this is
/// what `app/shots.rs` draws too.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_click_after_a_cut_sends_nothing_twice() {
    let mut ada = Desk::behind_a_firewall(tempdir().unwrap(), "Ada").await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let cable = Cable::to(phone.handle.port()).await;
    let to = ada.know(cable.port).await;
    let path = ada.make(&[("a.txt", b"a")]);
    ada.send(&to, vec![path]).await;
    say_yes(&mut phone).await;
    ada.until("it moves", |state| is_in(state, &Phase::Moving))
        .await;
    assert_eq!(ada.state.parcel.files_for(&to), 0);
    cable.cut();
    ada.waits(Wait::Cut).await;
    assert_eq!(ada.state.parcel.fate, Fate::Parked);
    assert_eq!(ada.state.parcel.files_for(&to), 0, "it goes there already");

    ada.engine.send(to.clone());
    ada.engine.send(to.clone());
    cable.mend();
    let (_, answer) = phone.offer().await;
    assert_eq!(ada.state.transfers.len(), 1);
    // Added again by hand, it is still the same file.
    let path = ada.state.parcel.items[0].path.clone();
    ada.engine.clear();
    ada.engine.add(vec![path]);
    ada.until("it is there again", |state| {
        state.parcel.items.first().is_some_and(|item| item.id > 0)
    })
    .await;
    assert_eq!(ada.state.parcel.files_for(&to), 0);
    answer.send(PrepareUploadDecisionV2::Decline).unwrap();
    assert_eq!(ada.finished().await.phase, Phase::Stopped(Failure::Refused));
    let nothing = timeout(Duration::from_millis(500), phone.offer()).await;
    assert!(nothing.is_err(), "offered twice");
    ada.until("it can go again", |state| {
        state.parcel.files_for(&to) == 1 && state.parcel.fate == Fate::Ready
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_parcel_for_a_busy_phone_is_parked_and_goes_on_as_one_transfer() {
    let mut ada = Desk::new("Ada").await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let to = ada.know(phone.handle.port()).await;
    let tom = Phone::to("Tom", &to, phone.handle.port());
    let asking = tokio::spawn(async move { tom.offer(vec![file("1", "a", 1)]).await });
    let (_, busy) = phone.offer().await;
    let path = ada.make(&[("a.txt", b"a")]);
    ada.send(&to, vec![path]).await;
    ada.waits(Wait::Busy).await;
    let parcel = &ada.state.parcel;
    assert_eq!((parcel.fate, parcel.files_for(&to)), (Fate::Parked, 0));
    busy.send(PrepareUploadDecisionV2::Decline).unwrap();
    assert_eq!(asking.await.unwrap().unwrap_err(), 403);

    // Refused: one more click offers it again, in the place of the first.
    let (_, answer) = phone.offer().await;
    answer.send(PrepareUploadDecisionV2::Decline).unwrap();
    let refused = ada.finished().await;
    ada.until("ready", |state| state.parcel.fate == Fate::Ready)
        .await;
    ada.engine.send(to);
    let (_, _answer) = phone.offer().await;
    ada.until("it asks", |state| is_in(state, &Phase::Asking))
        .await;
    let ids: Vec<u64> = ada.state.transfers.iter().map(|one| one.id).collect();
    assert_eq!(ids, [refused.id]);
}

/// The connection is dead and the device is being told: for some seconds, the
/// transfer still looks as if it moved.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_right_after_a_cut_is_the_last_word() {
    let mut ada = Desk::with("Ada", |setup| {
        setup.patience.silence = Duration::from_millis(600);
    })
    .await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let cable = Cable::to(phone.handle.port()).await;
    let to = ada.know(cable.port).await;
    let path = ada.make(&[("a.txt", b"a")]);
    ada.send(&to, vec![path]).await;
    say_yes(&mut phone).await;
    ada.until("it moves", |state| is_in(state, &Phase::Moving))
        .await;
    cable.stall();
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    assert!(is_in(&ada.state, &Phase::Moving), "it says goodbye");
    ada.engine.cancel(ada.state.transfers[0].id);
    let over = ada.finished().await;
    assert_eq!(over.phase, Phase::Stopped(Failure::Cancelled));
    cable.mend();
    let nothing = timeout(Duration::from_secs(1), phone.offer()).await;
    assert!(nothing.is_err(), "it left although it was cancelled");
}

/// Its receiving screen waits for the rest of a transfer that nobody will send.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_hears_later_that_a_transfer_was_cancelled() {
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let cable = Cable::to(phone.handle.port()).await;
    let mut root = tempdir().unwrap();
    // The second time, Tetrapod is closed before the network is back.
    for is_closed in [false, true] {
        let mut ada = Desk::behind_a_firewall(root, "Ada").await;
        let to = ada.know(cable.port).await;
        let old = ada.make(&[("old/1", b"1"), ("old/2", b"2")]);
        ada.send(&to, vec![old]).await;
        say_yes(&mut phone).await;
        ada.until("it moves", |state| is_in(state, &Phase::Moving))
            .await;
        cable.cut();
        ada.waits(Wait::Cut).await;
        ada.engine.cancel(ada.state.transfers[0].id);
        let over = ada.finished().await;
        assert_eq!(over.phase, Phase::Stopped(Failure::Cancelled));
        let kept = ada.root.path().join("data/outbox/unclosed.json");
        assert!(kept.exists(), "as long as the phone does not know");
        if is_closed {
            ada = Desk::behind_a_firewall(ada.stop(), "Ada").await;
        }
        cable.mend();
        let new = ada.make(&[("new.txt", b"new")]);
        ada.send(&to, vec![new]).await;
        let offered = timeout(Duration::from_secs(5), say_yes(&mut phone)).await;
        assert_eq!(offered.expect("it is still blocked"), ["new.txt"]);
        ada.until("nothing is left to say", |_| !kept.exists())
            .await;
        ada.until("it moves", |state| is_in(state, &Phase::Moving))
            .await;
        ada.engine.cancel(ada.state.transfers.last().unwrap().id);
        ada.finished().await;
        root = ada.stop();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_that_was_lost_asks_to_close_the_receiving_screen() {
    let mut ada = Desk::with("Ada", |setup| {
        setup.patience.alive = Duration::from_millis(100);
    })
    .await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let cable = Cable::to(phone.handle.port()).await;
    let to = ada.know(cable.port).await;
    ada.engine.send_text(to, "x".repeat(20_000));
    let (files, answer) = phone.offer().await;
    ada.until("it answers", was_heard).await;
    cable.stall();
    // The cable is told a little later.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let all = files.iter().map(|file| file.id.clone()).collect();
    answer.send(PrepareUploadDecisionV2::Accept(all)).unwrap();
    ada.waits(Wait::Away).await;
    cable.mend();
    ada.waits(Wait::Stuck).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_is_only_drawn_as_here_was_not_heard() {
    let mut ada = Desk::new("Ada").await;
    let phone = ReceivingPhone::new("Phone", None).await;
    let to = ada.know(phone.handle.port()).await;
    let phone = phone.close().await;
    assert!(ada.state.devices[0].here, "nobody has noticed");
    let path = ada.make(&[("a.txt", b"a")]);
    ada.engine.post(to, posted(1, vec![path]));
    ada.waits(Wait::Away).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!ada.state.transfers[0].was_heard);
    let mut phone = phone.open().await;
    let _question = phone.offer().await;
    ada.until("it was heard", was_heard).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_parcel_that_cannot_be_kept_says_so() {
    let mut ada = Desk::new("Ada").await;
    let (to, _phone) = away(&mut ada).await;
    let outbox = ada.root.path().join("data/outbox");
    fs::write(&outbox, "in the way").unwrap();
    let path = ada.make(&[("a.txt", b"a")]);
    ada.engine.post(to.clone(), later(1, vec![path.clone()]));
    ada.waits(Wait::Away).await;
    let lost = &ada.state.transfers[0];
    assert!(matches!(lost.unkept, Some(Failure::Storage { .. })));
    assert!(lost.ends_with_us());
    // There is room again: the next change is written.
    fs::remove_file(&outbox).unwrap();
    ada.engine.keep(lost.id);
    ada.until("it is on the disk", |state| {
        state.transfers[0].unkept.is_none()
    })
    .await;
    assert!(outbox.join("1.json").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn paths_that_overlap_are_offered_once() {
    let mut ada = Desk::new("Ada").await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let to = ada.know(phone.handle.port()).await;
    let folder = ada.make(&[("Dir/a.txt", b"a"), ("Dir/b.txt", b"b")]);
    let inside = folder.join("a.txt");
    ada.engine
        .post(to, posted(1, vec![inside.clone(), folder, inside]));
    assert_eq!(say_yes(&mut phone).await, ["Dir/a.txt", "Dir/b.txt"]);
}

/// A damaged parcel, then another one: its files would be told as arrived.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_parcel_is_not_told_as_arrived_by_the_marks_of_another() {
    let mut ada = Desk::new("Ada").await;
    let (to, phone) = away(&mut ada).await;
    let root = ada.stop();
    let outbox = root.path().join("data/outbox");
    fs::create_dir_all(&outbox).unwrap();
    fs::write(outbox.join("1.json"), "{").unwrap();
    fs::write(outbox.join("1.marks"), "+0\n+1\n").unwrap();

    let mut ada = Desk::at(root, "Ada", |_| {}).await;
    let new = ada.make(&[("New/1.txt", b"x"), ("New/2.txt", b"y")]);
    ada.send(&to, vec![new]).await;
    ada.until("listed", |state| lists(state, 2)).await;
    assert!(ada.state.transfers[0].id > 1);
    let _ada = Desk::at(ada.stop(), "Ada", |_| {}).await;
    let mut phone = phone.open().await;
    assert_eq!(say_yes(&mut phone).await, ["New/1.txt", "New/2.txt"]);
}

/// A terminal sends its own parcel, next to those of the window.
#[tokio::test(flavor = "multi_thread")]
async fn an_engine_without_a_window_leaves_the_other_parcels_alone() {
    let mut ada = Desk::new("Ada").await;
    let (to, phone) = away(&mut ada).await;
    let path = ada.make(&[("mine.txt", b"a")]);
    ada.send(&to, vec![path]).await;
    ada.until("listed", |state| lists(state, 1)).await;
    let root = ada.stop();
    let outbox = root.path().join("data/outbox");
    fs::write(outbox.join("6.json"), "{").unwrap();

    let only = |ids: Vec<u64>| TakeUp::Only(ids);
    let mut ada = Desk::at(root, "Ada", |setup| setup.takes_up = only(vec![])).await;
    assert_eq!(ada.state.transfers, []);
    let other = ada.make(&[("other.txt", b"b")]);
    ada.engine.post(to, posted(1, vec![other]));
    ada.until("listed", |state| lists(state, 1)).await;
    let id = ada.state.transfers[0].id;
    assert_eq!(id, 7, "a number that nothing has");
    let root = ada.stop();
    assert!(outbox.join("1.json").exists() && outbox.join("6.json").exists());

    // What nobody runs is still told, without a change.
    let seen = at_rest(&tetrapod::engine::Places::inside(&root.path().join("data")));
    let titles: Vec<_> = seen.transfers.iter().map(|one| &*one.title).collect();
    assert_eq!(titles, ["mine.txt", "other.txt"]);
    assert_eq!(seen.devices[0].name, "Phone");

    // The one it began goes on, alone.
    let ada = Desk::at(root, "Ada", |setup| setup.takes_up = only(vec![id])).await;
    let mut phone = phone.open().await;
    assert_eq!(say_yes(&mut phone).await, ["other.txt"]);
    drop(ada);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_files_that_changed_are_named_after_a_restart_too() {
    let mut ada = Desk::behind_a_firewall(tempdir().unwrap(), "Ada").await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let cable = Cable::to(phone.handle.port()).await;
    let to = ada.know(cable.port).await;
    cable.cut();
    let path = ada.make(&[("a.txt", b"a")]);
    ada.engine.post(to, later(1, vec![path.clone()]));
    ada.until("listed", |state| lists(state, 1)).await;
    fs::write(&path, "changed since").unwrap();
    cable.mend();
    say_yes(&mut phone).await;
    ada.until("it moves", |state| is_in(state, &Phase::Moving))
        .await;
    cable.cut();
    ada.waits(Wait::Cut).await;
    let ada = Desk::behind_a_firewall(ada.stop(), "Ada").await;
    assert_eq!(ada.state.transfers[0].renewed, ["a.txt"]);
}

/// A device closes a transfer for the address that began it. To another one it
/// says yes, and goes on waiting.
#[tokio::test(flavor = "multi_thread")]
async fn a_computer_with_another_address_does_not_trust_the_answer_to_its_goodbye() {
    let mut ada = Desk::behind_a_firewall(tempdir().unwrap(), "Ada").await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let cable = Cable::to(phone.handle.port()).await;
    let to = ada.know(cable.port).await;
    let unclosed = ada.root.path().join("data/outbox/unclosed.json");
    for has_moved in [true, false] {
        ada.place.connect_to([10, 0, 0, 1].into(), 24);
        let path = ada.make(&[("a.txt", b"a")]);
        ada.send(&to, vec![path]).await;
        say_yes(&mut phone).await;
        ada.until("it moves", |state| is_in(state, &Phase::Moving))
            .await;
        cable.cut();
        ada.waits(Wait::Cut).await;
        if has_moved {
            ada.place.connect_to([10, 0, 0, 2].into(), 24);
        }
        ada.engine.cancel(ada.state.transfers.last().unwrap().id);
        ada.finished().await;
        cable.mend();
        // It answers a search, and hears it.
        ada.engine.search();
        if has_moved {
            tokio::time::sleep(Duration::from_millis(800)).await;
            assert!(unclosed.exists(), "nothing proves that it is closed");
        } else {
            // The window hears nothing of it: only the file tells.
            let closed = async {
                while unclosed.exists() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            };
            let closed = timeout(Duration::from_secs(20), closed).await;
            closed.expect("it heard");
        }
    }
}

/// The last byte arrived, and the answer was lost in the cut.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_the_device_has_after_all_counts_as_sent() {
    let mut ada = Desk::behind_a_firewall(tempdir().unwrap(), "Ada").await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let cable = Cable::to(phone.handle.port()).await;
    let to = ada.know(cable.port).await;
    let path = ada.make(&[("a.txt", b"abc")]);
    ada.send(&to, vec![path]).await;
    let (files, answer) = phone.offer().await;
    let all = files.iter().map(|file| file.id.clone()).collect();
    answer.send(PrepareUploadDecisionV2::Accept(all)).unwrap();
    let target = loop {
        if let ServerEventV2::FileUpload { target_tx, .. } = phone.events.recv().await.unwrap() {
            break target_tx;
        }
    };
    let (binary_tx, mut chunks) = mpsc::channel(4);
    let (_never, result_rx) = oneshot::channel();
    let target_is = FileUploadTarget::Stream {
        binary_tx,
        result_rx,
    };
    assert!(target.send(target_is).is_ok());
    while chunks.recv().await.is_some() {}
    cable.cut();
    ada.waits(Wait::Cut).await;
    cable.mend();
    let (_, answer) = phone.offer().await;
    let nothing = PrepareUploadDecisionV2::Accept(Default::default());
    answer.send(nothing).unwrap();
    let sent = ada.finished().await;
    assert_eq!((sent.files.done, sent.is_whole()), (1, true), "{sent:?}");
    assert_eq!(sent.bytes.done, 3);
}
