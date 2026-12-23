//! The one question Tetrapod has for firewalld: the zone of a network card.
//! `queryPort`, `getRichRules`, `getServices`, `getZoneSettings2` and the
//! `firewall-cmd` program each open a password window. The two calls used here
//! are free for everyone.

use zbus::Connection;

const NAME: &str = "org.fedoraproject.FirewallD1";
const PATH: &str = "/org/fedoraproject/FirewallD1";
const ZONES: &str = "org.fedoraproject.FirewallD1.zone";

/// The zone firewalld puts `card` in. `None` when firewalld does not run.
pub async fn zone_of(card: &str) -> Option<String> {
    let ask = async {
        let system = Connection::system().await?;
        // Asked of the bus itself: a call to firewalld would start it.
        let bus = "org.freedesktop.DBus";
        let runs: bool = system
            .call_method(
                Some(bus),
                "/org/freedesktop/DBus",
                Some(bus),
                "NameHasOwner",
                &(NAME,),
            )
            .await?
            .body()
            .deserialize()?;
        if !runs {
            return Ok(None);
        }
        ask_zone(&system, card).await.map(Some)
    };
    match tokio::time::timeout(std::time::Duration::from_secs(3), ask).await {
        Ok(Ok(zone)) => zone,
        Ok(Err(error)) => {
            tracing::info!("cannot ask firewalld: {error}");
            None
        }
        Err(_) => None,
    }
}

async fn ask_zone(bus: &Connection, card: &str) -> zbus::Result<String> {
    let zone: String = bus
        .call_method(
            Some(NAME),
            PATH,
            Some(ZONES),
            "getZoneOfInterface",
            &(card,),
        )
        .await?
        .body()
        .deserialize()?;
    if is_zone(&zone) {
        return Ok(zone);
    }
    // A card in no zone is in the default one.
    let zone: String = bus
        .call_method(Some(NAME), PATH, Some(NAME), "getDefaultZone", &())
        .await?
        .body()
        .deserialize()?;
    if is_zone(&zone) {
        Ok(zone)
    } else {
        Err(zbus::Error::InvalidReply)
    }
}

/// The name goes into a command the user pastes in a terminal.
fn is_zone(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};

    /// firewalld as it answers someone without the password. A method that
    /// is not here is an error, and is one of those that would open the
    /// password window.
    #[derive(Clone)]
    struct Firewalld {
        card_zone: &'static str,
        default: &'static str,
        asked: Arc<Mutex<Vec<&'static str>>>,
    }

    struct Main(Firewalld);
    struct Zones(Firewalld);

    #[zbus::interface(name = "org.fedoraproject.FirewallD1")]
    impl Main {
        #[zbus(name = "getDefaultZone")]
        fn default_zone(&self) -> String {
            self.0.asked.lock().unwrap().push("getDefaultZone");
            self.0.default.to_string()
        }
    }

    #[zbus::interface(name = "org.fedoraproject.FirewallD1.zone")]
    impl Zones {
        #[zbus(name = "getZoneOfInterface")]
        fn zone_of_interface(&self, card: String) -> String {
            assert_eq!(card, "enp6s0");
            self.0.asked.lock().unwrap().push("getZoneOfInterface");
            self.0.card_zone.to_string()
        }
    }

    async fn asked(
        card_zone: &'static str,
        default: &'static str,
    ) -> (Option<String>, Vec<&'static str>) {
        let fake = Firewalld {
            card_zone,
            default,
            asked: Arc::default(),
        };
        let (ours, theirs) = UnixStream::pair().unwrap();
        let server = zbus::connection::Builder::unix_stream(theirs)
            .server(zbus::Guid::generate())
            .p2p()
            .serve_at(PATH, Main(fake.clone()))
            .serve_at(PATH, Zones(fake.clone()))
            .build();
        let client = zbus::connection::Builder::unix_stream(ours).p2p().build();
        let (_server, client) = tokio::try_join!(server, client).unwrap();
        let zone = ask_zone(&client, "enp6s0").await.ok();
        let asked = fake.asked.lock().unwrap().clone();
        (zone, asked)
    }

    #[tokio::test]
    async fn the_zone_of_the_card_is_found_with_free_questions_only() {
        let (zone, questions) = asked("home", "public").await;
        assert_eq!(zone.as_deref(), Some("home"));
        assert_eq!(questions, ["getZoneOfInterface"]);

        let (zone, questions) = asked("", "public").await;
        assert_eq!(zone.as_deref(), Some("public"), "in no zone by name");
        assert_eq!(questions, ["getZoneOfInterface", "getDefaultZone"]);
    }

    #[tokio::test]
    async fn a_zone_that_is_not_a_name_never_reaches_the_command() {
        let (zone, _) = asked("x; rm -rf ~", "'").await;
        assert_eq!(zone, None);
    }
}
