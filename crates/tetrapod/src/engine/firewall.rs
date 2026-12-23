//! Help for firewalld, the firewall that keeps a phone from reaching this
//! computer on Fedora and on many Arch installations.
//!
//! Tetrapod never changes the firewall and never asks it whether the port is
//! open: that question opens a password window. So an open port cannot be known,
//! only guessed from the devices that did or did not reach this computer.

use serde::{Deserialize, Serialize};

/// How many rules are remembered: four networks, or as many ports.
const MOST: usize = 8;

/// The commands to show. Never run by Tetrapod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirewallHelp {
    /// What the user types to receive files, one command per line.
    pub open: Vec<String>,
    /// What undoes it, and what was copied here for another port or another
    /// network.
    pub undo: Vec<String>,
}

/// A network of this computer, and the zone firewalld puts its card in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    pub zone: String,
    /// As a rule writes it: `192.168.1.0/24`.
    pub network: String,
}

/// A port that is open to one network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    zone: String,
    network: String,
    port: u16,
    protocol: Protocol,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Protocol {
    Tcp,
    Udp,
}

impl Rule {
    fn command(&self, change: &str) -> String {
        let Self {
            zone,
            network,
            port,
            protocol,
        } = self;
        let protocol = match protocol {
            Protocol::Tcp => "tcp",
            Protocol::Udp => "udp",
        };
        format!(
            "sudo firewall-cmd --permanent --zone={zone} --{change}-rich-rule='rule \
             family=\"ipv4\" source address=\"{network}\" port port=\"{port}\" \
             protocol=\"{protocol}\" accept'"
        )
    }
}

/// What lets the local networks alone reach `port` in TCP, for the files, and
/// `call_port` in UDP, for the announcements.
pub fn rules(openings: &[Opening], port: u16, call_port: u16) -> Vec<Rule> {
    let mut rules = Vec::new();
    for Opening { zone, network } in openings {
        for (port, protocol) in [(port, Protocol::Tcp), (call_port, Protocol::Udp)] {
            let rule = Rule {
                zone: zone.clone(),
                network: network.clone(),
                port,
                protocol,
            };
            // A cable and a Wi-Fi card can be on the same network.
            if !rules.contains(&rule) {
                rules.push(rule);
            }
        }
    }
    rules
}

/// The commands for the `rules` of now. Those that were `copied` before are only
/// undone.
pub fn help(rules: &[Rule], copied: &[Rule]) -> FirewallHelp {
    let older = copied.iter().filter(|rule| !rules.contains(rule));
    let commands = |rules: &mut dyn Iterator<Item = &Rule>, change| {
        let reload = "sudo firewall-cmd --reload".to_string();
        let lines = rules.map(|rule| rule.command(change));
        lines.chain([reload]).collect()
    };
    FirewallHelp {
        open: commands(&mut rules.iter(), "add"),
        undo: commands(&mut rules.iter().chain(older), "remove"),
    }
}

/// Adds the `rules` that were just copied to those `copied` before. Nobody can
/// say whether the user ran them, and undoing one that is not there is harmless,
/// so they are only forgotten when there are too many.
pub fn copy(copied: &mut Vec<Rule>, rules: Vec<Rule>) {
    copied.retain(|rule| !rules.contains(rule));
    copied.extend(rules);
    copied.drain(..copied.len().saturating_sub(MOST));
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
        let help = help(
            &rules(&[opening("public", "192.168.1.0/24")], 53317, 53317),
            &[],
        );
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
        let help = help(&rules(&openings, 53318, 53317), &[]);
        assert_eq!(help.open.len(), 2 + 2 + 1, "{:#?}", help.open);
        assert!(help.open[0].contains("--zone=home "));
        assert!(help.open[0].contains("port=\"53318\" protocol=\"tcp\""));
        assert!(help.open[1].contains("port=\"53317\" protocol=\"udp\""));
        assert!(help.open[2].contains("--zone=public "));
        assert!(help.open[2].contains("\"10.0.0.0/8\""));
    }

    #[test]
    fn what_was_opened_for_another_port_can_still_be_undone() {
        let home = [opening("home", "192.168.1.0/24")];
        let before = rules(&home, 53317, 53317);
        let mut copied = Vec::new();
        copy(&mut copied, before.clone());
        copy(&mut copied, before.clone());
        assert_eq!(copied, before);

        let now = rules(&home, 53318, 53317);
        let help = help(&now, &copied);
        assert_eq!(help.open.len(), 3);
        // The announcements still use the same rule.
        assert_eq!(help.undo.len(), 4, "{:#?}", help.undo);
        assert!(help.undo[0].contains("port=\"53318\" protocol=\"tcp\""));
        assert!(help.undo[2].contains("--remove-rich-rule"));
        assert!(help.undo[2].contains("port=\"53317\" protocol=\"tcp\""));
        assert!(help.undo[3].ends_with("--reload"));

        for port in 1..=20 {
            copy(&mut copied, rules(&home, port, 53317));
        }
        assert_eq!(copied.len(), MOST);
        assert!(copied.contains(&rules(&home, 20, 53317)[0]));
        let written = serde_json::to_string(&copied).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Rule>>(&written).unwrap(), copied);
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
            let is_here = path.ends_with("computer/firewalld.rs");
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

    /// The engine also has to run where there is no desktop.
    #[test]
    fn the_engine_knows_nothing_of_the_desktop() {
        let mut files = Vec::new();
        let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/engine");
        sources(&engine, &mut files);
        assert!(files.len() > 20, "the sources are read");
        let crates = [
            "arboard",
            "colony_ui",
            "dirs",
            "iced",
            "ksni",
            "rfd",
            "zbus",
        ];
        let modules = ["app", "computer", "desktop"];
        let mut outside = crates.map(|name| format!("{name}::")).to_vec();
        outside.extend(modules.map(|name| format!("crate::{name}")));
        for path in files {
            let code = std::fs::read_to_string(&path).unwrap();
            for line in code.lines().filter(|line| !line.trim().starts_with("//")) {
                let used = outside.iter().find(|name| line.contains(*name));
                assert_eq!(used, None, "{}: {line}", path.display());
            }
        }
    }
}
