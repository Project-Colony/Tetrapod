//! One Tetrapod per user, because there is one port. A later launch hands what
//! it was asked to the running one and ends.
//!
//! The first to come holds a lock, or on Windows the name of a pipe, and
//! listens beside it. The system lets go of both when the process ends, however
//! it ends.

use crate::terminal::End;
use futures_util::Stream;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::time::Duration;
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader,
};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::time::timeout;

/// What a launch asks of the program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    /// Nothing more than to run, for the start of the session.
    Run,
    /// The window, in front.
    Show,
    /// The window, with these files and folders in the parcel. Whole paths: the
    /// running program is in another folder.
    Add(Vec<OsString>),
    /// Sends files to the known device of this name, and tells the terminal how
    /// it goes. `later` only puts them in the outbox.
    Send {
        to: String,
        files: Vec<OsString>,
        later: bool,
    },
    /// What the program does now.
    Status { json: bool },
}

impl Order {
    /// Whether a terminal waits for the answer. The others are for the window.
    pub fn is_for_a_terminal(&self) -> bool {
        matches!(self, Self::Send { .. } | Self::Status { .. })
    }
}

/// What a terminal hears.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reply {
    /// How far it is now.
    News(String),
    /// The last thing it hears.
    End { code: u8, text: String },
}

/// The way back to the terminal of an order. Does nothing for the orders that
/// have none.
#[derive(Debug, Clone)]
pub struct Line(UnboundedSender<Reply>);

impl Line {
    pub fn open() -> (Self, UnboundedReceiver<Reply>) {
        let (replies, heard) = mpsc::unbounded_channel();
        (Self(replies), heard)
    }

    pub fn say(&self, text: String) {
        let _ = self.0.send(Reply::News(text));
    }

    pub fn end(&self, end: End, text: String) {
        let code = end as u8;
        let _ = self.0.send(Reply::End { code, text });
    }

    /// The terminal no longer listens.
    pub fn is_gone(&self) -> bool {
        self.0.is_closed()
    }
}

#[derive(Debug, Clone)]
pub struct Asked {
    pub order: Order,
    pub line: Line,
}

pub enum Claim {
    /// This is the only one. It gets the orders of the next launches.
    First(Orders),
    /// Another one runs and has taken the order. It may have something to say.
    Handed(Replies),
    /// One that a terminal started runs, and has no window. It ends by itself.
    Busy,
}

/// What the running program answers.
pub struct Replies {
    runtime: tokio::runtime::Runtime,
    lines: Box<dyn AsyncBufRead + Unpin>,
}

impl Iterator for Replies {
    type Item = Reply;

    /// Waits for the next one. `None` when the program ended.
    fn next(&mut self) -> Option<Reply> {
        let mut line = String::new();
        let read = self.lines.read_line(&mut line);
        self.runtime.block_on(read).ok()?;
        serde_json::from_str(&line).ok()
    }
}

/// The orders of later launches. The place is held as long as the process runs.
pub struct Orders(UnboundedReceiver<Asked>);

impl Orders {
    pub async fn next(&mut self) -> Option<Asked> {
        self.0.recv().await
    }

    /// For `iced::Task::run`.
    pub fn stream(self) -> impl Stream<Item = Asked> + Send + 'static {
        futures_util::stream::unfold(self, |mut orders| async {
            Some((orders.next().await?, orders))
        })
    }
}

/// The most an order can weigh: tens of thousands of paths.
const HEAVIEST: u64 = 16 * 1024 * 1024;

/// How long a launch waits for the running program to listen and to answer. It
/// may have started a moment ago.
const PATIENCE: Duration = Duration::from_secs(3);

/// Takes the place of the running Tetrapod, or hands `order` to it. `folder` is
/// where the lock and the socket go. An error when one runs and does not
/// answer.
pub fn claim(folder: &Path, order: &Order) -> io::Result<Claim> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let place = {
        let _context = runtime.enter();
        system::take(folder)?
    };
    let Some(place) = place else {
        let handed = runtime.block_on(async {
            timeout(PATIENCE, hand(folder, order))
                .await
                .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()))
        })?;
        return Ok(handed.map_or(Claim::Busy, |lines| {
            Claim::Handed(Replies { runtime, lines })
        }));
    };
    let (orders, received) = mpsc::unbounded_channel();
    let desk = Reception {
        orders,
        has_window: !order.is_for_a_terminal(),
    };
    std::thread::Builder::new()
        .name("orders".to_string())
        .spawn(move || runtime.block_on(system::listen(place, desk)))?;
    Ok(Claim::First(Orders(received)))
}

