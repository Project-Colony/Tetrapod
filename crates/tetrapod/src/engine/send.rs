//! Sending to one device: listing, asking, then the files, several at a time.

use super::address::Address;
use super::failure::Failure;
use super::fingerprint::Fingerprint;
use super::hub::{Note, Notes};
use super::identity::Identity;
use super::parcel::{self, Chosen, Listed};
use super::progress::Progress;
use super::state::Phase;
use super::stop::Stop;
use super::{Patience, names};
use bytes::{Bytes, BytesMut};
use futures_util::{Stream, StreamExt};
use localsend::http::client::{ClientError, LsHttpClientV2};
use localsend::http::dto_v2::{
    PrepareUploadRequestDtoV2, PrepareUploadResponseDtoV2, RegisterDtoV2,
};
use localsend::model::discovery::ProtocolType;
use localsend::model::transfer::{FileDto, FileMetadata};
use localsend::reqwest::Body;
use localsend::util::error::ErrorChain;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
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

/// One transfer to one device.
pub struct Errand {
    pub id: u64,
    pub identity: Arc<Identity>,
    /// How this computer introduces itself.
    pub me: RegisterDtoV2,
    pub to: Fingerprint,
    /// Where the device may be, the most likely first.
    pub addresses: Vec<Address>,
    pub cargo: Cargo,
    pub pins: mpsc::UnboundedReceiver<String>,
    pub progress: Arc<Progress>,
    pub stop: Stop,
    pub notes: Notes,
    pub patience: Patience,
}

/// What the engine learns while a transfer goes out.
#[derive(Debug)]
pub enum News {
    Phase(Phase),
    /// What was chosen.
    Load {
        title: String,
        files: u64,
        bytes: u64,
    },
    /// What the device takes of it, in bytes.
    Taken(u64),
    /// Whether the device answered at this address.
    Tried {
        address: Address,
        answered: bool,
    },
    /// The device took the transfer under this name.
    Session {
        host: String,
        session: String,
    },
    FileSent,
    FileFailed {
        name: String,
        why: Failure,
    },
    Over(Result<(), Failure>),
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
        let message = self.cargo.message().map(str::to_string);
        let offered: HashMap<String, FileDto> = parcels
            .iter()
            .enumerate()
            .map(|(number, parcel)| {
                let id = number.to_string();
                (id.clone(), describe(id, parcel, message.clone()))
            })
            .collect();
        let Some(session) = self.ask(offered).await? else {
            // A message has been read by now.
            let is_read = self.cargo.message().is_some();
            return is_read.then_some(()).ok_or(Failure::NothingTaken);
        };
        self.tell(News::Session {
            host: session.address.host.clone(),
            session: session.id.clone(),
        });

        let accepted: Vec<(String, Parcel)> = parcels
            .into_iter()
            .enumerate()
            .map(|(number, parcel)| (number.to_string(), parcel))
            .filter(|(id, _)| session.tokens.contains_key(id))
            .collect();
        let taken = accepted.iter().map(|(_, parcel)| parcel.listed.bytes);
        self.tell(News::Taken(taken.sum()));
        self.tell(News::Phase(Phase::Moving));
        self.progress.touch();

