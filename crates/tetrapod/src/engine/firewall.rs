//! Help for firewalld, the firewall that keeps a phone from reaching this
//! computer on Fedora and on many Arch installations.
//!
//! Tetrapod never changes the firewall and never asks it whether the port is
//! open: `queryPort`, `getRichRules`, `getServices`, `getZoneSettings2` and the
//! `firewall-cmd` program each open a password window. The two questions asked
//! here are free for everyone. So an open port cannot be known, only guessed
//! from the devices that did or did not reach this computer.

/// The commands to show. Never run by Tetrapod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirewallHelp {
    /// What the user types to receive files, one command per line.
    pub open: Vec<String>,
    /// What undoes it.
    pub undo: Vec<String>,
}

/// The commands that let `network` alone reach `port`, in TCP for the files and
/// in UDP for the announcements.
pub fn help(zone: &str, network: &str, port: u16) -> FirewallHelp {
    let commands = |change: &str| {
        let rule = |protocol: &str| {
            format!(
                "sudo firewall-cmd --permanent --zone={zone} --{change}-rich-rule='rule \
                 family=\"ipv4\" source address=\"{network}\" port port=\"{port}\" \
                 protocol=\"{protocol}\" accept'"
            )
        };
        vec![
            rule("tcp"),
            rule("udp"),
            "sudo firewall-cmd --reload".to_string(),
        ]
    };
    FirewallHelp {
        open: commands("add"),
        undo: commands("remove"),
    }
}

/// The zone firewalld puts `card` in. `None` when firewalld does not run.
#[cfg(target_os = "linux")]
pub async fn zone_of(card: &str) -> Option<String> {
    let ask = async {
        let system = zbus::Connection::system().await?;
        // Asked of the bus itself: a call to firewalld would start it.
        let bus = "org.freedesktop.DBus";
        let runs: bool = system
            .call_method(
                Some(bus),
                "/org/freedesktop/DBus",
                Some(bus),
                "NameHasOwner",
                &(firewalld::NAME,),
            )
            .await?
            .body()
            .deserialize()?;
        if !runs {
            return Ok(None);
        }
        firewalld::zone_of(&system, card).await.map(Some)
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

#[cfg(not(target_os = "linux"))]
pub async fn zone_of(_card: &str) -> Option<String> {
    None
}

#[cfg(target_os = "linux")]
mod firewalld {
    use zbus::Connection;

    pub const NAME: &str = "org.fedoraproject.FirewallD1";
    const PATH: &str = "/org/fedoraproject/FirewallD1";
    const ZONES: &str = "org.fedoraproject.FirewallD1.zone";

    pub async fn zone_of(bus: &Connection, card: &str) -> zbus::Result<String> {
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
            let zone = zone_of(&client, "enp6s0").await.ok();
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commands_open_the_port_to_the_local_network_alone() {
        let help = help("public", "192.168.1.0/24", 53317);
        assert_eq!(
            help.open,
            [
                "sudo firewall-cmd --permanent --zone=public --add-rich-rule='rule family=\"ipv4\" \
                 source address=\"192.168.1.0/24\" port port=\"53317\" protocol=\"tcp\" accept'",
                "sudo firewall-cmd --permanent --zone=public --add-rich-rule='rule family=\"ipv4\" \
                 source address=\"192.168.1.0/24\" port port=\"53317\" protocol=\"udp\" accept'",
                "sudo firewall-cmd --reload",
            ]
        );
        assert!(help.undo[0].contains("--remove-rich-rule='rule family=\"ipv4\""));
        assert_eq!(help.undo.len(), 3);
    }
}
