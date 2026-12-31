//! Sending to one device: listing, asking, then the files, several at a time.

use super::Patience;
use super::address::Address;
use super::failure::Failure;
use super::fingerprint::Fingerprint;
use super::hub::{Note, Notes};
use super::identity::Identity;
use super::manifest::{self, Manifest};
use super::parcel::{self, Chosen, Listed};
use super::progress::Progress;
use super::shelf::{Leave, Open, Settled};
use super::state::Phase;
use super::stop::Stop;
use bytes::{Bytes, BytesMut};
use futures_util::future::join_all;
use futures_util::{Stream, StreamExt};
use localsend::http::client::{ClientError, LsHttpClientV2};
use localsend::http::dto_v2::{
    PrepareUploadRequestDtoV2, PrepareUploadResponseDtoV2, RegisterDtoV2,
};
use localsend::model::discovery::ProtocolType;
use localsend::model::transfer::{FileDto, FileMetadata};
use localsend::reqwest::Body;
use localsend::util::error::ErrorChain;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::fs::File;
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// How many files travel at once. Small ones spend their time waiting for an
/// answer, and a device accepts eight connections.
const LANES: usize = 4;

/// The longest text sent as a message. LocalSend shows nothing longer: beyond,
/// a text travels as a file.
pub const LONGEST_MESSAGE: usize = 16 * 1024;

const CHUNK: usize = 256 * 1024;

/// How many times the user can type a wrong PIN: LocalSend stops listening
/// after three.
const PIN_TRIES: u8 = 3;

/// For a device to say that it is still there, or that it closed a transfer.
const QUICK: Duration = Duration::from_secs(3);

#[derive(Clone)]
pub enum Cargo {
    Files(Vec<Chosen>),
    Text(Arc<str>),
}

impl Cargo {
    /// The text to show at once on the other device.
    fn message(&self) -> Option<&str> {
        match self {
            Self::Text(text) if text.len() <= LONGEST_MESSAGE => Some(text),
            _ => None,
        }
    }
}

/// One try at sending a parcel to a device.
pub struct Errand {
    pub id: u64,
    pub identity: Arc<Identity>,
    /// How this computer introduces itself.
    pub me: RegisterDtoV2,
    pub to: Fingerprint,
    /// Where the device may be, the most likely first.
    pub addresses: Vec<Address>,
    pub cargo: Cargo,
    /// What the try before this one had listed.
    pub files: Vec<Listed>,
    pub settled: Settled,
    /// The keys and passwords that may leave.
    pub leave: Leave,
    /// What the device made for tries that were cut, of this parcel or of one
    /// that was cancelled. It takes nothing else as long as it waits for the rest.
    pub open: Vec<Open>,
    /// The PIN that worked, or was typed, in the try before.
    pub pin: Option<String>,
    pub pins: mpsc::UnboundedReceiver<String>,
    pub progress: Arc<Progress>,
    /// The files on their way: the bytes that left, and all of them.
    pub going: Mutex<BTreeMap<usize, (Arc<AtomicU64>, u64)>>,
    pub stop: Stop,
    pub notes: Notes,
    pub patience: Patience,
}

/// What the engine learns while a transfer goes out.
#[derive(Debug)]
pub enum News {
    Phase(Phase),
    /// What leaves.
    Load(Box<Load>),
    /// The keys and passwords that the user has to be asked about.
    Secrets(Vec<String>),
    /// The device did not want these files.
    Declined(BTreeSet<usize>),
    /// The whole of these files left, and no answer came for them.
    Unsure(BTreeSet<usize>),
    /// Whether the device answered at this address.
    Tried {
        address: Address,
        answered: bool,
    },
    /// The device waits for the files under this name, or for none any more.
    Open(Option<Open>),
    /// The device was told that the rest will not come, and answered.
    Told,
    FileSent(usize),
    FileFailed {
        name: String,
        why: Failure,
    },
    Over(Result<(), Failure>),
}

#[derive(Debug)]
pub struct Load {
    pub title: String,
    pub files: Vec<Listed>,
    /// The number of files, with those that could not be listed.
    pub count: u64,
    pub renewed: Vec<String>,
    /// What cannot leave, and why.
    pub failures: Vec<(String, Failure)>,
}

struct Parcel {
    listed: Listed,
    /// The date of the file, as the protocol writes it.
    modified: Option<String>,
    /// Text that is not in a file.
    content: Option<Bytes>,
}

