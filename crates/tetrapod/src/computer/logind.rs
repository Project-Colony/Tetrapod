//! logind says when the computer goes to sleep and when it wakes up.

use futures_util::StreamExt;
use futures_util::stream::{self, BoxStream};
use zbus::{Connection, Proxy};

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    use tokio::time::timeout;
    use zbus::object_server::SignalEmitter;

    struct Manager;

    #[zbus::interface(name = "org.freedesktop.login1.Manager")]
    impl Manager {
        #[zbus(signal)]
        async fn prepare_for_sleep(emitter: &SignalEmitter<'_>, sleeps: bool) -> zbus::Result<()>;
    }

    #[tokio::test]
    async fn waking_up_is_heard_and_falling_asleep_is_not() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let server = zbus::connection::Builder::unix_stream(theirs)
            .server(zbus::Guid::generate())
            .p2p()
            .serve_at(PATH, Manager)
            .build();
        let client = zbus::connection::Builder::unix_stream(ours).p2p().build();
        let (server, client) = tokio::try_join!(server, client).unwrap();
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
