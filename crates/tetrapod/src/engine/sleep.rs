//! Knowing that the computer slept: the sockets that were open before hear
//! nothing any more, and it may have woken up on another network.

use futures_util::stream::BoxStream;
#[cfg(target_os = "linux")]
pub use logind::wakes;
use std::time::Duration;

/// More than two clocks can drift apart between two looks at them.
const GAP: Duration = Duration::from_secs(10);

/// Whether the computer slept while `steady` went by on a clock that stops
/// meanwhile, and `wall` on one that does not. This is enough where no service
/// tells.
pub fn slept(wall: Duration, steady: Duration) -> bool {
    wall > steady + GAP
}

#[cfg(not(target_os = "linux"))]
pub fn wakes() -> BoxStream<'static, ()> {
    Box::pin(futures_util::stream::pending())
}

#[cfg(target_os = "linux")]
mod logind {
    use super::BoxStream;
    use futures_util::{StreamExt, stream};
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
            async fn prepare_for_sleep(
                emitter: &SignalEmitter<'_>,
                sleeps: bool,
            ) -> zbus::Result<()>;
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_night_is_told_from_a_slow_moment() {
        let seconds = Duration::from_secs;
        assert!(slept(seconds(28_800), seconds(5)));
        assert!(!slept(seconds(6), seconds(5)));
        assert!(!slept(seconds(300), seconds(300)), "a busy computer");
        assert!(!slept(seconds(0), seconds(5)), "a clock set back");
    }
}
