//! What is looked at before files leave: what is heavy, and what is secret. And
//! what is remembered afterwards.

use crate::desk::{Desk, ReceivingPhone, names_of};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use tetrapod::engine::bulk::Bulk;
use tetrapod::engine::memory::Outcome;
use tetrapod::engine::state::{Direction, Fate, Phase, Request, Wait};
use tetrapod::engine::{Failure, Post, Settings, Yes};
use tokio::time::timeout;

/// A Rust project with what cargo builds, a repository and a key.
fn project(desk: &Desk) -> PathBuf {
    desk.make(&[
        ("project/Cargo.toml", b"[package]"),
        ("project/src/main.rs", b"fn main() {}"),
        ("project/target/debug/project", &[0; 50_000]),
        // A key of a package for its own tests.
        ("project/target/debug/test/id_rsa", b"PRIVATE KEY"),
        ("project/.git/HEAD", b"ref"),
        // Not what cargo builds: there is no Cargo.toml beside it.
        ("project/docs/target/plan.txt", b"a plan"),
    ])
}

fn posted(paths: Vec<PathBuf>) -> Post {
    Post {
        paths,
        ..Post::default()
    }
}

/// What a computer is asked within a moment, if anything.
async fn asked_soon(desk: &mut Desk) -> Option<Request> {
    let soon = Duration::from_millis(700);
    timeout(soon, desk.request()).await.ok()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_built_stays_here_when_the_user_says_so() {
    let mut ada = Desk::new("Ada").await;
    let mut bob = Desk::new("Bob").await;
    let to = ada.meet(bob.port()).await.fingerprint;
    ada.engine.add(vec![project(&ada)]);
    ada.until("it is counted", |state| {
        state.parcel.files() == 6 && !state.parcel.is_counting()
    })
    .await;
    let bulk = ada.state.parcel.bulk();
    let kinds: Vec<_> = bulk.iter().map(|one| (one.bulk, one.files)).collect();
    assert_eq!(kinds, [(Bulk::Target, 2), (Bulk::Git, 1)]);
    assert_eq!(ada.state.parcel.secrets().count, 0, "a key of a package");

    for bulk in [Bulk::Target, Bulk::Git] {
        ada.engine.leave_out(bulk, true);
    }
    ada.until("only the work is left", |state| state.parcel.files() == 3)
        .await;
    assert_eq!(ada.state.parcel.bulk().len(), 2, "still told");
    ada.engine.send(to.clone());
    let request = bob.request().await;
    let names = [
        "project/Cargo.toml",
        "project/docs/target/plan.txt",
        "project/src/main.rs",
    ];
    let mut asked = names_of(&request);
    asked.sort();
    assert_eq!(asked, names);
    bob.engine.accept(request.id, Yes::default());
    assert!(ada.finished().await.is_whole());

    // The same again, from the memory: still without.
    ada.until("it is noted", |state| {
        !state.devices[0].exchanges.is_empty()
    })
    .await;
    let exchange = &ada.state.devices[0].exchanges[0];
    assert_eq!(exchange.without, [Bulk::Target, Bulk::Git]);
    assert_eq!(exchange.outcome, Outcome::Whole);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_never_leaves_before_its_name_was_read() {
    let mut ada = Desk::new("Ada").await;
    let mut bob = Desk::new("Bob").await;
    let to = ada.know(bob.port()).await;
    let site = ada.make(&[("site/.env", b"KEY=1"), ("site/index.html", b"<html>")]);
    ada.engine.add(vec![site.clone()]);
    ada.until("it is counted", |state| state.parcel.files() == 2)
        .await;
    ada.until("the key is seen", |state| {
        state.parcel.secrets().names == ["site/.env"]
    })
    .await;
    ada.engine.send(to.clone());
    ada.waits(Wait::Secrets).await;
    assert_eq!(ada.state.transfers[0].secrets.names, ["site/.env"]);
    assert_eq!(asked_soon(&mut bob).await, None, "nobody hears of it");

    // No: it is as if nothing had been sent.
    let id = ada.state.transfers[0].id;
    ada.engine.cancel(id);
    let over = ada.finished().await.phase;
    assert_eq!(over, Phase::Stopped(Failure::Cancelled));
    ada.until("it can go elsewhere", |state| {
        state.parcel.fate == Fate::Ready
    })
    .await;

    // Yes, for this one.
    ada.engine.post(to.clone(), posted(vec![site.clone()]));
    ada.waits(Wait::Secrets).await;
    let id = ada.state.transfers.last().unwrap().id;
    ada.engine.let_secrets_go(id);
    let request = bob.request().await;
    assert_eq!(names_of(&request).len(), 2);
    bob.engine.accept(request.id, Yes::default());
    assert!(ada.finished().await.is_whole());

    // The user has said so on the command line.
    fs::write(site.join(".env.local"), "KEY=2").unwrap();
    let post = Post {
        with_secrets: true,
        ..posted(vec![site])
    };
    ada.engine.post(to, post);
    bob.request().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_in_a_parcel_that_waits_is_asked_about_at_once_and_only_once() {
    let mut ada = Desk::new("Ada").await;
    let phone = ReceivingPhone::new("Phone", None).await;
    let to = ada.know(phone.handle.port()).await;
    let phone = phone.close().await;
    ada.engine.search();
    ada.until("it is away", |state| !state.devices[0].here)
        .await;
    let site = ada.make(&[("site/.env", b"KEY=1")]);
    ada.engine.post(to.clone(), posted(vec![site.clone()]));
    // While the user is here, not on the day when the phone comes back.
    ada.waits(Wait::Secrets).await;
    let id = ada.state.transfers[0].id;
    ada.engine.let_secrets_go(id);
    ada.waits(Wait::Away).await;

    // The answer is kept with the parcel. Another key was put there meanwhile.
    fs::write(site.join("id_ed25519"), "OPENSSH PRIVATE KEY").unwrap();
    let mut ada = Desk::at(ada.stop(), "Ada", |_| {}).await;
    ada.waits(Wait::Away).await;
    let mut phone = phone.open().await;
    ada.engine.search();
    ada.waits(Wait::Secrets).await;
    let secrets = &ada.state.transfers[0].secrets;
    assert_eq!(secrets.names, ["site/id_ed25519"], "the new one alone");
    ada.engine.let_secrets_go(id);
    let (files, _answer) = phone.offer().await;
    assert_eq!(files.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn exchanges_are_remembered_without_the_texts() {
    let mut ada = Desk::new("Ada").await;
    let mut bob = Desk::new("Bob").await;
    let to = ada.know(bob.port()).await;
    let path = ada.make(&[("a.txt", b"a")]);
    ada.engine.post(to.clone(), posted(vec![path.clone()]));
    let request = bob.request().await;
    bob.engine.accept(request.id, Yes::default());
    ada.finished().await;
    bob.finished().await;
    // Bob has the first one, and would not be asked about it.
    let other = ada.make(&[("b.txt", b"b")]);
    ada.engine.post(to.clone(), posted(vec![other]));
    let request = bob.request().await;
    bob.engine.refuse(request.id);
    ada.finished().await;
    ada.engine.send_text(to.clone(), "a secret".to_string());
    assert_eq!(ada.finished().await.phase, Phase::Done);

    ada.until("both are noted", |state| {
        state.devices[0].exchanges.len() == 2
    })
    .await;
    let told = &ada.state.devices[0].exchanges;
    assert_eq!(told[0].outcome, Outcome::Refused);
    assert_eq!(told[1].outcome, Outcome::Whole);
    assert_eq!(told[1].paths[0].0, path);
    bob.until("the other side too", |state| {
        state.devices[0].exchanges.len() == 1
    })
    .await;
    let came = &bob.state.devices[0].exchanges[0];
    assert_eq!(came.direction, Direction::Receiving);
    assert_eq!(came.paths[0].0, bob.downloads().join("a.txt"));

    let folder = ada.root.path().join("data/exchanges");
    let files = || fs::read_dir(&folder).map_or(0, |entries| entries.count());
    let mut ada = Desk::at(ada.stop(), "Ada", |_| {}).await;
    ada.until("after a restart", |state| {
        state.devices[0].exchanges.len() == 2
    })
    .await;
    ada.engine.clear_exchanges(to.clone());
    ada.until("cleared", |state| state.devices[0].exchanges.is_empty())
        .await;
    assert_eq!(files(), 0);
    ada.engine.put_exchanges_back();
    ada.until("back", |state| state.devices[0].exchanges.len() == 2)
        .await;

    // Switched off, nothing stays.
    ada.engine.configure(Settings {
        remembers: false,
        ..ada.settings.clone()
    });
    ada.until("forgotten", |state| state.devices[0].exchanges.is_empty())
        .await;
    assert_eq!(files(), 0);
    let other = ada.make(&[("c.txt", b"c")]);
    ada.engine.post(to, posted(vec![other]));
    let request = bob.request().await;
    bob.engine.accept(request.id, Yes::default());
    ada.finished().await;
    assert!(ada.state.devices[0].exchanges.is_empty());
}
