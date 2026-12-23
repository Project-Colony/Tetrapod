//! A computer with Tetrapod, and a phone that speaks the protocol by hand, both
//! on 127.0.0.1.

use futures_util::future::BoxFuture;
use futures_util::stream::{self, BoxStream};
use localsend::crypto::cert::{SelfSignedCert, generate_self_signed};
use localsend::http::client::{ClientError, LsHttpClientV2};
use localsend::http::dto_v2::{PrepareUploadRequestDtoV2, RegisterDtoV2};
use localsend::http::server::v2::{PrepareUploadDecisionV2, ServerEventV2};
use localsend::http::server::{self, ServerConfigV2, ServerHandle, TlsConfig};
use localsend::http::state::ClientInfo;
use localsend::model::discovery::{DeviceType, ProtocolType};
use localsend::model::transfer::FileDto;
use localsend::reqwest::Body;
use std::collections::HashMap;
use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;
use tetrapod::engine::computer::{self, Computer};
use tetrapod::engine::network::{Card, CardKind};
use tetrapod::engine::outbox::Rhythm;
use tetrapod::engine::state::{Offer, Peer, Phase, Reception, Request, Standing, Transfer, Wait};
use tetrapod::engine::{
    Accept, Engine, Event, Fingerprint, Places, Settings, Setup, State, Update, Updates, Yes,
};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, mpsc, oneshot, watch};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

/// Nothing here takes longer, even on a busy machine.
const LONG: Duration = Duration::from_secs(120);

/// The network, the firewall and the sleep of a computer, as a test wants
/// them. The real ones are never asked.
#[derive(Debug, Default)]
pub struct Place {
    pub cards: Mutex<Vec<Card>>,
    pub zone: Mutex<Option<String>>,
    /// How long firewalld takes for its next answer. Those after it come at once.
    pub zone_late: Mutex<Duration>,
    pub wakes: Arc<Notify>,
    /// Those who keep it awake now, and how many times it was asked.
    pub awake: Arc<AtomicUsize>,
    pub asked_awake: AtomicUsize,
    /// What is free on every disk. The truth when it is not said.
    pub room: Mutex<Option<u64>>,
    /// How long it takes to know, as on a disk that wakes up.
    pub slow: Mutex<Duration>,
}

/// Lets go of the computer when it is dropped.
struct Awake(Arc<AtomicUsize>);

impl Drop for Awake {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Place {
    /// On the loopback, as if 127.0.0.1 were another computer.
    pub fn connect(&self) {
        self.connect_to(Ipv4Addr::new(127, 0, 0, 2), 8);
    }

    pub fn connect_to(&self, address: Ipv4Addr, prefix: u8) {
        *self.cards.lock().unwrap() = vec![Card {
            name: "eth0".to_string(),
            address,
            prefix,
            kind: CardKind::Wired,
        }];
    }

    pub fn run_firewalld(&self) {
        *self.zone.lock().unwrap() = Some("public".to_string());
    }
}

impl Computer for Place {
    fn cards(&self) -> Vec<Card> {
        self.cards.lock().unwrap().clone()
    }

    fn zone_of(&self, _card: String) -> BoxFuture<'static, Option<String>> {
        let zone = self.zone.lock().unwrap().clone();
        let late = std::mem::take(&mut *self.zone_late.lock().unwrap());
        Box::pin(async move {
            tokio::time::sleep(late).await;
            zone
        })
    }

    fn wakes(&self) -> BoxStream<'static, ()> {
        let wakes = self.wakes.clone();
        Box::pin(stream::unfold(wakes, |wakes| async {
            wakes.notified().await;
            Some(((), wakes))
        }))
    }

    fn stay_awake(&self) -> BoxFuture<'static, Option<computer::Awake>> {
        self.asked_awake.fetch_add(1, Ordering::SeqCst);
        let awake = self.awake.clone();
        Box::pin(async move {
            awake.fetch_add(1, Ordering::SeqCst);
            Some(Box::new(Awake(awake)) as computer::Awake)
        })
    }

    fn downloads(&self) -> PathBuf {
        unreachable!("the settings of the tests have a folder")
    }

    fn room(&self, folder: &Path) -> Option<u64> {
        let said = *self.room.lock().unwrap();
        let slow = *self.slow.lock().unwrap();
        std::thread::sleep(slow);
        said.or_else(|| fs4::available_space(folder).ok())
    }
}

