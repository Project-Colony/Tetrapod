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
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;
use tetrapod::engine::computer::Computer;
use tetrapod::engine::network::{Card, CardKind};
use tetrapod::engine::state::{Offer, Peer, Phase, Reception, Request, Standing, Transfer};
use tetrapod::engine::{
    Engine, Event, Fingerprint, Places, Settings, Setup, State, Update, Updates,
};
use tokio::sync::{Notify, mpsc, oneshot};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

/// Nothing here takes longer, even on a busy machine.
const LONG: Duration = Duration::from_secs(40);

/// The network, the firewall and the sleep of a computer, as a test wants
/// them. The real ones are never asked.
#[derive(Debug, Default)]
pub struct Place {
    pub cards: Mutex<Vec<Card>>,
    pub zone: Mutex<Option<String>>,
    pub wakes: Arc<Notify>,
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
        Box::pin(std::future::ready(self.zone.lock().unwrap().clone()))
    }

    fn wakes(&self) -> BoxStream<'static, ()> {
        let wakes = self.wakes.clone();
        Box::pin(stream::unfold(wakes, |wakes| async {
            wakes.notified().await;
            Some(((), wakes))
        }))
    }

    fn downloads(&self) -> PathBuf {
        unreachable!("the settings of the tests have a folder")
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
}

impl Desk {
    pub async fn new(name: &str) -> Self {
        Self::with(name, |_| {}).await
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
        }
    }

    pub fn stop(self) -> TempDir {
        drop(self.engine);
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

    pub async fn finished(&mut self) -> Transfer {
        self.event(|event| match event {
            Event::Finished(transfer) => Some(transfer.clone()),
            _ => None,
        })
        .await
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
        let identity = generate_self_signed().unwrap();
        let client = LsHttpClientV2::try_new(
            &identity.private_key_pem,
            &identity.certificate_pem,
            Some(desk.fingerprint().as_str().to_string()),
            None,
        )
        .unwrap();
        Self {
            claimed: identity.fingerprint.clone(),
            identity,
            name: name.to_string(),
            client,
            port: desk.port(),
        }
    }

    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint::parse(&self.identity.fingerprint).unwrap()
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
        let result = self
            .client
            .prepare_upload(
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
            )
            .await;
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
    pub handle: ServerHandle,
    pub events: mpsc::Receiver<ServerEventV2>,
    pub stop: oneshot::Sender<()>,
}

impl ReceivingPhone {
    pub async fn new(name: &str, pin: Option<&str>) -> Self {
        Self::on(0, name, pin).await
    }

    pub async fn on(port: u16, name: &str, pin: Option<&str>) -> Self {
        let identity = generate_self_signed().unwrap();
        let (stop, stopped) = oneshot::channel();
        let (event_tx, events) = mpsc::channel(64);
        let handle = server::start_with_port(
            port,
            Some(TlsConfig {
                cert: identity.certificate_pem,
                private_key: identity.private_key_pem,
            }),
            ClientInfo {
                alias: name.to_string(),
                version: "2.2".to_string(),
                device_model: Some("Samsung".to_string()),
                device_type: Some(DeviceType::Mobile),
                token: identity.fingerprint,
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