/// The device said yes.
struct Session {
    client: LsHttpClientV2,
    address: Address,
    id: String,
    tokens: HashMap<String, String>,
}

/// What a device answered to an offer.
struct Answer {
    client: LsHttpClientV2,
    address: Address,
    /// `Ok(None)` when it needs nothing, else the status of its refusal.
    verdict: Result<Option<PrepareUploadResponseDtoV2>, u16>,
}

impl Errand {
    pub async fn run(mut self) {
        let result = self.go().await;
        self.tell(News::Over(result));
    }

    fn tell(&self, news: News) {
        let _ = self.notes.send(Note::Sending { id: self.id, news });
    }

    async fn go(&mut self) -> Result<(), Failure> {
        let parcels = self.list().await?;
        if parcels.is_empty() {
            // They have arrived, or cannot leave: that was told one by one.
            return Ok(());
        }
        let message = self.cargo.message().map(str::to_string);
        let offered: HashMap<String, FileDto> = parcels
            .iter()
            .map(|(place, parcel)| {
                let id = place.to_string();
                (id.clone(), describe(id, parcel, message.clone()))
            })
            .collect();
        let Some(session) = self.ask(offered).await? else {
            // A message was read. Files are there already, or nobody wants
            // them: either way there is nothing left to do.
            self.tell(match message {
                Some(_) => News::FileSent(0),
                None => News::Declined(parcels.into_keys().collect()),
            });
            return Ok(());
        };
        self.tell(News::Open(Some(Open {
            address: session.address.clone(),
            session: session.id.clone(),
            from: Vec::new(),
        })));

        let is_taken = |place: &usize| session.tokens.contains_key(&place.to_string());
        let (accepted, declined): (BTreeMap<_, _>, BTreeMap<_, _>) =
            parcels.into_iter().partition(|(place, _)| is_taken(place));
        if !declined.is_empty() {
            self.tell(News::Declined(declined.into_keys().collect()));
        }
        self.tell(News::Phase(Phase::Moving));
        self.progress.touch();

        let moving = futures_util::stream::iter(&accepted)
            .for_each_concurrent(LANES, |(place, parcel)| {
                self.carry(&session, *place, parcel)
            });
        tokio::pin!(moving);
        let why = tokio::select! {
            () = &mut moving => self.stop.why(),
            why = self.stop.stopped() => Some(why),
            () = self.silence() => Some(Failure::Silent),
        };
        let Some(why) = why else {
            self.tell(News::Open(None));
            return Ok(());
        };
        if why == Failure::CancelledByPeer {
            self.tell(News::Open(None));
            return Err(why);
        }
        let going = self
            .going
            .lock()
            .expect("no panic while it is held")
            .clone();
        let has_left = |(left, all): &(Arc<AtomicU64>, u64)| left.load(Ordering::Relaxed) == *all;
        let unsure = going.iter().filter(|(_, file)| has_left(file));
        self.tell(News::Unsure(unsure.map(|(place, _)| *place).collect()));
        // Before the files stop: cut first, they would look like an accident
        // over there. Without a word, the device stays busy.
        let goodbye = close(&session.client, &session.address, &session.id);
        tokio::select! {
            was_heard = goodbye => if was_heard {
                self.tell(News::Told);
            },
            // It still has to be told.
            () = async { moving.await; std::future::pending().await } => {}
        }
        Err(why)
    }