pub struct Desk {
    pub engine: Engine,
    pub place: Arc<Place>,
    updates: Updates,
    pub state: State,
    events: Vec<Event>,
    pub root: TempDir,
    pub settings: Settings,
    _taken: Option<std::net::TcpListener>,
}

impl Desk {
    pub async fn new(name: &str) -> Self {
        Self::with(name, |_| {}).await
    }

    /// One that nobody can call, as behind a firewall: the others are only
    /// reached where the test says, for instance through a [`Cable`].
    pub async fn behind_a_firewall(root: TempDir, name: &str) -> Self {
        let taken = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        let mut desk = Self::at(root, name, |setup| setup.settings.port = port).await;
        desk._taken = Some(taken);
        desk
    }

    pub async fn with(name: &str, change: impl FnOnce(&mut Setup)) -> Self {
        let root = tempfile::tempdir().unwrap();
        Self::at(root, name, change).await
    }

    /// Starts Tetrapod with the files in `root`, as after a restart.
    pub async fn at(root: TempDir, name: &str, change: impl FnOnce(&mut Setup)) -> Self {
        let mut desk = Self::closed(root, name, change);
        desk.until("the port is open", |state| {
            !matches!(state.reception, Reception::Starting)
        })
        .await;
        desk
    }

    fn closed(root: TempDir, name: &str, change: impl FnOnce(&mut Setup)) -> Self {
        let downloads = root.path().join("Downloads");
        fs::create_dir_all(&downloads).unwrap();
        let settings = Settings {
            name: Some(name.to_string()),
            folder: Some(downloads),
            port: 0,
            ..Settings::default()
        };
        let place = Arc::new(Place::default());
        let places = Places::inside(&root.path().join("data"));
        let mut setup = Setup::new(places, settings, place.clone());
        setup.patience.search = Duration::from_millis(100);
        setup.patience.outbox = Rhythm {
            ask: Duration::from_millis(200),
            pauses: [100, 200, 400].map(Duration::from_millis),
            resume: Duration::from_millis(50),
            busy: Duration::from_millis(200),
            blocked: Duration::from_millis(200),
            ..Rhythm::default()
        };
        // Each on its own, or the tests would find each other, or a LocalSend
        // that runs on this machine.
        static OTHERS_PORT: AtomicU16 = AtomicU16::new(20_000);
        setup.others_port = OTHERS_PORT.fetch_add(1, Ordering::Relaxed);
        change(&mut setup);
        let settings = setup.settings.clone();
        let (engine, updates) = Engine::start(setup).unwrap();
        Self {
            engine,
            place,
            updates,
            state: State::default(),
            events: Vec::new(),
            root,
            settings,
            _taken: None,
        }
    }

    pub fn stop(self) -> TempDir {
        drop(self.engine);
        self.root
    }

    /// The program is killed: it says and writes nothing more.
    pub fn crash(self) -> TempDir {
        std::mem::forget(self.engine);
        self.root
    }

    pub fn port(&self) -> u16 {
        match self.state.reception {
            Reception::Open { port } => port,
            _ => panic!("{:?}", self.state.reception),
        }
    }

    pub fn fingerprint(&self) -> Fingerprint {
        self.state.me.fingerprint.clone().unwrap()
    }

    pub fn downloads(&self) -> PathBuf {
        self.root.path().join("Downloads")
    }

    /// Everything in the download folder, hidden folders included.
    pub fn received(&self) -> Vec<String> {
        let folder = self.downloads();
        let mut names = tree(&folder, &folder);
        names.sort();
        names
    }

    async fn hear(&mut self) {
        match self.updates.next().await.expect("the engine stopped") {
            Update::State(state) => self.state = *state,
            Update::Event(event) => self.events.push(*event),
        }
    }

    pub async fn until(&mut self, what: &str, reached: impl Fn(&State) -> bool) {
        let waiting = async {
            while !reached(&self.state) {
                self.hear().await;
            }
        };
        if timeout(LONG, waiting).await.is_err() {
            panic!("never: {what}\n{:#?}\n{:#?}", self.state, self.events);
        }
    }

    /// The first event that `pick` wants. Those before it are forgotten.
    pub async fn event<T>(&mut self, pick: impl Fn(&Event) -> Option<T>) -> T {
        let waiting = async {
            loop {
                while !self.events.is_empty() {
                    if let Some(found) = pick(&self.events.remove(0)) {
                        return found;
                    }
                }
                self.hear().await;
            }
        };
        match timeout(LONG, waiting).await {
            Ok(found) => found,
            Err(_) => panic!("the event never came\n{:#?}", self.state),
        }
    }

