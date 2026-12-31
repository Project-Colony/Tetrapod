//! The program itself, as a terminal starts it: exit codes, and what it leaves
//! for the window. It runs in a home of its own, without a desktop and without
//! the system bus.

use crate::desk::{Desk, ReceivingPhone, names_of};
use localsend::http::server::common::save::FileUploadTarget;
use localsend::http::server::v2::{PrepareUploadDecisionV2, ServerEventV2};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tetrapod::engine::Yes;
use tetrapod::engine::state::Wait;
use tetrapod::engine::{Places, at_rest};
use tetrapod::instance::{self, Claim, Order};
use tetrapod::terminal::End;
use tokio::process::{Child, Command};
use tokio::time::timeout;

const LONG: Duration = Duration::from_secs(40);

/// Where the program finds its files.
struct Home {
    root: TempDir,
}

impl Home {
    /// One whose user knows these devices, by their ports.
    async fn knowing(ports: &[u16]) -> Self {
        let mut ada = Desk::new("Ada").await;
        for port in ports {
            ada.know(*port).await;
        }
        let known = ada.stop();
        let home = Self {
            root: tempfile::tempdir().unwrap(),
        };
        fs::create_dir_all(home.data()).unwrap();
        fs::create_dir(home.runtime()).unwrap();
        for name in ["identity.json", "known.json"] {
            fs::copy(known.path().join("data").join(name), home.data().join(name)).unwrap();
        }
        home
    }

    fn data(&self) -> PathBuf {
        self.root.path().join("share/Colony/Tetrapod")
    }

    fn runtime(&self) -> PathBuf {
        self.root.path().join("run")
    }

