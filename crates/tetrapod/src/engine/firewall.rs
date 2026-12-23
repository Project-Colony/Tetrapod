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

/// A network of this computer, and the zone firewalld puts its card in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    pub zone: String,
    /// As a rule writes it: `192.168.1.0/24`.
    pub network: String,
}

/// The commands that let the local networks alone reach `port` in TCP, for the
/// files, and `call_port` in UDP, for the announcements.
pub fn help(openings: &[Opening], port: u16, call_port: u16) -> FirewallHelp {
    let commands = |change: &str| {
        let rule = |opening: &Opening, port: u16, protocol: &str| {
            let Opening { zone, network } = opening;
            format!(
                "sudo firewall-cmd --permanent --zone={zone} --{change}-rich-rule='rule \
                 family=\"ipv4\" source address=\"{network}\" port port=\"{port}\" \
                 protocol=\"{protocol}\" accept'"
            )
        };
        let mut lines: Vec<String> = Vec::new();
        for opening in openings {
            for line in [rule(opening, port, "tcp"), rule(opening, call_port, "udp")] {
                // A cable and a Wi-Fi card can be on the same network.
                if !lines.contains(&line) {
                    lines.push(line);
                }
            }
        }
        lines.push("sudo firewall-cmd --reload".to_string());
        lines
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
    use std::path::{Path, PathBuf};

    fn opening(zone: &str, network: &str) -> Opening {
        Opening {
            zone: zone.to_string(),
            network: network.to_string(),
        }
    }

    #[test]
    fn the_commands_open_the_port_to_the_local_network_alone() {
        let help = help(&[opening("public", "192.168.1.0/24")], 53317, 53317);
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
        assert_eq!(
            help.undo[0],
            help.open[0].replace("--add-rich-rule", "--remove-rich-rule")
        );
        assert_eq!(help.undo.len(), 3);
    }

    #[test]
    fn each_network_is_opened_once_and_the_call_keeps_its_port() {
        let openings = [
            opening("home", "172.16.0.0/16"),
            opening("home", "172.16.0.0/16"),
            opening("public", "10.0.0.0/8"),
        ];
        let help = help(&openings, 53318, 53317);
        assert_eq!(help.open.len(), 2 + 2 + 1, "{:#?}", help.open);
        assert!(help.open[0].contains("--zone=home "));
        assert!(help.open[0].contains("port=\"53318\" protocol=\"tcp\""));
        assert!(help.open[1].contains("port=\"53317\" protocol=\"udp\""));
        assert!(help.open[2].contains("--zone=public "));
        assert!(help.open[2].contains("\"10.0.0.0/8\""));
    }

    fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }

    /// Any other question to firewalld opens a password window on the desktop
    /// of the user.
    #[test]
    fn only_the_free_questions_of_firewalld_are_in_the_code() {
        const FREE: [&str; 3] = ["getDefaultZone", "getActiveZones", "getZoneOfInterface"];
        let mut files = Vec::new();
        sources(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        assert!(files.len() > 50, "the sources are read");
        let service = ["org.fedoraproject", "FirewallD1"].join(".");
        let mut asked = 0;
        for path in files {
            let code = std::fs::read_to_string(&path).unwrap();
            // The tests come last in each file, and may name what is forbidden.
            let code = code.split("#[cfg(test)]").next().unwrap();
            let is_here = path.ends_with("firewall.rs");
            assert!(is_here || !code.contains(&service), "{}", path.display());
            assert!(
                !code.contains("Command::new(\"firewall") && !code.contains("Command::new(\"sudo"),
                "{} runs a command of the firewall",
                path.display()
            );
            if !is_here {
                continue;
            }
            for word in code.split('"').skip(1).step_by(2) {
                let starts = ["get", "query", "set", "add", "remove", "change", "list"];
                let is_question = word.chars().all(char::is_alphanumeric)
                    && starts.iter().any(|start| {
                        word.strip_prefix(start)
                            .is_some_and(|rest| rest.starts_with(char::is_uppercase))
                    });
                if is_question {
                    assert!(FREE.contains(&word), "{word} asks for the password");
                    asked += 1;
                }
            }
        }
        assert_eq!(asked, 2, "both questions were seen");
    }
}