    pub async fn request(&mut self) -> Request {
        self.event(|event| match event {
            Event::Asked(request) => Some(request.clone()),
            _ => None,
        })
        .await
    }

    /// A transfer that goes on with what the user had accepted.
    pub async fn goes_on(&mut self) -> Transfer {
        self.event(|event| match event {
            Event::AcceptedAlone { transfer, goes_on } => {
                assert!(goes_on);
                Some(transfer.clone())
            }
            Event::Asked(request) => panic!("asked: {request:?}"),
            _ => None,
        })
        .await
    }

    pub async fn finished(&mut self) -> Transfer {
        self.event(|event| match event {
            Event::Finished(transfer) => Some(transfer.clone()),
            _ => None,
        })
        .await
    }

    /// Makes the device that listens on `port` a known one.
    pub async fn know(&mut self, port: u16) -> Fingerprint {
        let peer = self.meet(port).await.fingerprint;
        self.engine.set_accept(peer.clone(), Accept::Ask);
        self.regards(&peer, Standing::Known(Accept::Ask)).await;
        peer
    }

    /// Waits until the last transfer waits for this reason.
    pub async fn waits(&mut self, wait: Wait) {
        self.until(&format!("it waits: {wait:?}"), |state| {
            is_in(state, &Phase::Waiting(wait))
        })
        .await;
    }

    /// Finds the device that listens on `port` of this machine.
    pub async fn meet(&mut self, port: u16) -> Peer {
        self.engine.add_address(format!("127.0.0.1:{port}"));
        self.event(|event| match event {
            Event::Added { peer, .. } => Some(peer.clone()),
            Event::NotFound { why, .. } => panic!("not found: {why:?}"),
            _ => None,
        })
        .await
    }

    /// Waits until the engine has heard everything that it was told. It listens
    /// to the network at the same time, in no order. `known` is any known device.
    pub async fn is_told(&mut self, known: &Fingerprint) {
        const SEAT: u8 = 7;
        self.engine.sit(known.clone(), SEAT);
        self.until("another seat", |state| {
            let mut devices = state.devices.iter();
            devices.any(|device| device.fingerprint == *known && device.seat == Some(SEAT))
        })
        .await;
    }

    /// Waits until `device` has this standing.
    pub async fn regards(&mut self, device: &Fingerprint, standing: Standing) {
        self.until("the standing", |state| {
            let mut devices = state.devices.iter();
            let found = devices.find(|other| other.fingerprint == *device);
            found.is_some_and(|device| device.standing == standing)
        })
        .await;
    }

    /// Makes a file or a folder with files in the home of this computer.
    pub fn make(&self, files: &[(&str, &[u8])]) -> PathBuf {
        let home = self.root.path().join("home");
        for (name, content) in files {
            let path = home.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let first = files[0].0.split('/').next().unwrap();
        home.join(first)
    }

    /// Chooses `paths` and sends them.
    pub async fn send(&mut self, to: &Fingerprint, paths: Vec<PathBuf>) {
        self.engine.clear();
        self.engine.add(paths);
        self.until("the parcel is counted", |state| {
            !state.parcel.items.is_empty() && !state.parcel.is_counting()
        })
        .await;
        self.engine.send(to.clone());
    }
}

fn tree(root: &Path, folder: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && !path.is_symlink() {
            let inside = tree(root, &path);
            if inside.is_empty() {
                names.push(format!("{}/", relative(root, &path)));
            }
            names.extend(inside);
        } else {
            names.push(relative(root, &path));
        }
    }
    names
}

fn relative(root: &Path, path: &Path) -> String {
    let inside = path.strip_prefix(root).unwrap();
    inside.to_string_lossy().replace('\\', "/")
}

/// Whether the last transfer is in this phase.
pub fn is_in(state: &State, phase: &Phase) -> bool {
    let last = state.transfers.last();
    last.is_some_and(|transfer| transfer.phase == *phase)
}

pub fn names_of(request: &Request) -> Vec<String> {
    match &request.offer {
        Offer::Files { files, .. } => files.iter().map(|file| file.name.clone()).collect(),
        Offer::Text(_) => panic!("a text"),
    }
}