/// Gives the rest of the conversation, `None` when the running program has no
/// window for the order.
async fn hand(folder: &Path, order: &Order) -> io::Result<Option<Box<dyn AsyncBufRead + Unpin>>> {
    let stream = loop {
        match system::connect(folder).await {
            Ok(stream) => break stream,
            // Not listening yet. The time is limited by the caller.
            Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    };
    let mut stream = BufReader::new(stream);
    let mut line = serde_json::to_vec(order)?;
    line.push(b'\n');
    stream.write_all(&line).await?;
    stream.flush().await?;
    let mut answer = String::new();
    stream.read_line(&mut answer).await?;
    match &*answer {
        TAKEN => Ok(Some(Box::new(stream))),
        BUSY => Ok(None),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

const TAKEN: &str = "taken\n";
const BUSY: &str = "busy\n";

/// Where the orders of later launches go.
#[derive(Clone)]
struct Reception {
    orders: UnboundedSender<Asked>,
    /// Without one, only a terminal can be served.
    has_window: bool,
}

/// Reads one order and says it was taken, then writes what there is to say to a
/// terminal.
async fn answer(stream: impl AsyncRead + AsyncWrite + Unpin, reception: Reception) {
    let mut stream = BufReader::new(stream);
    let (back, replies) = Line::open();
    let exchange = async {
        let mut line = Vec::new();
        (&mut stream)
            .take(HEAVIEST)
            .read_until(b'\n', &mut line)
            .await?;
        let order: Order = serde_json::from_slice(&line)?;
        let is_waited = order.is_for_a_terminal();
        let answer = if !is_waited && !reception.has_window {
            BUSY
        } else if reception.orders.send(Asked { order, line: back }).is_ok() {
            TAKEN
        } else {
            // Closed only when the program ends: the launch is not answered.
            return Ok(false);
        };
        stream.write_all(answer.as_bytes()).await?;
        stream.flush().await?;
        io::Result::Ok(is_waited)
    };
    match timeout(PATIENCE, exchange).await {
        Ok(Ok(true)) => talk(stream, replies).await,
        Ok(Ok(false)) => {}
        Ok(Err(error)) => tracing::warn!("an order could not be read: {error}"),
        Err(_) => tracing::warn!("a launch said nothing"),
    }
}

/// Writes the replies until the last one, or until the terminal is gone: the
/// other end of its line then says so.
async fn talk(
    mut stream: BufReader<impl AsyncRead + AsyncWrite + Unpin>,
    mut replies: UnboundedReceiver<Reply>,
) {
    let mut nothing = [0];
    loop {
        let reply = tokio::select! {
            reply = replies.recv() => reply,
            // A terminal says nothing more, so this is its end.
            _ = stream.read(&mut nothing) => return,
        };
        let Some(reply) = reply else {
            return;
        };
        let is_last = matches!(reply, Reply::End { .. });
        let written = async {
            let mut line = serde_json::to_vec(&reply)?;
            line.push(b'\n');
            stream.write_all(&line).await?;
            stream.flush().await
        };
        if written.await.is_err() || is_last {
            return;
        }
    }
}

#[cfg(unix)]
mod system {
    use super::{Reception, answer};
    use std::fs::{self, File, TryLockError};
    use std::io;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::path::{Path, PathBuf};
    use tokio::net::{UnixListener, UnixStream};

    pub struct Place {
        listener: UnixListener,
        /// Held for its lock.
        _lock: File,
    }

    fn socket(folder: &Path) -> PathBuf {
        folder.join("tetrapod.sock")
    }

    pub fn take(folder: &Path) -> io::Result<Option<Place>> {
        fs::create_dir_all(folder)?;
        let lock = File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .mode(0o600)
            .open(folder.join("tetrapod.lock"))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        // Left by one that did not end well: with the lock, it is nobody's.
        match fs::remove_file(socket(folder)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let listener = UnixListener::bind(socket(folder))?;
        // Orders choose files to send.
        fs::set_permissions(socket(folder), fs::Permissions::from_mode(0o600))?;
        Ok(Some(Place {
            listener,
            _lock: lock,
        }))
    }

    pub async fn listen(place: Place, reception: Reception) {
        while !reception.orders.is_closed() {
            match place.listener.accept().await {
                // A terminal can wait for hours: the others are heard meanwhile.
                Ok((stream, _)) => {
                    tokio::spawn(answer(stream, reception.clone()));
                }
                Err(error) => {
                    tracing::warn!("a launch could not be heard: {error}");
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
            }
        }
    }

    pub async fn connect(folder: &Path) -> io::Result<UnixStream> {
        UnixStream::connect(socket(folder)).await
    }
}

#[cfg(windows)]
mod system {
    use super::{Reception, answer};
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::io;
    use std::path::Path;
    use tokio::net::windows::named_pipe::{
        ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
    };

    /// `ERROR_ACCESS_DENIED`: the first pipe of this name belongs to another.
    const TAKEN_ALREADY: i32 = 5;

    pub struct Place {
        name: String,
        pipe: NamedPipeServer,
    }

    /// Pipes have no folder. The one of the program has the user in it.
    fn name(folder: &Path) -> String {
        let mut hasher = DefaultHasher::new();
        folder.hash(&mut hasher);
        format!(r"\\.\pipe\Colony-Tetrapod-{:016x}", hasher.finish())
    }

    pub fn take(folder: &Path) -> io::Result<Option<Place>> {
        let name = name(folder);
        match ServerOptions::new().first_pipe_instance(true).create(&name) {
            Ok(pipe) => Ok(Some(Place { name, pipe })),
            Err(error) if error.raw_os_error() == Some(TAKEN_ALREADY) => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub async fn listen(mut place: Place, reception: Reception) {
        while !reception.orders.is_closed() {
            // The next one before this one is served, so that the name is never
            // free.
            let next = match place.pipe.connect().await {
                Ok(()) => ServerOptions::new().create(&place.name),
                Err(error) => Err(error),
            };
            match next {
                Ok(next) => {
                    let pipe = std::mem::replace(&mut place.pipe, next);
                    tokio::spawn(answer(pipe, reception.clone()));
                }
                Err(error) => {
                    tracing::warn!("a launch could not be heard: {error}");
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
            }
        }
    }

    pub async fn connect(folder: &Path) -> io::Result<NamedPipeClient> {
        ClientOptions::new().open(name(folder))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_launch_hands_its_order_to_the_first() {
        let folder = tempfile::tempdir().unwrap();
        let claim = |order| claim(folder.path(), &order).unwrap();
        let Claim::First(mut orders) = claim(Order::Show) else {
            panic!("nobody was there")
        };
        let files = vec!["/home/ada/a b.txt".into(), "/home/ada/é\n.txt".into()];
        assert!(matches!(claim(Order::Add(files.clone())), Claim::Handed(_)));
        assert!(matches!(claim(Order::Show), Claim::Handed(_)));

        assert_eq!(
            orders.0.blocking_recv().map(|asked| asked.order),
            Some(Order::Add(files))
        );
        assert_eq!(
            orders.0.blocking_recv().map(|asked| asked.order),
            Some(Order::Show)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_name_that_is_not_text_and_a_dead_socket() {
        use std::os::unix::ffi::OsStringExt;
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let socket = folder.path().join("tetrapod.sock");
        // What a crash leaves.
        drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
        assert!(socket.exists());

        let Claim::First(mut orders) = claim(folder.path(), &Order::Show).unwrap() else {
            panic!("a dead socket is not a program")
        };
        let mode = std::fs::metadata(&socket).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let name = Order::Add(vec![OsString::from_vec(vec![b'/', 0xFF, b'x'])]);
        claim(folder.path(), &name).unwrap();
        assert_eq!(
            orders.0.blocking_recv().map(|asked| asked.order),
            Some(name)
        );

        // Noise does not stop it from listening.
        use std::io::Write;
        let mut noise = std::os::unix::net::UnixStream::connect(&socket).unwrap();
        noise.write_all(b"{\"Delete\": 1}\n").unwrap();
        drop(noise);
        claim(folder.path(), &Order::Show).unwrap();
        assert_eq!(
            orders.0.blocking_recv().map(|asked| asked.order),
            Some(Order::Show)
        );
    }

    #[cfg(unix)]
    #[test]
    fn one_that_holds_the_place_and_says_nothing_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let lock = std::fs::File::create(folder.path().join("tetrapod.lock")).unwrap();
        lock.lock().unwrap();
        let error = claim(folder.path(), &Order::Show).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    fn to_phone() -> Order {
        Order::Send {
            to: "Phone".to_string(),
            files: vec!["/a".into()],
            later: false,
        }
    }

    #[test]
    fn a_terminal_hears_of_its_order_while_others_are_served() {
        let folder = tempfile::tempdir().unwrap();
        let claim = |order| claim(folder.path(), &order).unwrap();
        let Claim::First(mut orders) = claim(Order::Show) else {
            panic!("nobody was there")
        };
        let Claim::Handed(mut replies) = claim(to_phone()) else {
            panic!("it has a window and serves terminals")
        };
        let asked = orders.0.blocking_recv().unwrap();
        assert_eq!(asked.order, to_phone());
        assert!(matches!(claim(Order::Show), Claim::Handed(_)));
        asked.line.say("half".to_string());
        asked.line.end(End::Partly, "a\nb".to_string());
        assert_eq!(replies.next(), Some(Reply::News("half".to_string())));
        let end = Reply::End {
            code: 4,
            text: "a\nb".to_string(),
        };
        assert_eq!(replies.next(), Some(end));
        assert_eq!(replies.next(), None);

        // Ctrl+C in the terminal.
        let Claim::Handed(replies) = claim(to_phone()) else {
            panic!("again")
        };
        assert_eq!(orders.0.blocking_recv().unwrap().order, Order::Show);
        let asked = orders.0.blocking_recv().unwrap();
        assert!(!asked.line.is_gone());
        drop(replies);
        let start = std::time::Instant::now();
        while !asked.line.is_gone() {
            assert!(start.elapsed() < Duration::from_secs(5), "nobody noticed");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn one_without_a_window_says_so_and_still_serves_terminals() {
        let folder = tempfile::tempdir().unwrap();
        let claim = |order| claim(folder.path(), &order).unwrap();
        let Claim::First(mut orders) = claim(to_phone()) else {
            panic!("nobody was there")
        };
        assert!(matches!(claim(Order::Show), Claim::Busy));
        assert!(matches!(claim(Order::Add(vec!["/a".into()])), Claim::Busy));
        let status = Order::Status { json: true };
        assert!(matches!(claim(status.clone()), Claim::Handed(_)));
        assert_eq!(orders.0.blocking_recv().unwrap().order, status);
    }
}
