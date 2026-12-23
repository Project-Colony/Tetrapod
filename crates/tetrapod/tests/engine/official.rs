//! With LocalSend's own command line, which `LOCALSEND_CLI` names. It holds the
//! usual port, so these run one at a time: `--test-threads 1`.

use crate::desk::Desk;
use std::fs;
use std::process::{Child, Command, Stdio};
use tetrapod::engine::USUAL_PORT;
use tetrapod::engine::Yes;
use tetrapod::engine::state::{Offer, Phase};

/// The command line on a terminal of its own, with its files in `desk`.
fn localsend(desk: &Desk, arguments: &str) -> Child {
    let program = std::env::var("LOCALSEND_CLI").unwrap();
    Command::new("script")
        .args(["-qec", &format!("{program} {arguments}"), "/dev/null"])
        .env("XDG_CONFIG_HOME", desk.root.path().join("config"))
        .env("TERM", "xterm")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs localsend-cli, see LOCALSEND_CLI"]
async fn localsend_sends_to_tetrapod() {
    let mut desk = Desk::with("Desk", |setup| setup.settings.port = USUAL_PORT).await;
    let folder = desk.make(&[("Camera/1.jpg", b"one"), ("Camera/trip/2.jpg", b"two")]);
    let folder = folder.display();
    let mut cli = localsend(
        &desk,
        &format!("--alias Cli --port 53318 send --to 127.0.0.1 {folder}"),
    );
    let request = desk.request().await;
    assert_eq!(request.from.name, "Cli");
    desk.engine.accept(request.id, Yes::default());
    let got = desk.finished().await;
    assert_eq!((got.phase, got.files.done), (Phase::Done, 2));
    assert_eq!(desk.received(), ["Camera/1.jpg", "Camera/trip/2.jpg"]);
    assert!(cli.wait().unwrap().success());

    let mut cli = localsend(
        &desk,
        "--alias Cli --port 53318 send --to 127.0.0.1 --text hello",
    );
    let request = desk.request().await;
    assert_eq!(request.offer, Offer::Text("hello".into()));
    desk.engine.accept(request.id, Yes::default());
    assert!(cli.wait().unwrap().success());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs localsend-cli, see LOCALSEND_CLI"]
async fn tetrapod_sends_to_localsend() {
    let mut desk = Desk::new("Desk").await;
    // A device it accepts without a question: there is no hand on its keyboard.
    let config = desk.root.path().join("config/localsend-cli");
    fs::create_dir_all(&config).unwrap();
    let paired = format!(
        r#"{{"version": 1, "devices": {{"{}": {{"alias": "Desk", "channels": []}}}}}}"#,
        desk.fingerprint().as_str()
    );
    fs::write(config.join("paired-v2.json"), paired).unwrap();
    let destination = desk.downloads();
    let mut cli = localsend(
        &desk,
        &format!(
            "--alias Cli --port 53319 --destination {}",
            destination.display()
        ),
    );
    while std::net::TcpStream::connect("127.0.0.1:53319").is_err() {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }

    let to = desk.meet(53319).await;
    assert_eq!(to.name, "Cli");
    let file = desk.make(&[("photo.jpg", &[7; 300_000])]);
    let empty = desk.make(&[("empty.txt", b"")]);
    desk.send(&to.fingerprint, vec![file, empty]).await;
    let sent = desk.finished().await;
    assert_eq!((sent.phase, sent.files.done), (Phase::Done, 2));
    assert_eq!(desk.received(), ["empty.txt", "photo.jpg"]);
    let photo = fs::read(destination.join("photo.jpg")).unwrap();
    assert_eq!(photo, [7; 300_000]);

    desk.engine.send_text(to.fingerprint, "hello".to_string());
    assert_eq!(desk.finished().await.phase, Phase::Done);
    cli.kill().unwrap();
    cli.wait().unwrap();
}