/// A transfer that was accepted.
#[derive(Debug, PartialEq)]
pub struct Session {
    pub id: String,
    /// What each accepted file needs to be uploaded.
    pub files: HashMap<String, String>,
}

/// A device that says exactly what it is told to, true or not.
pub struct Phone {
    identity: SelfSignedCert,
    /// The fingerprint it says it has.
    claimed: String,
    name: String,
    client: LsHttpClientV2,
    port: u16,
}

/// Yes, and no question the next time.
pub fn trusting() -> Yes {
    Yes {
        trust: Some(Accept::Always),
        ..Yes::default()
    }
}

pub fn file(id: &str, name: &str, size: u64) -> FileDto {
    FileDto {
        id: id.to_string(),
        file_name: name.to_string(),
        size,
        file_type: "application/octet-stream".to_string(),
        sha256: None,
        preview: None,
        metadata: None,
    }
}

impl Phone {
    /// A phone that sends to `desk`.
    pub fn new(name: &str, desk: &Desk) -> Self {
        Self::to(name, &desk.fingerprint(), desk.port())
    }

    pub fn to(name: &str, device: &Fingerprint, port: u16) -> Self {
        let identity = generate_self_signed().unwrap();
        let client = LsHttpClientV2::try_new(
            &identity.private_key_pem,
            &identity.certificate_pem,
            Some(device.as_str().to_string()),
            None,
        )
        .unwrap();
        Self {
            claimed: identity.fingerprint.clone(),
            identity,
            name: name.to_string(),
            client,
            port,
        }
    }

    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint::parse(&self.identity.fingerprint).unwrap()
    }

    /// Finds this computer again, on the port that it has now.
    pub fn follow(&mut self, desk: &Desk) {
        self.port = desk.port();
    }

    /// Leaves a transfer before its end.
    pub async fn cancel(&self, session: &Session) {
        let host = "127.0.0.1";
        let cancel = self
            .client
            .cancel(ProtocolType::Https, host, self.port, &session.id);
        assert!(cancel.await.is_ok());
    }

    pub fn rename(&mut self, name: &str) {
        self.name = name.to_string();
    }

    /// Says it is `other`.
    pub fn claim(&mut self, other: &Self) {
        self.claimed = other.claimed.clone();
    }

    fn info(&self) -> RegisterDtoV2 {
        RegisterDtoV2 {
            alias: self.name.clone(),
            version: "2.2".to_string(),
            device_model: Some("Samsung".to_string()),
            device_type: Some(DeviceType::Mobile),
            fingerprint: self.claimed.clone(),
            port: 9,
            protocol: ProtocolType::Https,
            download: false,
        }
    }

    /// Answers the call of the desk, and says how it can be reached.
    pub async fn register(&self, protocol: ProtocolType, port: u16) {
        let info = RegisterDtoV2 {
            protocol,
            port,
            ..self.info()
        };
        let answer = self
            .client
            .register(ProtocolType::Https, "127.0.0.1", self.port, info);
        assert!(answer.await.is_ok());
    }

    pub async fn offer(&self, files: Vec<FileDto>) -> Result<Option<Session>, u16> {
        let files = files
            .into_iter()
            .map(|file| (file.id.clone(), file))
            .collect();
        let asking = self.client.prepare_upload(
            ProtocolType::Https,
            "127.0.0.1",
            self.port,
            None,
            PrepareUploadRequestDtoV2 {
                info: self.info(),
                files,
            },
            None,
            CancellationToken::new(),
        );
        let result = timeout(LONG, asking).await.expect("an answer");
        match result {
            Ok(result) => Ok(result.response.map(|session| Session {
                id: session.session_id,
                files: session.files,
            })),
            Err(error) => Err(status(error)),
        }
    }

    pub async fn upload(
        &self,
        session: &Session,
        id: &str,
        body: impl Into<Body>,
    ) -> Result<(), u16> {
        self.client
            .upload(
                ProtocolType::Https,
                "127.0.0.1",
                self.port,
                None,
                &session.id,
                id,
                &session.files[id],
                body.into(),
                CancellationToken::new(),
            )
            .await
            .map_err(status)
    }
}

/// The status of a refusal, 0 when the connection broke.
fn status(error: ClientError) -> u16 {
    match error {
        ClientError::StatusCode(error) => error.status,
        _ => 0,
    }
}

/// A phone that receives, with what its user would do.
pub struct ReceivingPhone {
    name: String,
    identity: SelfSignedCert,
    pub handle: ServerHandle,
    pub events: mpsc::Receiver<ServerEventV2>,
    pub stop: oneshot::Sender<()>,
}

