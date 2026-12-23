//! A device that sends the same folder day after day, or the rest of what was
//! cut: everything ends in one place, and what is left out is told.

use crate::desk::{Desk, Phone, file, trusting};
use crate::receiving::{content, count, photos, send, send_alone, send_part, upload};
use localsend::crypto::hash::sha256_hex;
use localsend::model::transfer::FileDto;
use std::fs;
use tetrapod::engine::state::{Here, Offer, Phase, Standing};
use tetrapod::engine::{Accept, Event, Rule, Settings, State, Yes};

/// Yes, no question the next time, and one folder for all of it.
fn at_home() -> Yes {
    Yes {
        habit: Some(true),
        ..trusting()
    }
}

fn camera(numbers: std::ops::Range<u8>) -> Vec<String> {
    numbers.map(|one| format!("Camera/{one:02}.jpg")).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_trusted_phone_fills_one_folder_day_after_day() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    send(&mut desk, &phone, photos(0..3), at_home()).await;
    desk.finished().await;
    for day in 4..7 {
        let transfer = send_alone(&mut desk, &phone, photos(0..day)).await;
        assert_eq!(
            (transfer.files.total, transfer.known),
            (1, u64::from(day) - 1)
        );
        assert_eq!(transfer.received, [desk.downloads().join("Camera")]);
    }
    assert_eq!(desk.received(), camera(0..6));

    // It is seen, and it can be taken back.
    let completes = |is: bool| {
        move |state: &State| {
            let phone = state.devices.first();
            phone.is_some_and(|phone| phone.completes == is)
        }
    };
    desk.until("it completes", completes(true)).await;
    desk.engine.complete(phone.fingerprint(), false);
    desk.until("it no longer does", completes(false)).await;
    send_alone(&mut desk, &phone, photos(0..7)).await;
    assert!(desk.received().contains(&"Camera (1)/06.jpg".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_has_all_its_files_whatever_another_one_has() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Laptop", &desk);
    // The same licence and the same empty file in both projects.
    let project = |name: &str, main: u8| {
        let files = [("7", "LICENSE"), (&*main.to_string(), "main.py")];
        let files = files.map(|(id, inside)| {
            let text = content(id.parse().unwrap());
            FileDto {
                sha256: Some(sha256_hex(text.as_bytes())),
                ..file(id, &format!("{name}/{inside}"), text.len() as u64)
            }
        });
        Vec::from(files)
    };
    send(&mut desk, &phone, project("one", 1), trusting()).await;
    desk.finished().await;
    let two = send_alone(&mut desk, &phone, project("two", 2)).await;
    assert_eq!((two.files.total, two.known), (2, 0));
    let all = ["one/LICENSE", "one/main.py", "two/LICENSE", "two/main.py"];
    assert_eq!(desk.received(), all);

    // The same one again has only its new file to send, and says so.
    let one = send_alone(&mut desk, &phone, project("one", 3)).await;
    assert_eq!((one.files.total, one.known), (1, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_left_out_is_counted_and_can_be_taken_again() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    send(&mut desk, &phone, photos(0..3), at_home()).await;
    desk.finished().await;
    let mut offered = photos(0..4);
    offered.push(file("9", "Camera/.git/config", 7));
    let transfer = send_alone(&mut desk, &phone, offered).await;
    assert_eq!((transfer.known, transfer.refused), (3, 1));
    assert_eq!(desk.received(), camera(0..4));

    // All of it, once, and apart from what is there.
    desk.engine.take_again(phone.fingerprint());
    desk.is_told(&phone.fingerprint()).await;
    let whole = send_alone(&mut desk, &phone, photos(0..4)).await;
    assert_eq!((whole.files.total, whole.known), (4, 0));
    assert_eq!(whole.received, [desk.downloads().join("Camera (1)")]);
    assert_eq!(phone.offer(photos(0..4)).await, Ok(None));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_rest_does_not_follow_the_rule_of_another_file() {
    let mut desk = Desk::new("Desk").await;
    let books = desk.root.path().join("Books");
    fs::create_dir(&books).unwrap();
    desk.engine.configure(Settings {
        rules: vec![Rule {
            extensions: "cbz".to_string(),
            folder: books.clone(),
        }],
        ..desk.settings.clone()
    });
    let phone = Phone::new("Phone", &desk);
    let numbered = |id: u8, name: &str| file(&id.to_string(), name, content(id).len() as u64);
    let rest = || vec![numbered(3, "Camera/2.jpg"), numbered(4, "z.txt")];
    let mut all = rest();
    all.extend([numbered(1, "A.cbz"), numbered(2, "Camera/1.jpg")]);
    let session = send_part(&mut desk, &phone, all, &["1", "2"], Yes::default()).await;
    phone.cancel(&session).await;
    let cut = desk.finished().await;
    assert_eq!(cut.folder, Some(desk.downloads()));

    let session = phone.offer(rest()).await.unwrap().unwrap();
    assert!(desk.goes_on().await.folder == Some(desk.downloads()));
    upload(&phone, &session).await;
    desk.finished().await;
    assert_eq!(desk.received(), ["Camera/1.jpg", "Camera/2.jpg", "z.txt"]);
    assert_eq!(fs::read_dir(&books).unwrap().count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rest_waits_while_something_else_comes() {
    for accept in [Accept::Ask, Accept::Always] {
        let mut desk = Desk::new("Desk").await;
        let phone = Phone::new("Phone", &desk);
        let yes = || Yes {
            trust: Some(accept),
            ..Yes::default()
        };
        let session = send_part(&mut desk, &phone, photos(0..5), &["0"], yes()).await;
        phone.cancel(&session).await;
        desk.finished().await;

        // A note, and another folder that is cut too.
        let note = vec![file("9", "note.txt", content(9).len() as u64)];
        let film = || vec![file("8", "Films/8.mkv", content(8).len() as u64)];
        if accept == Accept::Ask {
            send(&mut desk, &phone, note, Yes::default()).await;
            desk.finished().await;
            let session = send_part(&mut desk, &phone, film(), &[], Yes::default()).await;
            phone.cancel(&session).await;
        } else {
            send_alone(&mut desk, &phone, note).await;
            let session = phone.offer(film()).await.unwrap().unwrap();
            phone.cancel(&session).await;
        }
        desk.finished().await;

        // The rest in two parts, of which the first is cut as well.
        for (offered, sent) in [(1..5, 1..3), (3..5, 3..5)] {
            let session = phone.offer(photos(offered)).await.unwrap().unwrap();
            for number in sent.clone() {
                let id = number.to_string();
                phone.upload(&session, &id, content(number)).await.unwrap();
            }
            if sent.end < 5 {
                phone.cancel(&session).await;
            }
            let over = desk
                .event(|event| match event {
                    Event::Asked(request) => panic!("asked: {request:?}"),
                    Event::Finished(transfer) => Some(transfer.clone()),
                    _ => None,
                })
                .await;
            assert_eq!(over.received, [desk.downloads().join("Camera")]);
        }
        let mut all = camera(0..5);
        all.push("note.txt".to_string());
        assert_eq!(desk.received(), all, "{accept:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_killed_knows_where_the_rest_goes() {
    for (accept, has_dates) in [
        (Accept::Ask, true),
        (Accept::Always, true),
        (Accept::Ask, false),
    ] {
        let offered = |numbers| {
            let photos = photos(numbers).into_iter();
            let photos = photos.map(|photo| FileDto {
                metadata: photo.metadata.clone().filter(|_| has_dates),
                ..photo
            });
            photos.collect::<Vec<_>>()
        };
        let mut desk = Desk::new("Desk").await;
        let mut phone = Phone::new("Phone", &desk);
        let yes = Yes {
            trust: Some(accept),
            ..Yes::default()
        };
        send_part(&mut desk, &phone, offered(0..4), &["0", "1"], yes).await;
        desk.regards(&phone.fingerprint(), Standing::Known(accept))
            .await;
        let root = desk.crash();

        let mut desk = Desk::at(root, "Desk", |_| {}).await;
        phone.follow(&desk);
        if !has_dates {
            // Nobody can say that two of these are here: the user is asked, and
            // the folder can be completed.
            let request = crate::receiving::ask(&mut desk, &phone, offered(0..4)).await;
            assert_eq!(count(&request, Here::New), 4);
            let Offer::Files { old, .. } = &request.offer else {
                panic!("a text");
            };
            assert_eq!(old[0].name, "Camera");
        }
        // LocalSend offers all of it, another Tetrapod what is missing.
        let numbers = if has_dates { 0..4 } else { 2..4 };
        let over = send_alone(&mut desk, &phone, offered(numbers)).await;
        assert_eq!((&over.phase, over.files.total), (&Phase::Done, 2));
        assert_eq!(desk.received(), camera(0..4), "{accept:?}");
    }
}