        let moving = futures_util::stream::iter(&accepted)
            .for_each_concurrent(LANES, |(id, parcel)| self.carry(&session, id, parcel));
        tokio::pin!(moving);
        let why = tokio::select! {
            () = &mut moving => self.stop.why(),
            why = self.stop.stopped() => Some(why),
            () = self.silence() => Some(Failure::Silent),
        };
        let Some(why) = why else {
            return Ok(());
        };
        if why != Failure::CancelledByPeer {
            // Before the files stop: cut first, they would look like an
            // accident over there. Without a word, the device stays busy.
            let goodbye = session.client.cancel(
                ProtocolType::Https,
                &session.address.host,
                session.address.port,
                &session.id,
            );
            tokio::select! {
                _ = tokio::time::timeout(Duration::from_secs(3), goodbye) => {}
                // It still has to be told.
                () = async { moving.await; std::future::pending().await } => {}
            }
        }
        Err(why)
    }

    async fn list(&self) -> Result<Vec<Parcel>, Failure> {
        let (parcels, failed) = match &self.cargo {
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
                (vec![parcel], Vec::new())
            }
            Cargo::Files(chosen) => {
                let (chosen, stop) = (chosen.clone(), self.stop.clone());
                let listing = tokio::task::spawn_blocking(move || list_all(&chosen, &stop));
                listing.await.expect("the listing does not panic")
            }
        };
        let count = (parcels.len() + failed.len()) as u64;
        for (name, why) in failed {
            self.tell(News::FileFailed { name, why });
        }
        if let Some(why) = self.stop.why() {
            return Err(why);
        }
        if parcels.is_empty() {
            return Err(Failure::NothingToSend);
        }
        self.tell(News::Load {
            title: match &self.cargo {
                Cargo::Text(text) => text.chars().take(200).collect(),
                Cargo::Files(_) => parcels[0].listed.sent_as.clone(),
            },
            files: count,
            bytes: parcels.iter().map(|parcel| parcel.listed.bytes).sum(),
        });
        Ok(parcels)
    }

    /// Asks the device until it says yes or no. `None` when it needs no file:
    /// a message it has read, or files it has or does not want.
    async fn ask(&mut self, files: HashMap<String, FileDto>) -> Result<Option<Session>, Failure> {
        let mut pin: Option<String> = None;
        loop {
            self.tell(News::Phase(Phase::Asking));
            let Answer {
                client,
                address,
                verdict,
            } = self.offer(&files, pin.as_deref()).await?;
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
                    let wrong = pin.is_some();
                    self.tell(News::Phase(Phase::Pin { wrong }));
                    tokio::select! {
                        typed = self.pins.recv() => pin = typed,
                        why = self.stop.stopped() => return Err(why),
                    }
                    if pin.is_none() {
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
    async fn offer(
        &self,
        files: &HashMap<String, FileDto>,
        pin: Option<&str>,
    ) -> Result<Answer, Failure> {
        let mut nobody = Failure::Unreachable;
        for address in &self.addresses {
            let client = self
                .identity
                .client(Some(&self.to), None)
                .map_err(|_| Failure::Unexpected { status: 0 })?;
            let offer = client.prepare_upload(
                ProtocolType::Https,
                &address.host,
                address.port,
                None,
                PrepareUploadRequestDtoV2 {
                    info: self.me.clone(),
                    files: files.clone(),
                },
                pin,
                self.stop.token(),
            );
            let answer = match tokio::time::timeout(self.patience.other_user, offer).await {
                Ok(answer) => answer,
                Err(_) => return Err(Failure::NoAnswer),
            };
            let tried = |answered| {
                self.tell(News::Tried {
                    address: address.clone(),
                    answered,
                });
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
            return Ok(Answer {
                client,
                address: address.clone(),
                verdict,
            });
        }
        Err(nobody)
    }

    /// Sends one file.
    async fn carry(&self, session: &Session, id: &str, parcel: &Parcel) {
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
                self.tell(News::FileSent);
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

/// The files of everything that was chosen, and what could not be listed. Two
/// that would have the same name over there get a number.
fn list_all(chosen: &[Chosen], stop: &Stop) -> (Vec<Parcel>, Vec<(String, Failure)>) {
    let mut taken = HashSet::new();
    let mut parcels = Vec::new();
    let mut failed = Vec::new();
    for Chosen { path, .. } in chosen {
        let own = parcel::name_of(path);
        let name = (0..)
            .map(|number| names::numbered(&own, number))
            .find(|name| !taken.contains(name))
            .expect("the numbers do not run out");
        taken.insert(name.clone());
        let listed = parcel::list(path, |mut listed| {
            listed.sent_as.replace_range(..own.len(), &name);
            parcels.push(Parcel {
                modified: FileMetadata::from_path(&listed.path).and_then(|dates| dates.modified),
                listed,
                content: None,
            });
            stop.why().is_none()
        });
        if let Err(why) = listed {
            failed.push((own, why));
        }
    }
    (parcels, failed)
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