    /// Gives what still has to leave, by its place in the list.
    async fn list(&mut self) -> Result<BTreeMap<usize, Parcel>, Failure> {
        let (parcels, load, secrets) = match &self.cargo {
            Cargo::Text(text) => {
                let parcel = Parcel {
                    listed: Listed {
                        path: PathBuf::new(),
                        sent_as: "message.txt".to_string(),
                        bytes: text.len() as u64,
                        modified: None,
                    },
                    modified: None,
                    content: Some(Bytes::from(text.to_string())),
                };
                let load = Load {
                    title: text.chars().take(200).collect(),
                    files: vec![parcel.listed.clone()],
                    count: 1,
                    renewed: Vec::new(),
                    failures: Vec::new(),
                };
                (BTreeMap::from([(0, parcel)]), load, Vec::new())
            }
            Cargo::Files(chosen) => {
                let (chosen, stop) = (chosen.clone(), self.stop.clone());
                let (before, settled) = (std::mem::take(&mut self.files), self.settled.clone());
                let listing = move || {
                    let mut manifest = manifest::list(&chosen, before, &settled, &stop);
                    let secrets = std::mem::take(&mut manifest.secrets);
                    let parcels = manifest.to_send(&settled);
                    let parcels = parcels.map(|(place, listed)| (place, Parcel::new(listed)));
                    let parcels = parcels.collect::<BTreeMap<_, _>>();
                    (parcels, Load::new(manifest), secrets)
                };
                let listing = tokio::task::spawn_blocking(listing);
                listing.await.expect("the listing does not panic")
            }
        };
        if let Some(why) = self.stop.why() {
            return Err(why);
        }
        let is_empty = load.count == 0;
        self.tell(News::Load(Box::new(load)));
        if is_empty {
            return Err(Failure::NothingToSend);
        }
        let secrets = self.leave.missing(secrets);
        if !secrets.is_empty() {
            self.tell(News::Secrets(secrets));
            return Err(Failure::HasSecrets);
        }
        Ok(parcels)
    }

    /// Asks the device until it says yes or no. `None` when it needs no file:
    /// a message it has read, or files it has or does not want.
    async fn ask(&mut self, files: HashMap<String, FileDto>) -> Result<Option<Session>, Failure> {
        let mut left = PIN_TRIES;
        loop {
            self.tell(News::Phase(Phase::Asking));
            let Answer {
                client,
                address,
                verdict,
            } = self.offer(&files).await?;
            match verdict {
                Ok(None) => return Ok(None),
                Ok(Some(response)) => {
                    let mut tokens = response.files;
                    tokens.retain(|id, token| files.contains_key(id) && !token.is_empty());
                    if response.session_id.is_empty() || tokens.is_empty() {
                        return Err(Failure::Unexpected { status: 200 });
                    }
                    return Ok(Some(Session {
                        client,
                        address,
                        id: response.session_id,
                        tokens,
                    }));
                }
                Err(401) => {
                    let wrong = self.pin.take().is_some();
                    left -= u8::from(wrong);
                    if left == 0 {
                        return Err(Failure::WrongPin);
                    }
                    self.tell(News::Phase(Phase::Pin { wrong, left }));
                    tokio::select! {
                        typed = self.pins.recv() => self.pin = typed,
                        why = self.stop.stopped() => return Err(why),
                    }
                    if self.pin.is_none() {
                        return Err(Failure::Cancelled);
                    }
                    // Not the other addresses: this one answers.
                    self.addresses = vec![address];
                }
                Err(403) => return Err(Failure::Refused),
                Err(409) => return Err(Failure::Busy),
                Err(429) => return Err(Failure::Blocked),
                Err(status) => return Err(Failure::Unexpected { status }),
            }
        }
    }

    /// Makes the offer at the first address that answers. The certificate is
    /// checked before a word is said: at another device, nothing is sent, not
    /// even the names of the files.
    async fn offer(&mut self, files: &HashMap<String, FileDto>) -> Result<Answer, Failure> {
        let mut nobody = Failure::Unreachable;
        for address in self.addresses.clone() {
            let client = self
                .identity
                .client(Some(&self.to), None)
                .map_err(|_| Failure::Unexpected { status: 0 })?;
            let tried = |answered| {
                self.tell(News::Tried {
                    address: address.clone(),
                    answered,
                });
            };
            // It takes this only from the address of this computer that it
            // knows, which can have changed.
            let open = self.open.iter();
            join_all(open.map(|open| close(&client, &address, &open.session))).await;
            let offer = client.prepare_upload(
                ProtocolType::Https,
                &address.host,
                address.port,
                None,
                PrepareUploadRequestDtoV2 {
                    info: self.me.clone(),
                    files: files.clone(),
                },
                self.pin.as_deref(),
                self.stop.token(),
            );
            let offer = tokio::time::timeout(self.patience.other_user, offer);
            let answer = tokio::select! {
                answer = offer => answer.map_err(|_| Failure::NoAnswer)?,
                () = self.absence(&client, &address, || tried(true)) => return Err(Failure::Cut),
            };
            let verdict = match answer {
                Ok(result) => Ok(result.response),
                Err(ClientError::StatusCode(error)) => Err(error.status),
                Err(ClientError::Cancelled) => {
                    return Err(self.stop.why().unwrap_or(Failure::Cancelled));
                }
                Err(ClientError::Reqwest(error)) if error.is_connect() => {
                    tried(false);
                    // The words of the core, which has no value for it.
                    if ErrorChain(&error)
                        .to_string()
                        .contains("fingerprint mismatch")
                    {
                        nobody = Failure::SomeoneElse;
                    }
                    continue;
                }
                Err(error) if error.is_unreachable() => return Err(Failure::Cut),
                Err(_) => return Err(Failure::Unexpected { status: 200 }),
            };
            tried(true);
            // Any other answer than "busy" says that the old one is closed.
            if !matches!(verdict, Err(409)) && !std::mem::take(&mut self.open).is_empty() {
                self.tell(News::Open(None));
            }
            return Ok(Answer {
                client,
                address,
                verdict,
            });
        }
        Err(nobody)
    }