impl ReceivingPhone {
    pub async fn new(name: &str, pin: Option<&str>) -> Self {
        Self::on(0, name, pin).await
    }

    pub async fn on(port: u16, name: &str, pin: Option<&str>) -> Self {
        Self::with(generate_self_signed().unwrap(), port, name, pin).await
    }

    /// Closes its application. Gives what opens it again.
    pub async fn close(self) -> ClosedPhone {
        let port = self.handle.port();
        drop(self.stop);
        self.handle.wait_stopped().await;
        ClosedPhone {
            port,
            name: self.name,
            identity: self.identity,
        }
    }

    async fn with(identity: SelfSignedCert, port: u16, name: &str, pin: Option<&str>) -> Self {
        let (stop, stopped) = oneshot::channel();
        let (event_tx, events) = mpsc::channel(64);
        let handle = server::start_with_port(
            port,
            Some(TlsConfig {
                cert: identity.certificate_pem.clone(),
                private_key: identity.private_key_pem.clone(),
            }),
            ClientInfo {
                alias: name.to_string(),
                version: "2.2".to_string(),
                device_model: Some("Samsung".to_string()),
                device_type: Some(DeviceType::Mobile),
                token: identity.fingerprint.clone(),
            },
            None,
            Some(ServerConfigV2 {
                pin: pin.map(str::to_string),
                verify_checksums: false,
                event_tx,
            }),
            Default::default(),
            stopped,
        )
        .await
        .unwrap();
        Self {
            name: name.to_string(),
            identity,
            handle,
            events,
            stop,
        }
    }

    /// The next offer, with the channel for the answer.
    pub async fn offer(&mut self) -> (Vec<FileDto>, oneshot::Sender<PrepareUploadDecisionV2>) {
        loop {
            match self.events.recv().await.unwrap() {
                ServerEventV2::PrepareUpload {
                    files, decision_tx, ..
                } => {
                    let mut files: Vec<FileDto> = files.into_values().collect();
                    files.sort_by(|a, b| a.file_name.cmp(&b.file_name));
                    return (files, decision_tx);
                }
                _ => continue,
            }
        }
    }
}

/// A phone in a pocket: nothing listens on its port.
pub struct ClosedPhone {
    pub port: u16,
    name: String,
    identity: SelfSignedCert,
}

impl ClosedPhone {
    pub async fn open(self) -> ReceivingPhone {
        ReceivingPhone::with(self.identity, self.port, &self.name, None).await
    }
}

/// The network between a computer and a device, which can be cut. What goes
/// through it is encrypted, so it only counts the connections.
pub struct Cable {
    pub port: u16,
    pub opened: Arc<AtomicUsize>,
    state: Arc<watch::Sender<Carries>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Carries {
    All,
    Nothing,
    /// Connections are taken, and nobody answers: a phone that sleeps.
    Silence,
}

impl Cable {
    pub async fn to(device: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(watch::Sender::new(Carries::All));
        let opened = Arc::<AtomicUsize>::default();
        let (states, count) = (state.clone(), opened.clone());
        tokio::spawn(async move {
            while let Ok((near, _)) = listener.accept().await {
                count.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(carry(near, device, states.subscribe()));
            }
        });
        Self {
            port,
            opened,
            state,
        }
    }

    pub fn cut(&self) {
        self.state.send_replace(Carries::Nothing);
    }

    pub fn stall(&self) {
        self.state.send_replace(Carries::Silence);
    }

    pub fn mend(&self) {
        self.state.send_replace(Carries::All);
    }
}

async fn carry(mut near: TcpStream, device: u16, mut state: watch::Receiver<Carries>) {
    if *state.borrow() == Carries::All {
        let Ok(mut far) = TcpStream::connect(("127.0.0.1", device)).await else {
            return;
        };
        // As both ends do: without it, each small file waits for 40 ms.
        for end in [&near, &far] {
            end.set_nodelay(true).unwrap();
        }
        tokio::select! {
            _ = tokio::io::copy_bidirectional(&mut near, &mut far) => return,
            _ = state.wait_for(|state| *state != Carries::All) => {}
        }
        // Both ends stay open as long as the silence lasts.
        let _ = state.wait_for(|state| *state != Carries::Silence).await;
    } else {
        let _ = state.wait_for(|state| *state != Carries::Silence).await;
    }
}
