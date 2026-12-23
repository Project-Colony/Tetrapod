//! What a device that sends again and again finds: nothing doubled, nothing
//! replaced, and no more freedom than the user gave it.

use crate::desk::{Desk, Phone, Session, file, names_of, trusting};
use localsend::model::transfer::{FileDto, FileMetadata};
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tetrapod::engine::state::{
    Because, Here, Odd, Offer, OfferedFile, Phase, Request, Standing, Transfer,
};
use tetrapod::engine::{Accept, Door, Event, Failure, RESERVE, Rule, Settings, State, Yes};

/// A photo as a phone offers it, with its date.
pub fn photo(number: u8) -> FileDto {
    FileDto {
        metadata: Some(FileMetadata {
            modified: Some(format!("2026-12-{:02}T10:00:00Z", number + 1)),
            accessed: None,
        }),
        ..file(
            &number.to_string(),
            &format!("Camera/{number:02}.jpg"),
            content(number).len() as u64,
        )
    }
}

pub fn content(number: u8) -> String {
    format!("photo {number}")
}

pub fn photos(numbers: std::ops::Range<u8>) -> Vec<FileDto> {
    numbers.map(photo).collect()
}

fn files_of(request: &Request) -> &[OfferedFile] {
    match &request.offer {
        Offer::Files { files, .. } => files,
        Offer::Text(_) => panic!("a text"),
    }
}

pub fn count(request: &Request, here: Here) -> usize {
    let files = files_of(request).iter();
    files.filter(|file| file.here == here).count()
}

/// Sends every photo that was accepted, and says how many these were.
pub async fn upload(phone: &Phone, session: &Session) -> usize {
    for id in session.files.keys() {
        let number = id.parse().unwrap();
        phone.upload(session, id, content(number)).await.unwrap();
    }
    session.files.len()
}

/// Offers photos, which the user takes with `yes`. Gives what was asked.
pub async fn send(desk: &mut Desk, phone: &Phone, offered: Vec<FileDto>, yes: Yes) -> Request {
    let accept = async {
        let request = desk.request().await;
        desk.engine.accept(request.id, yes);
        request
    };
    let (session, request) = tokio::join!(phone.offer(offered), accept);
    upload(phone, &session.unwrap().unwrap()).await;
    request
}

/// Offers files that the user takes, and sends only some of them.
pub async fn send_part(
    desk: &mut Desk,
    phone: &Phone,
    offered: Vec<FileDto>,
    sent: &[&str],
    yes: Yes,
) -> Session {
    let accept = async {
        let request = desk.request().await;
        desk.engine.accept(request.id, yes);
    };
    let (session, ()) = tokio::join!(phone.offer(offered), accept);
    let session = session.unwrap().unwrap();
    for id in sent {
        let content = content(id.parse().unwrap());
        phone.upload(&session, id, content).await.unwrap();
    }
    session
}

/// Offers what comes in without a question.
pub async fn send_alone(desk: &mut Desk, phone: &Phone, offered: Vec<FileDto>) -> Transfer {
    let session = phone.offer(offered).await.unwrap().unwrap();
    upload(phone, &session).await;
    desk.event(|event| match event {
        Event::Asked(request) => panic!("asked: {request:?}"),
        Event::Finished(transfer) => Some(transfer.clone()),
        _ => None,
    })
    .await
}

/// Offers something that is asked about, and refuses it.
pub async fn ask(desk: &mut Desk, phone: &Phone, offered: Vec<FileDto>) -> Request {
    let refuse = async {
        let request = desk.request().await;
        desk.engine.refuse(request.id);
        request
    };
    let (answer, request) = tokio::join!(phone.offer(offered), refuse);
    assert_eq!(answer, Err(403));
    request
}