    /// Ends when the device does not answer twice in a row. While its user
    /// thinks, nothing else would tell that a phone fell asleep, or that it is
    /// there at all: `is_there` is called once when it is.
    async fn absence(&self, client: &LsHttpClientV2, address: &Address, is_there: impl Fn()) {
        let mut missed = 0;
        let mut was_there = false;
        loop {
            let question = client.info(ProtocolType::Https, &address.host, address.port);
            let answer = tokio::time::timeout(QUICK, question).await;
            if matches!(answer, Ok(Ok(_) | Err(ClientError::StatusCode(_)))) {
                missed = 0;
                if !std::mem::replace(&mut was_there, true) {
                    is_there();
                }
            } else {
                missed += 1;
            }
            if missed == 2 {
                return;
            }
            tokio::time::sleep(self.patience.alive).await;
        }
    }

    /// Sends one file.
    async fn carry(&self, session: &Session, place: usize, parcel: &Parcel) {
        let id = &*place.to_string();
        let why = Arc::<OnceLock<Failure>>::default();
        let counted = Arc::<AtomicU64>::default();
        let body = match &parcel.content {
            Some(content) => Body::from(content.clone()),
            None => {
                let reading = Reading {
                    left: parcel.listed.bytes,
                    listed: parcel.listed.clone(),
                    progress: self.progress.clone(),
                    counted: counted.clone(),
                    why: why.clone(),
                };
                match reading.open().await {
                    Some(stream) => Body::wrap_stream(stream),
                    // Without its file, the transfer would never end over
                    // there. Too short, it is refused and counted.
                    None => Body::from(""),
                }
            }
        };
        let going = || self.going.lock().expect("no panic while it is held");
        going().insert(place, (counted.clone(), parcel.listed.bytes));
        let result = session
            .client
            .upload(
                ProtocolType::Https,
                &session.address.host,
                session.address.port,
                None,
                &session.id,
                id,
                &session.tokens[id],
                body,
                // Stopped with everything else, in `go`.
                CancellationToken::new(),
            )
            .await;
        self.progress.touch();

        let failure = match (why.get(), result) {
            (Some(why), _) => why.clone(),
            (None, Ok(())) => {
                if let Some(content) = &parcel.content {
                    self.progress.add(content.len() as u64);
                }
                going().remove(&place);
                self.tell(News::FileSent(place));
                return;
            }
            (None, Err(error)) => match error {
                // The transfer no longer exists over there.
                ClientError::StatusCode(error) if error.status == 403 => {
                    return self.stop.now(Failure::CancelledByPeer);
                }
                ClientError::StatusCode(_) => Failure::NotSaved,
                _ => {
                    // A device that cancels may close the connection first and
                    // say so right after.
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    return self.stop.now(Failure::Cut);
                }
            },
        };
        going().remove(&place);
        self.progress.take_back(counted.load(Ordering::Relaxed));
        self.tell(News::FileFailed {
            name: parcel.listed.sent_as.clone(),
            why: failure,
        });
    }

    /// Ends when nothing has moved for too long.
    async fn silence(&self) {
        while self.progress.silence() < self.patience.silence {
            tokio::time::sleep(self.patience.silence / 20).await;
        }
    }
}

