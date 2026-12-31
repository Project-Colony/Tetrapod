//! `tetrapod status`, for a script and for a reader.

use crate::NAME;
use crate::engine::State;
use crate::engine::state::{Phase, Reception, Standing, Wait};
use crate::i18n::{t, t_with};
use crate::{screens, wording};
use serde_json::{Value, json};

/// What Tetrapod does, or, when it does not run, what it knows and keeps.
pub fn write(state: &State, is_running: bool, json: bool) -> String {
    if json {
        for_script(state, is_running).to_string()
    } else {
        for_reader(state, is_running)
    }
}

/// The keys and the words are English and do not change.
fn for_script(state: &State, is_running: bool) -> Value {
    let devices = state.devices.iter().map(|device| {
        json!({
            "name": device.name,
            "code": device.fingerprint.code(),
            "kind": device.kind,
            "known": matches!(device.standing, Standing::Known(_)),
            // Nobody has looked.
            "here": is_running.then_some(device.here),
        })
    });
    let transfers = state.transfers.iter().map(|transfer| {
        let (phase, why) = match &transfer.phase {
            Phase::Waiting(wait) => ("waiting", Some(waits_for(*wait))),
            Phase::Preparing => ("preparing", None),
            Phase::Asking => ("asking", None),
            Phase::Pin { .. } => ("pin", None),
            Phase::Moving => ("moving", None),
            Phase::Done => ("done", None),
            Phase::Stopped(_) => ("stopped", None),
        };
        json!({
            "device": transfer.peer.name,
            "code": transfer.peer.fingerprint.code(),
            "direction": transfer.direction,
            "state": phase,
            "waits_for": why,
            "text": transfer.text.is_some(),
            "files": transfer.files,
            "bytes": transfer.bytes,
            "failed": transfer.failures.len(),
        })
    });
    let port = match state.reception {
        Reception::Open { port } => Some(port),
        _ => None,
    };
    json!({
        "running": is_running,
        "version": env!("CARGO_PKG_VERSION"),
        "name": is_running.then_some(&state.me.name),
        "port": port,
        "devices": devices.collect::<Vec<_>>(),
        "transfers": transfers.collect::<Vec<_>>(),
    })
}

fn waits_for(wait: Wait) -> &'static str {
    match wait {
        Wait::Turn => "turn",
        Wait::Away => "device",
        Wait::Cut => "rest",
        Wait::Busy => "busy",
        Wait::Stuck => "receiving screen",
        Wait::Blocked => "wrong pins",
        Wait::Outdated | Wait::Secrets => "answer",
    }
}

fn for_reader(state: &State, is_running: bool) -> String {
    let mut lines = vec![match state.reception {
        _ if !is_running => t_with("status_not_running", &[("name", NAME)]),
        Reception::Open { port } => t_with("status_open", &[("port", &port.to_string())]),
        _ => t("status_closed").to_string(),
    }];
    lines.extend(state.devices.iter().map(|device| {
        let is_known = matches!(device.standing, Standing::Known(_));
        let key = match (is_known, device.here) {
            (true, false) if is_running => "status_away",
            (true, _) => "status_known",
            (false, _) => "status_unknown",
        };
        let code = device.fingerprint.code();
        format!("  {code}  {}, {}", device.name, t(key))
    }));
    lines.extend(state.transfers.iter().map(|transfer| {
        let now = screens::devices::progress(transfer).map(|now| now.text);
        let what = wording::what(transfer);
        let now = now.unwrap_or_default();
        wording::about(&transfer.peer.name, &format!("{what}, {now}"))
    }));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::{self, with_globals};
    use crate::engine::state::Transfer;

    #[test]
    fn the_status_is_for_scripts_and_says_no_text() {
        with_globals(|| {
            let mut state = demo::busy();
            state.transfers.push(Transfer {
                text: Some("secret-1234".into()),
                title: "secret-1234".to_string(),
                phase: Phase::Waiting(Wait::Away),
                ..demo::sending()
            });
            let said = for_script(&state, true);
            assert_eq!(said["port"], 53317);
            assert_eq!(said["devices"][0]["code"], "017E");
            assert_eq!(said["devices"][2]["known"], false);
            assert_eq!(said["transfers"][0]["state"], "moving");
            assert_eq!(said["transfers"][0]["files"]["total"], 12);
            assert_eq!(said["transfers"][0]["direction"], "sending");
            assert_eq!(said["transfers"][1]["waits_for"], "device");
            for text in [said.to_string(), for_reader(&state, true)] {
                assert!(!text.contains("secret"), "{text}");
            }
        });
    }

    #[test]
    fn what_waits_is_told_when_nothing_runs() {
        with_globals(|| {
            let mut state = demo::calm();
            state.reception = Reception::Starting;
            state.devices.truncate(1);
            state.devices[0].here = false;
            state.transfers = vec![Transfer {
                phase: Phase::Waiting(Wait::Away),
                bytes: Default::default(),
                ..demo::sending()
            }];
            let said = for_script(&state, false);
            assert_eq!(said["running"], false);
            assert_eq!(said["devices"][0]["here"], Value::Null, "nobody knows");
            assert_eq!(said["transfers"][0]["waits_for"], "device");
            let text = for_reader(&state, false);
            let expected = "Tetrapod ne tourne pas.\n  017E  Téléphone, connu\n\
                Téléphone\u{a0}: 12 fichiers, envoi à son retour";
            assert_eq!(text, expected);
        });
    }
}