pub fn text(content: &str) -> Vec<FileDto> {
    vec![FileDto {
        file_type: "text/plain".to_string(),
        preview: Some(content.to_string()),
        ..file("1", "message.txt", content.len() as u64)
    }]
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_folder_twice_then_with_more_photos() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    send(&mut desk, &phone, photos(0..12), Yes::default()).await;
    let first = desk.finished().await;
    assert_eq!(first.files.done, 12);

    // Again: nothing is asked, nothing travels.
    assert_eq!(phone.offer(photos(0..12)).await, Ok(None));
    let count_told = desk
        .event(|event| match event {
            Event::NothingNew { count, .. } => Some(*count),
            _ => None,
        })
        .await;
    assert_eq!(count_told, 12);

    // With 14 more, which go into the same folder.
    let yes = Yes {
        completes: Some(true),
        ..Yes::default()
    };
    let request = send(&mut desk, &phone, photos(0..26), yes).await;
    assert_eq!(count(&request, Here::Already), 12);
    assert_eq!(count(&request, Here::New), 14);
    assert_eq!(names_of(&request)[0], "Camera/12.jpg", "the new ones first");
    let Offer::Files { old, .. } = &request.offer else {
        panic!();
    };
    assert_eq!((&*old[0].name, &*old[0].new), ("Camera", "Camera (1)"));
    assert!(!old[0].is_usual);
    let second = desk.finished().await;
    assert_eq!((second.files.done, second.files.total), (14, 14));
    assert_eq!(second.known, 12);
    assert_eq!(second.received, [desk.downloads().join("Camera")]);
    let all: Vec<_> = (0..26).map(|one| format!("Camera/{one:02}.jpg")).collect();
    assert_eq!(desk.received(), all);

    // Without a word about the folder, the next ones get a new one.
    send(&mut desk, &phone, photos(25..27), Yes::default()).await;
    desk.finished().await;
    assert!(desk.received().contains(&"Camera (1)/26.jpg".to_string()));
    assert_eq!(desk.received().len(), 27);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_photo_that_was_edited_or_deleted_here_comes_again() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    send(&mut desk, &phone, photos(0..4), Yes::default()).await;
    desk.finished().await;
    let camera = desk.downloads().join("Camera");
    fs::write(camera.join("01.jpg"), "edited!").unwrap();
    fs::remove_file(camera.join("02.jpg")).unwrap();

    let yes = Yes {
        completes: Some(true),
        ..Yes::default()
    };
    let request = send(&mut desk, &phone, photos(0..4), yes).await;
    assert_eq!(count(&request, Here::Already), 2);
    desk.finished().await;
    let read = |name: &str| fs::read_to_string(camera.join(name)).unwrap();
    assert_eq!(read("01.jpg"), "edited!");
    assert_eq!(read("01 (1).jpg"), content(1));
    assert_eq!(read("02.jpg"), content(2));

    // Without its date, the size is not enough.
    let undated = photos(0..4).into_iter();
    let undated = undated.map(|photo| FileDto {
        metadata: None,
        ..photo
    });
    let request = ask(&mut desk, &phone, undated.collect()).await;
    assert_eq!(count(&request, Here::New), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_files_with_a_tick_arrive() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    let some = |files| Yes {
        files: Some(files),
        ..Yes::default()
    };
    // The last number is not one of the offer.
    send(&mut desk, &phone, photos(0..4), some(vec![0, 2, 99])).await;
    assert_eq!(desk.finished().await.files.total, 2);
    assert_eq!(desk.received(), ["Camera/00.jpg", "Camera/02.jpg"]);

    // The two others are new, then the two that are here, taken again.
    let request = send(&mut desk, &phone, photos(0..4), some(vec![0, 1, 2, 3])).await;
    let names = names_of(&request);
    assert_eq!(names[..2], ["Camera/01.jpg", "Camera/03.jpg"]);
    assert_eq!(desk.finished().await.files.done, 4);
    assert_eq!(desk.received().len(), 6);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repository_never_comes_in() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    let hook = file("9", "Camera/.git/hooks/post-checkout", 7);
    let with_hook = |numbers| {
        let mut files = photos(numbers);
        files.push(hook.clone());
        files
    };
    // In a new folder, even when its box was ticked by some mistake.
    let all = Yes {
        files: Some(vec![0, 1, 2]),
        trust: Some(Accept::Always),
        ..Yes::default()
    };
    let request = send(&mut desk, &phone, with_hook(0..2), all).await;
    assert_eq!(count(&request, Here::Refused), 1);
    desk.finished().await;
    // In the same one, for this time and for good.
    for (numbers, habit) in [(2..3, None), (3..4, Some(true))] {
        desk.engine.set_accept(phone.fingerprint(), Accept::Ask);
        desk.regards(&phone.fingerprint(), Standing::Known(Accept::Ask))
            .await;
        let yes = Yes {
            completes: Some(true),
            habit,
            ..Yes::default()
        };
        send(&mut desk, &phone, with_hook(numbers), yes).await;
        desk.finished().await;
    }
    // Without a question, into the folder that it may always complete.
    desk.engine.set_accept(phone.fingerprint(), Accept::Always);
    desk.regards(&phone.fingerprint(), Standing::Known(Accept::Always))
        .await;
    let alone = send_alone(&mut desk, &phone, with_hook(4..5)).await;
    assert_eq!(alone.files.total, 1);
    let all: Vec<_> = (0..5).map(|one| format!("Camera/{one:02}.jpg")).collect();
    assert_eq!(desk.received(), all);

    // Alone, and at the top.
    for name in [".git/config", ".GIT/hooks/x"] {
        assert_eq!(phone.offer(vec![file("1", name, 1)]).await, Err(403));
        let why = desk
            .event(|event| match event {
                Event::TurnedAway { why, .. } => Some(why.clone()),
                _ => None,
            })
            .await;
        assert_eq!(why, Failure::OnlyRepository);
    }
    assert_eq!(desk.received(), all);
}

#[tokio::test(flavor = "multi_thread")]
async fn strange_names_are_shown_as_such() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    let offered = ["a.txt", ".bashrc", "photo\u{202E}gnp.exe"].map(|name| file(name, name, 1));
    let request = ask(&mut desk, &phone, offered.into()).await;
    let mut odd: Vec<_> = files_of(&request)
        .iter()
        .map(|file| (file.name.as_str(), file.odd))
        .collect();
    odd.sort_by_key(|(name, _)| *name);
    assert_eq!(
        odd,
        [
            (".bashrc", Some(Odd::Hidden)),
            ("a.txt", None),
            ("photognp.exe", Some(Odd::Renamed)),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_text_of_a_known_device_leaves_the_way_free() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    let stranger = Phone::new("Stranger", &desk);
    // Hidden behind a question, as long as it comes from anybody.
    let request = ask(&mut desk, &phone, text("hello")).await;
    assert_eq!(request.offer, Offer::Text("hello".into()));

    desk.engine.set_accept(phone.fingerprint(), Accept::Ask);
    desk.regards(&phone.fingerprint(), Standing::Known(Accept::Ask))
        .await;
    for content in ["first text", "second text"] {
        assert_eq!(phone.offer(text(content)).await, Ok(None));
        let read = desk
            .event(|event| match event {
                Event::Text { text, .. } => Some(text.to_string()),
                Event::Asked(_) => panic!("asked"),
                _ => None,
            })
            .await;
        assert_eq!(read, content);
    }
    // Nobody had to close anything before the next one can ask.
    ask(&mut desk, &stranger, photos(0..1)).await;
    assert_eq!(desk.received(), [""; 0]);
    let data = desk.root.path().join("data");
    let written = fs::read_dir(data)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    for path in written.filter(|path| path.is_file()) {
        assert!(
            !fs::read_to_string(&path).unwrap().contains("second text"),
            "{path:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn trust_has_an_end_and_two_limits() {
    let mut desk = Desk::with("Desk", |setup| {
        setup.settings.limit = 30;
        setup.settings.day_limit = 40;
    })
    .await;
    let phone = Phone::new("Phone", &desk);
    // Seen once, so that it can be let in.
    ask(&mut desk, &phone, photos(0..1)).await;
    let until = Accept::Until(SystemTime::now() + Duration::from_secs(3_600));
    desk.engine.set_accept(phone.fingerprint(), until);
    desk.regards(&phone.fingerprint(), Standing::Known(until))
        .await;

    // 7 bytes each: 14, then 35 at once, then 28 more than a day allows.
    send_alone(&mut desk, &phone, photos(0..2)).await;
    let other = desk.root.path().join("Other");
    fs::create_dir(&other).unwrap();
    let move_and_refuse = async {
        let request = desk.request().await;
        desk.engine.put_request_in(request.id, other.clone());
        desk.until("another folder", |state| {
            let request = state.request.as_ref();
            request.is_some_and(|request| match &request.offer {
                Offer::Files { folder, .. } => *folder == other,
                Offer::Text(_) => false,
            })
        })
        .await;
        desk.engine.refuse(request.id);
        [request, desk.state.request.clone().unwrap()]
    };
    let (_, asked) = tokio::join!(phone.offer(photos(2..7)), move_and_refuse);
    for request in asked {
        assert_eq!(request.because, Some(Because::Large), "said until the end");
    }
    let request = ask_again(&mut desk, &phone, photos(2..6)).await;
    assert_eq!(request.because, Some(Because::Day));
    send_alone(&mut desk, &phone, photos(2..3)).await;

    let soon = SystemTime::now() + Duration::from_millis(500);
    desk.engine
        .set_accept(phone.fingerprint(), Accept::Until(soon));
    let ask_again_now = Standing::Known(Accept::Ask);
    desk.regards(&phone.fingerprint(), ask_again_now).await;
    let request = ask(&mut desk, &phone, photos(3..4)).await;
    assert_eq!((request.because, request.problem), (None, None));
}

/// The same after two refusals, which silenced the device.
pub async fn ask_again(desk: &mut Desk, phone: &Phone, offered: Vec<FileDto>) -> Request {
    let is_silenced = |state: &State, is: bool| {
        let mut devices = state.devices.iter();
        let device = devices.find(|one| one.fingerprint == phone.fingerprint());
        device.is_some_and(|device| device.is_silenced == is)
    };
    desk.until("silent", |state| is_silenced(state, true)).await;
    desk.engine.listen_again(phone.fingerprint());
    desk.until("heard", |state| is_silenced(state, false)).await;
    ask(desk, phone, offered).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_in_doubt_has_no_way_around_the_question() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    send(&mut desk, &phone, photos(0..3), trusting()).await;
    desk.finished().await;
    // The rest of a transfer waits for the phone.
    let session = phone.offer(photos(3..5)).await.unwrap().unwrap();
    phone.upload(&session, "3", content(3)).await.unwrap();
    desk.until("one of two", |state| {
        let last = state.transfers.last();
        last.is_some_and(|last| last.files.total == 2 && last.files.done == 1)
    })
    .await;
    let id = desk.state.transfers.last().unwrap().id;
    desk.engine.cancel(id);
    desk.finished().await;

    let thief = Phone::new("Phone", &desk);
    // What is here already, a text, and more: all of it is asked about.
    let known = desk.root.path().join("data/received");
    let lists = || fs::read_dir(&known).unwrap().count();
    let before = lists();
    let request = send(&mut desk, &thief, photos(0..3), trusting()).await;
    assert_eq!(request.standing, Standing::Impostor { known_as: None });
    assert_eq!(count(&request, Here::Already), 0, "it learns nothing");
    desk.finished().await;
    assert_eq!(lists(), before, "nothing is kept about it");
    let request = ask(&mut desk, &thief, photos(0..3)).await;
    assert_eq!(request.standing, Standing::Impostor { known_as: None });
}

#[tokio::test(flavor = "multi_thread")]
async fn who_is_refused_twice_is_not_heard() {
    let mut desk = Desk::new("Desk").await;
    let first = Phone::new("Stranger", &desk);
    ask(&mut desk, &first, photos(0..1)).await;
    // Another certificate, from the same address.
    let second = Phone::new("Someone", &desk);
    ask(&mut desk, &second, photos(0..1)).await;
    let silenced = desk
        .event(|event| match event {
            Event::Silenced(peer) => Some(peer.name.clone()),
            _ => None,
        })
        .await;
    assert_eq!(silenced, "Someone");
    let third = Phone::new("Third", &desk);
    assert_eq!(third.offer(photos(0..1)).await, Err(403));

    // A known one is not refused for the address it has now.
    desk.engine.set_accept(first.fingerprint(), Accept::Ask);
    desk.regards(&first.fingerprint(), Standing::Known(Accept::Ask))
        .await;
    let request = ask(&mut desk, &first, photos(0..1)).await;
    assert_eq!(request.from.name, "Stranger", "the others made no noise");
    assert_eq!(first.offer(photos(0..1)).await, Err(403));
    ask_again(&mut desk, &first, photos(0..1)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_door_opens_for_a_moment_and_closes_after_a_restart_too() {
    let desk = Desk::with("Desk", |setup| {
        setup.settings.door = Door::Nobody;
    })
    .await;
    let phone = Phone::new("Phone", &desk);
    assert_eq!(phone.offer(photos(0..1)).await, Err(403));

    // As it is kept in the preferences.
    let settings = Settings {
        open_until: Some(SystemTime::now() + Duration::from_secs(300)),
        ..desk.settings.clone()
    };
    let root = desk.stop();
    let mut desk = Desk::at(root, "Desk", |setup| setup.settings = settings).await;
    let phone = Phone::new("Phone", &desk);
    ask(&mut desk, &phone, photos(0..1)).await;

    // Its last moment, without another word to the engine.
    let left = Duration::from_millis(400);
    desk.engine.configure(Settings {
        open_until: Some(SystemTime::now() + left),
        ..desk.settings.clone()
    });
    tokio::time::sleep(2 * left).await;
    let next = Phone::new("Next", &desk);
    assert_eq!(next.offer(photos(0..1)).await, Err(403));
    assert!(desk.state.request.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_for_a_device_and_one_for_a_kind() {
    let mut desk = Desk::new("Desk").await;
    let folder = |name: &str| {
        let path = desk.root.path().join(name);
        fs::create_dir(&path).unwrap();
        path
    };
    let (own, books, other) = (folder("Own"), folder("Books"), folder("Other"));
    let settings = Settings {
        rules: vec![Rule {
            extensions: "cbz".to_string(),
            folder: books.clone(),
        }],
        ..desk.settings.clone()
    };
    desk.engine.configure(settings);
    let phone = Phone::new("Phone", &desk);
    send(&mut desk, &phone, photos(0..1), trusting()).await;
    desk.finished().await;
    desk.engine.put_in(phone.fingerprint(), Some(own.clone()));
    desk.until("its folder", |state| {
        let phone = state.devices.first();
        phone.is_some_and(|phone| phone.folder.is_some())
    })
    .await;

    let numbered = |id: u8, name: &str| file(&id.to_string(), name, content(id).len() as u64);
    let offer = || {
        vec![
            numbered(1, "one.cbz"),
            numbered(2, "Series/two.cbz"),
            numbered(3, "a.txt"),
        ]
    };
    send_alone(&mut desk, &phone, offer()).await;
    assert!(books.join("one.cbz").is_file());
    assert!(own.join("Series/two.cbz").is_file());
    assert!(own.join("a.txt").is_file());

    // A disk that is not there is said, and nothing goes elsewhere.
    fs::remove_dir_all(&books).unwrap();
    let choose = async {
        let request = desk.request().await;
        let path = books.clone();
        assert_eq!(request.problem, Some(Failure::FolderMissing { path }));
        // The user picks one place for all, and says yes before the engine has
        // looked at it.
        *desk.place.slow.lock().unwrap() = Duration::from_millis(300);
        desk.engine.put_request_in(request.id, other.clone());
        desk.engine.accept(request.id, Yes::default());
    };
    let (session, ()) = tokio::join!(phone.offer(offer()), choose);
    upload(&phone, &session.unwrap().unwrap()).await;
    desk.finished().await;
    let mut names: Vec<PathBuf> = fs::read_dir(&other)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    names.sort();
    let expected = ["Series", "a.txt", "one.cbz"].map(|name| other.join(name));
    assert_eq!(names, expected);
    assert!(!books.exists());
}

/// The disk of the test has as much room as it says.
#[tokio::test(flavor = "multi_thread")]
async fn a_disk_that_fills_up_meanwhile_keeps_what_is_whole() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    *desk.place.room.lock().unwrap() = Some(RESERVE + 20);
    // Known before the user answers.
    let request = ask(&mut desk, &phone, photos(0..3)).await;
    let (needed, free) = (21, RESERVE + 20);
    assert_eq!(request.problem, Some(Failure::NoRoom { needed, free }));

    // Two of them fit.
    let yes = Yes {
        files: Some(vec![0, 1]),
        ..trusting()
    };
    let accept = async {
        let request = desk.request().await;
        desk.engine.accept(request.id, yes);
    };
    let (session, ()) = tokio::join!(phone.offer(photos(0..3)), accept);
    let session = session.unwrap().unwrap();
    phone.upload(&session, "0", content(0)).await.unwrap();
    *desk.place.room.lock().unwrap() = Some(RESERVE);
    assert!(phone.upload(&session, "1", content(1)).await.is_err());
    let over = desk.finished().await;
    assert!(matches!(over.phase, Phase::Stopped(Failure::NoRoom { .. })));
    assert_eq!(desk.received(), ["Camera/00.jpg"], "and no half file");

    // Even a trusted device has to wait for an answer now.
    let request = ask(&mut desk, &phone, photos(1..2)).await;
    assert!(matches!(request.problem, Some(Failure::NoRoom { .. })));
}

#[tokio::test(flavor = "multi_thread")]
async fn forgetting_a_device_forgets_what_it_sent() {
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("Phone", &desk);
    send(&mut desk, &phone, photos(0..2), Yes::default()).await;
    desk.finished().await;
    let lists = desk.root.path().join("data/received");
    assert_eq!(fs::read_dir(&lists).unwrap().count(), 1);
    // And one of which something is missing, that is cut by it.
    let session = send_part(&mut desk, &phone, photos(2..4), &["2"], Yes::default()).await;
    assert_eq!(fs::read_dir(&lists).unwrap().count(), 2);
    desk.regards(&phone.fingerprint(), Standing::Known(Accept::Ask))
        .await;
    desk.engine.forget(phone.fingerprint());
    desk.regards(&phone.fingerprint(), Standing::Unknown).await;
    assert_eq!(fs::read_dir(&lists).unwrap().count(), 0);
    let folders = desk.root.path().join("data/folders.json");
    assert_eq!(fs::read_to_string(&folders).unwrap(), "[]");
    // What still comes of it is not noted either.
    phone.upload(&session, "3", content(3)).await.unwrap();
    desk.finished().await;
    assert_eq!(fs::read_dir(&lists).unwrap().count(), 0);
    assert_eq!(fs::read_to_string(&folders).unwrap(), "[]");
    let request = ask(&mut desk, &phone, photos(0..2)).await;
    assert_eq!(count(&request, Here::New), 2);
    assert_eq!(desk.received().len(), 4, "the files stay");
}

/// A log that a test can read.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(line);
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A terminal shows the log, and a report is pasted in a page.
#[tokio::test(flavor = "multi_thread")]
async fn a_hostile_name_is_clean_wherever_it_is_written() {
    let log = Log::default();
    let writer = log.clone();
    let _ = tracing_subscriber::fmt()
        .with_env_filter("warn,tetrapod=trace")
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .try_init();
    let mut desk = Desk::new("Desk").await;
    let phone = Phone::new("\u{1b}[31mAda\u{202E}\n<a href='x'>b</a>", &desk);
    let evil = "a\u{1b}]0;x\u{7}\u{202E}\nfake.txt";
    // One that arrives, one that is damaged, one that is refused.
    let offered = vec![file("1", evil, 1), file("2", &format!("b{evil}"), 5)];
    let accept = async {
        let request = desk.request().await;
        desk.engine.accept(request.id, Yes::default());
        request
    };
    let (session, request) = tokio::join!(phone.offer(offered), accept);
    let session = session.unwrap().unwrap();
    phone.upload(&session, "1", "x").await.unwrap();
    assert!(phone.upload(&session, "2", "x").await.is_err());
    let over = desk.finished().await;
    ask(&mut desk, &phone, vec![file("1", evil, 7)]).await;
    desk.engine.report();
    let report = desk
        .event(|event| match event {
            Event::Report(text) => Some(text.to_string()),
            _ => None,
        })
        .await;

    let mut shown = names_of(&request);
    shown.extend([
        request.from.name.clone(),
        over.title,
        over.failures[0].name.clone(),
    ]);
    shown.extend(desk.received());
    shown.extend(desk.state.devices.iter().map(|device| device.name.clone()));
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    shown.extend(log.lines().chain(report.lines()).map(String::from));
    for text in shown {
        assert!(
            !text.contains(|c: char| c.is_control() || c == '\u{202E}'),
            "{text:?}"
        );
    }
    assert!(!log.contains("fake") && !report.contains("fake"));
}
