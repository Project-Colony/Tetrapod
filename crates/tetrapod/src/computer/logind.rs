//! logind says when the computer goes to sleep and when it wakes up, and lets a
//! program keep it awake.

use crate::NAME as PROGRAM;
use crate::engine::computer::Awake;
use crate::i18n::t;
use futures_util::StreamExt;
use futures_util::stream::{self, BoxStream};
use zbus::{Connection, OwnedFd, Proxy};

const NAME: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";

pub fn wakes() -> BoxStream<'static, ()> {
    let heard = async {
        let listening = async { hear(&Connection::system().await?).await };
        listening.await.unwrap_or_else(|error| {
            tracing::info!("logind does not say when the computer sleeps: {error}");
            Box::pin(stream::pending())
        })
    };
    Box::pin(stream::once(heard).flatten())
}

/// `PrepareForSleep` comes twice: with true before the sleep, with false
/// after it.
async fn hear(bus: &Connection) -> zbus::Result<BoxStream<'static, ()>> {
    let manager = Proxy::new(bus, NAME, PATH, MANAGER).await?;
    let signals = manager.receive_signal("PrepareForSleep").await?;
    let wakes = signals.filter_map(|signal| async move {
        let sleeps = signal.body().deserialize::<bool>().ok()?;
        (!sleeps).then_some(())
    });
    Ok(Box::pin(wakes))
}

/// Asks the computer not to go to sleep. It can again once the answer is
/// dropped, or when the program ends in any way: the lock is an open file.
///
/// Only sleep: the screen still goes dark and locks. Where the policy of the
/// system wants a password for this, logind says no and opens no window, since
/// the call does not allow it to ask.
pub async fn stay_awake() -> Option<Awake> {
    let ask = async { hold(&Connection::system().await?).await };
    match tokio::time::timeout(std::time::Duration::from_secs(3), ask).await {
        Ok(Ok(lock)) => Some(Box::new(lock)),
        Ok(Err(error)) => {
            tracing::info!("the computer may sleep during a transfer: {error}");
            None
        }
        Err(_) => None,
    }
}

async fn hold(bus: &Connection) -> zbus::Result<OwnedFd> {
    let manager = Proxy::new(bus, NAME, PATH, MANAGER).await?;
    let lock = ("sleep", PROGRAM, t("awake_why"), "block");
    manager.call("Inhibit", &lock).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::time::timeout;
    use zbus::object_server::SignalEmitter;

    #[derive(Default)]
    struct Manager(Arc<Mutex<Option<UnixStream>>>);

    #[zbus::interface(name = "org.freedesktop.login1.Manager")]
    impl Manager {
        #[zbus(signal)]
        async fn prepare_for_sleep(emitter: &SignalEmitter<'_>, sleeps: bool) -> zbus::Result<()>;

        /// Gives one end of a pair. The other one hears when it is closed.
        fn inhibit(&self, what: &str, who: &str, _why: &str, mode: &str) -> OwnedFd {
            assert_eq!((what, who, mode), ("sleep", "Tetrapod", "block"));
            let (given, kept) = UnixStream::pair().unwrap();
            *self.0.lock().unwrap() = Some(kept);
            std::os::fd::OwnedFd::from(given).into()
        }
    }

    async fn both_ends(manager: Manager) -> (Connection, Connection) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let server = zbus::connection::Builder::unix_stream(theirs)
            .server(zbus::Guid::generate())
            .p2p()
            .serve_at(PATH, manager)
            .build();
        let client = zbus::connection::Builder::unix_stream(ours).p2p().build();
        tokio::try_join!(server, client).unwrap()
    }

    #[tokio::test]
    async fn the_lock_ends_when_it_is_dropped() {
        use std::io::Read;
        let kept = Arc::<Mutex<Option<UnixStream>>>::default();
        let (_server, client) = both_ends(Manager(kept.clone())).await;
        let lock = hold(&client).await.unwrap();
        drop(client);
        let mut end = kept.lock().unwrap().take().unwrap();
        end.set_nonblocking(true).unwrap();
        let read = |end: &mut UnixStream| end.read(&mut [0]).map_err(|error| error.kind());
        assert_eq!(read(&mut end), Err(std::io::ErrorKind::WouldBlock), "held");
        drop(lock);
        assert_eq!(read(&mut end), Ok(0), "closed");
    }

    #[tokio::test]
    async fn waking_up_is_heard_and_falling_asleep_is_not() {
        let (server, client) = both_ends(Manager::default()).await;
        let mut wakes = hear(&client).await.unwrap();

        let emitter = SignalEmitter::new(&server, PATH).unwrap();
        Manager::prepare_for_sleep(&emitter, true).await.unwrap();
        let heard = timeout(Duration::from_millis(100), wakes.next()).await;
        assert!(heard.is_err(), "it only falls asleep");
        Manager::prepare_for_sleep(&emitter, false).await.unwrap();
        let heard = timeout(Duration::from_secs(5), wakes.next()).await;
        assert_eq!(heard, Ok(Some(())));
    }
}