    fn outbox(&self) -> Vec<String> {
        let entries = fs::read_dir(self.data().join("outbox"));
        let names = entries.into_iter().flatten();
        let mut names: Vec<String> = names
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn file(&self, name: &str, content: &str) -> PathBuf {
        let path = self.root.path().join(name);
        fs::write(&path, content).unwrap();
        path
    }

    fn start(&self, arguments: &[&str], files: &[&Path]) -> Child {
        let root = self.root.path();
        Command::new(env!("CARGO_BIN_EXE_tetrapod"))
            .args(arguments)
            .args(files)
            .env_clear()
            .env("HOME", root)
            .env("XDG_DATA_HOME", root.join("share"))
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("XDG_RUNTIME_DIR", self.runtime())
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nowhere")
            .env("LC_ALL", "en_US.UTF-8")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap()
    }

    /// The exit code, with everything it said.
    async fn run(&self, arguments: &[&str], files: &[&Path]) -> (i32, String) {
        end_of(self.start(arguments, files)).await
    }
}

async fn end_of(program: Child) -> (i32, String) {
    let ended = timeout(LONG, program.wait_with_output()).await;
    let output = ended.expect("it never ends").unwrap();
    let said = [output.stdout, output.stderr].concat();
    (
        output.status.code().unwrap(),
        String::from_utf8(said).unwrap(),
    )
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the program, which calls the devices of the network"]
async fn each_end_of_a_send_has_its_code() {
    let mut bob = Desk::new("Bob").await;
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let twin = ReceivingPhone::new("Twin", None).await;
    let other = ReceivingPhone::new("Twin", None).await;
    let ports = [
        bob.port(),
        phone.handle.port(),
        twin.handle.port(),
        other.handle.port(),
    ];
    let home = Home::knowing(&ports).await;
    let (a, b) = (home.file("a.txt", "a"), home.file("b.txt", "b"));

    let sending = home.start(&["send", "--to", "bob"], &[&a, &b]);
    let request = bob.request().await;
    assert_eq!(names_of(&request), ["a.txt", "b.txt"]);
    bob.engine.accept(request.id, Yes::default());
    let (code, said) = end_of(sending).await;
    assert_eq!(code, 0, "{said}");
    assert_eq!(said, "2 files sent to Bob\n");
    assert_eq!(bob.received(), ["a.txt", "b.txt"]);

    // Bob has it: nobody is asked.
    let (code, said) = home.run(&["send", "--to", "Bob"], &[&a]).await;
    assert_eq!(code, 0, "{said}");

    let c = home.file("c.txt", "c");
    let sending = home.start(&["send", "--to", "Bob"], &[&c]);
    let request = bob.request().await;
    bob.engine.refuse(request.id);
    let (code, said) = end_of(sending).await;
    assert_eq!(code, 2, "{said}");

    let (code, said) = home.run(&["send", "--to", "Tom"], &[&a]).await;
    assert_eq!(code, 3, "{said}");
    let (code, said) = home.run(&["send", "--to", "Twin"], &[&a]).await;
    assert_eq!(code, 5, "{said}");
    assert_eq!(said.lines().count(), 3, "with the code of each: {said}");

    // Passwords leave only when the command says so.
    let env = home.file(".env", "KEY=1");
    for flags in [&["--to", "Bob"][..], &["--to", "Bob", "--later"]] {
        let (code, said) = home.run(&[&["send"], flags].concat(), &[&env]).await;
        assert_eq!(code, 1, "{said}");
        assert!(said.contains("\n  .env\n"), "{said}");
        assert_eq!(home.outbox(), [""; 0], "it does not leave after all");
    }
    let sending = home.start(&["send", "--yes-secrets", "--to", "Bob"], &[&env]);
    let request = bob.request().await;
    bob.engine.accept(request.id, Yes::default());
    let (code, said) = end_of(sending).await;
    assert_eq!(code, 0, "{said}");

    // Its user takes one file of the two.
    let sending = home.start(&["send", "--to", "Phone"], &[&a, &b]);
    let (files, answer) = phone.offer().await;
    let one = [files[0].id.clone()].into();
    answer.send(PrepareUploadDecisionV2::Accept(one)).unwrap();
    let place = home.root.path().join("arrived.txt");
    let saving = async {
        loop {
            if let Some(ServerEventV2::FileUpload { target_tx, .. }) = phone.events.recv().await {
                let (result_tx, saved) = tokio::sync::oneshot::channel();
                let target = FileUploadTarget::Path {
                    path: place.clone(),
                    result_tx,
                    progress_tx: None,
                };
                assert!(target_tx.send(target).is_ok());
                return saved.await.unwrap();
            }
        }
    };
    assert!(timeout(LONG, saving).await.unwrap().is_ok());
    let (code, said) = end_of(sending).await;
    assert_eq!(code, 4, "{said}");
    assert_eq!(fs::read_to_string(place).unwrap(), "a");
    assert_eq!(home.outbox(), [""; 0]);

    phone.close().await;
    let start = Instant::now();
    let (code, said) = home.run(&["send", "--to", "Phone"], &[&a]).await;
    assert_eq!(code, 3, "{said}");
    assert!(start.elapsed() < Duration::from_secs(20), "a script waits");
    assert_eq!(home.outbox(), [""; 0], "it is not sent later after all");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the program, which calls the devices of the network"]
async fn what_waits_is_on_the_disk_or_the_command_fails() {
    let phone = ReceivingPhone::new("Phone", None).await;
    let home = Home::knowing(&[phone.handle.port()]).await;
    phone.close().await;
    let a = home.file("a.txt", "a");
    let later = ["send", "--later", "--to", "Phone"];

    let in_the_way = home.data().join("outbox");
    fs::write(&in_the_way, "").unwrap();
    let (code, said) = home.run(&later, &[&a]).await;
    assert_eq!(code, 1, "{said}");
    assert!(said.starts_with("Nothing is waiting for Phone."), "{said}");
    fs::remove_file(&in_the_way).unwrap();

    let (code, said) = home.run(&later, &[&a]).await;
    assert_eq!(code, 0, "{said}");
    assert_eq!(home.outbox(), ["1.json"]);
    let kept = at_rest(&Places::inside(&home.data()));
    assert_eq!(kept.transfers[0].files.total, 1, "listed");

    // For the window: a parcel that cannot be read, and the one above.
    fs::write(in_the_way.join("6.json"), "{").unwrap();
    let (code, _) = home.run(&["send", "--to", "Phone"], &[&a]).await;
    assert_eq!(code, 3);
    assert_eq!(home.outbox(), ["1.json", "6.json"]);

    let (code, said) = home.run(&["status"], &[]).await;
    assert_eq!(code, 0);
    assert!(said.starts_with("Tetrapod is not running."), "{said}");
    assert!(said.contains("Phone, known\n"), "{said}");
    assert!(said.contains("Phone: a.txt"), "{said}");
}

/// A terminal waits for a phone that was cut, and the user opens the window.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the program, which calls the devices of the network"]
async fn the_window_takes_over_what_a_terminal_waits_for() {
    let mut phone = ReceivingPhone::new("Phone", None).await;
    let home = Home::knowing(&[phone.handle.port()]).await;
    let a = home.file("a.txt", "a");
    let sending = home.start(&["send", "--to", "Phone"], &[&a]);
    let (files, answer) = phone.offer().await;
    let all = files.into_iter().map(|file| file.id).collect();
    answer.send(PrepareUploadDecisionV2::Accept(all)).unwrap();

    // As long as it travels, the window waits.
    let folder = home.runtime();
    let claim = move || instance::claim(&folder, &Order::Show).unwrap();
    let claim = async || tokio::task::spawn_blocking(claim.clone()).await.unwrap();
    assert!(matches!(claim().await, Claim::Busy));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(matches!(claim().await, Claim::Busy), "it was cut for that");
    phone.close().await;
    let start = Instant::now();
    let mut orders = loop {
        if let Claim::First(orders) = claim().await {
            break orders;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "it never leaves");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };

    let asked = timeout(LONG, orders.next()).await.unwrap().unwrap();
    let kept = at_rest(&Places::inside(&home.data())).transfers;
    assert_eq!(kept[0].wait(), Some(Wait::Cut), "on the disk");
    let follow = Order::Follow {
        parcel: kept[0].id,
        was_heard: true,
    };
    assert_eq!(asked.order, follow);
    asked.line.end(End::Partly, "from the window".to_string());
    let (code, said) = end_of(sending).await;
    assert_eq!((code, said.trim()), (4, "from the window"));
}