/// A file on its way out. It must stay as it was announced until its last byte:
/// a half old, half new file is worse than none.
struct Reading {
    listed: Listed,
    left: u64,
    progress: Arc<Progress>,
    /// What was added to `progress` for this file.
    counted: Arc<AtomicU64>,
    /// Why the reading stopped, for the sending side. The other device only
    /// sees the connection break.
    why: Arc<OnceLock<Failure>>,
}

impl Reading {
    /// `None` when the file is no longer what was listed.
    async fn open(self) -> Option<impl Stream<Item = io::Result<Bytes>> + use<>> {
        let file = match File::open(&self.listed.path).await {
            Ok(file) => file,
            Err(error) => {
                let _ = self.why.set(parcel::why_not_read(&error));
                return None;
            }
        };
        if !self.is_still(&file).await {
            return None;
        }
        Some(futures_util::stream::try_unfold(
            (self, file),
            |(reading, file)| reading.next(file),
        ))
    }

    async fn next(mut self, mut file: File) -> io::Result<Option<(Bytes, (Self, File))>> {
        if self.left == 0 {
            return match self.is_still(&file).await {
                true => Ok(None),
                false => Err(io::ErrorKind::InvalidData.into()),
            };
        }
        let mut chunk = BytesMut::with_capacity(CHUNK);
        let read = match (&mut file).take(self.left).read_buf(&mut chunk).await {
            Ok(0) => Err((Failure::Changed, io::ErrorKind::UnexpectedEof.into())),
            Ok(read) => Ok(read as u64),
            Err(error) => Err((Failure::Unreadable, error)),
        };
        match read {
            Ok(read) => {
                self.left -= read;
                self.progress.add(read);
                self.counted.fetch_add(read, Ordering::Relaxed);
                Ok(Some((chunk.freeze(), (self, file))))
            }
            Err((why, error)) => {
                let _ = self.why.set(why);
                Err(error)
            }
        }
    }

    async fn is_still(&self, file: &File) -> bool {
        let still = file
            .metadata()
            .await
            .is_ok_and(|details| self.listed.is_still(&details));
        if !still {
            let _ = self.why.set(Failure::Changed);
        }
        still
    }
}

impl Parcel {
    fn new(listed: &Listed) -> Self {
        Self {
            modified: FileMetadata::from_path(&listed.path).and_then(|dates| dates.modified),
            listed: listed.clone(),
            content: None,
        }
    }
}

impl Load {
    fn new(manifest: Manifest) -> Self {
        let name = |place: &usize| manifest.files[*place].sent_as.clone();
        let missing = manifest.missing.iter();
        let mut failures: Vec<(String, Failure)> = missing
            .map(|(place, why)| (name(place), why.clone()))
            .chain(manifest.unread.iter().cloned())
            .collect();
        failures.sort_by(|a, b| a.0.cmp(&b.0));
        let first = manifest.files.first().map(|file| &file.sent_as);
        let title = first.or(failures.first().map(|(name, _)| name));
        Self {
            title: title.cloned().unwrap_or_default(),
            count: (manifest.files.len() + manifest.unread.len()) as u64,
            files: manifest.files,
            renewed: manifest.renewed,
            failures,
        }
    }
}

/// The same for what a try that was cut had left open.
pub async fn close_open(identity: &Identity, device: &Fingerprint, open: &Open) -> bool {
    match identity.client(Some(device), None) {
        Ok(client) => close(&client, &open.address, &open.session).await,
        Err(_) => false,
    }
}

/// Tells a device that the rest of a transfer will not come. Gives whether it
/// heard, which proves nothing when this computer has another address since: it
/// answers the same to anybody.
async fn close(client: &LsHttpClientV2, address: &Address, session: &str) -> bool {
    let goodbye = client.cancel(ProtocolType::Https, &address.host, address.port, session);
    matches!(tokio::time::timeout(QUICK, goodbye).await, Ok(Ok(())))
}

fn describe(id: String, parcel: &Parcel, message: Option<String>) -> FileDto {
    let name = &parcel.listed.sent_as;
    FileDto {
        id,
        file_name: name.clone(),
        size: parcel.listed.bytes,
        // The phone uses it to put a picture in its gallery.
        file_type: mime_guess::from_path(Path::new(name))
            .first_or_octet_stream()
            .to_string(),
        sha256: None,
        preview: message,
        metadata: parcel.modified.as_ref().map(|modified| FileMetadata {
            modified: Some(modified.clone()),
            accessed: None,
        }),
    }
}
