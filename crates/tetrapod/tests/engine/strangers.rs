//! People who are not known: how often they can ask, and what stays of them.

use crate::desk::{Desk, Phone, trusting};
use crate::receiving::{ask, ask_again, photos, send, text};
use std::time::{Duration, SystemTime};
use tetrapod::engine::state::Standing;
use tetrapod::engine::{Accept, Door, Event, Settings, Yes};

/// Asks, and leaves as soon as the user sees it.
async fn ask_and_leave(desk: &mut Desk, phone: &Phone) {
    tokio::select! {
        _ = phone.offer(photos(0..1)) => panic!("answered"),
        _ = desk.request() => {}
    }
    desk.event(|event| matches!(event, Event::Withdrawn(_)).then_some(()))
        .await;
}

async fn silenced(desk: &mut Desk) -> String {
    desk.event(|event| match event {
        Event::Silenced(peer) => Some(peer.name.clone()),
        _ => None,
    })
    .await
}

fn open_for_a_moment(settings: &Settings) -> Settings {
    Settings {
        door: Door::Known,
        open_until: Some(SystemTime::now() + Duration::from_secs(300)),
        ..settings.clone()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn who_leaves_twice_before_the_answer_is_not_heard() {
    let mut desk = Desk::new("Desk").await;
    // Known ones can change their mind.
    let known = Phone::new("Known", &desk);
    send(&mut desk, &known, photos(0..1), Yes::default()).await;
    desk.finished().await;
    for _ in 0..3 {
        let offered = photos(1..2);
        tokio::select! {
            _ = known.offer(offered) => panic!("answered"),
            _ = desk.request() => {}
        }
        desk.event(|event| matches!(event, Event::Withdrawn(_)).then_some(()))
            .await;
    }

    // With another certificate each time.
    for name in ["One", "Two"] {
        let stranger = Phone::new(name, &desk);
        ask_and_leave(&mut desk, &stranger).await;
    }
    assert_eq!(silenced(&mut desk).await, "Two");
    let next = Phone::new("Three", &desk);
    assert_eq!(next.offer(photos(0..1)).await, Err(403));
    ask(&mut desk, &known, photos(1..2)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_silence_is_told_when_nobody_answers() {
    let mut desk = Desk::with("Desk", |setup| {
        setup.patience.user = Duration::from_millis(300);
    })
    .await;
    let stranger = Phone::new("Stranger", &desk);
    for _ in 0..2 {
        assert_eq!(stranger.offer(photos(0..1)).await, Err(403));
    }
    assert_eq!(silenced(&mut desk).await, "Stranger");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_that_was_silenced_can_be_heard_again() {
    let mut desk = Desk::new("Desk").await;
    let mine = Phone::new("My phone", &desk);
    ask(&mut desk, &mine, photos(0..1)).await;
    ask(&mut desk, &mine, photos(0..1)).await;
    assert_eq!(mine.offer(photos(0..1)).await, Err(403));
    ask_again(&mut desk, &mine, photos(0..1)).await;

    // After another one was refused, at the same address.
    let other = Phone::new("Other", &desk);
    ask(&mut desk, &other, photos(0..1)).await;
    let third = Phone::new("Third", &desk);
    assert_eq!(third.offer(photos(0..1)).await, Err(403));
    ask_again(&mut desk, &third, photos(0..1)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_guest_leaves_with_the_open_door() {
    let mut desk = Desk::with("Desk", |setup| {
        setup.settings = open_for_a_moment(&setup.settings);
    })
    .await;
    let guest = Phone::new("Guest", &desk);
    let kept = Phone::new("Kept", &desk);
    let request = send(&mut desk, &guest, photos(0..1), Yes::default()).await;
    assert!(request.is_guest);
    desk.finished().await;
    send(&mut desk, &kept, photos(0..1), trusting()).await;
    desk.finished().await;
    let always = Standing::Known(Accept::Always);
    desk.regards(&kept.fingerprint(), always).await;
    desk.regards(&guest.fingerprint(), Standing::Unknown).await;

    desk.engine.configure(Settings {
        open_until: None,
        ..desk.settings.clone()
    });
    desk.is_told(&kept.fingerprint()).await;
    assert_eq!(guest.offer(text("spam")).await, Err(403));
    assert_eq!(kept.offer(text("hello")).await, Ok(None));
    let lists = std::fs::read_dir(desk.root.path().join("data/received"));
    assert_eq!(lists.unwrap().count(), 1, "nothing is kept about a guest");
}

#[tokio::test(flavor = "multi_thread")]
async fn reading_a_text_makes_nobody_known() {
    let mut desk = Desk::new("Desk").await;
    let stranger = Phone::new("Stranger", &desk);
    for content in ["first", "second"] {
        let read = async {
            let request = desk.request().await;
            desk.engine.accept(request.id, Yes::default());
        };
        let (answer, ()) = tokio::join!(stranger.offer(text(content)), read);
        assert_eq!(answer, Ok(None));
    }
    // Unless the user says so.
    desk.engine.set_accept(stranger.fingerprint(), Accept::Ask);
    desk.regards(&stranger.fingerprint(), Standing::Known(Accept::Ask))
        .await;
    assert_eq!(stranger.offer(text("third")).await, Ok(None));
}
