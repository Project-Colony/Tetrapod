//! What a terminal asks: `send --to` and `status`. The errands are followed in
//! the same way by the program with its window and by one that a terminal
//! started without any, [`run`].

use crate::engine::clean::is_deceptive;
use crate::engine::state::{Phase, Reception, Standing, State, Transfer, Wait};
use crate::engine::{Door, Engine, Event, Failure, Fingerprint, Setup, Update};
use crate::i18n::{t, t_with};
use crate::instance::{Asked, Line, Order, Orders, Reply};
use crate::preferences::{self, Prefs};
use crate::{NAME, places, screens, wording};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How a command ends, for a script. A command line that makes no sense ends
/// with [`USAGE`], as `sysexits.h` has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum End {
    /// Every file arrived, or the device needed none.
    Done = 0,
    Failed = 1,
    Refused = 2,
    NotFound = 3,
    /// Some of the files arrived.
    Partly = 4,
    /// Several devices have this name.
    Ambiguous = 5,
}

pub const USAGE: u8 = 64;

/// For a device that is known to be away to answer after all. A search and a
/// question fit in it.
pub const LOOKS_FOR: Duration = Duration::from_secs(8);

/// How often [`Errands::follow`] is needed when nothing else happens: for a
/// device that is not found, and a terminal that is gone.
pub const PULSE: Duration = Duration::from_secs(1);

/// The failures written at the end. The others are counted.
const MOST_FAILURES: usize = 20;

/// The transfers that terminals wait for.
#[derive(Default)]
pub struct Errands {
    last: u64,
    all: Vec<Errand>,
}

struct Errand {
    /// The number of its transfer, given to the engine.
    ticket: u64,
    /// Ends once the parcel is in the outbox.
    later: bool,
    begun: Instant,
    /// It left once: from then on it is waited for as long as it takes.
    has_left: bool,
    /// What was last said.
    told: String,
    line: Line,
}

impl Errands {
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// Does what a terminal asks. Orders for a window are not for here.
    pub fn take(&mut self, asked: Asked, state: &State, engine: &Engine) {
        match asked.order {
            Order::Send { to, files, later } => {
                let device = match find(&to, state) {
                    Ok(device) => device,
                    Err((end, text)) => return asked.line.end(end, text),
                };
                self.last += 1;
                let files = files.into_iter().map(PathBuf::from).collect();
                engine.post(self.last, device, files, later);
                self.all.push(Errand {
                    ticket: self.last,
                    later,
                    begun: Instant::now(),
                    has_left: false,
                    told: String::new(),
                    line: asked.line,
                });
            }
            Order::Status { json } => {
                let text = if json {
                    status(state).to_string()
                } else {
                    status_text(state)
                };
                asked.line.end(End::Done, text);
            }
            Order::Run | Order::Show | Order::Add(_) => {}
        }
    }

    /// Tells each terminal how far its transfer is, and forgets those that are
    /// told all. Without a window, nobody can type a PIN.
    pub fn follow(&mut self, state: &State, engine: &Engine, has_window: bool) {
        self.all.retain_mut(|errand| {
            let mut transfers = state.transfers.iter();
            let transfer = transfers.find(|one| one.ticket == Some(errand.ticket));
            // The engine has not said anything yet.
            let Some(transfer) = transfer else {
                return true;
            };
            errand.follow(transfer, engine, has_window)
        });
    }

    /// The end of a transfer comes with its event: the state can miss it.
    pub fn finished(&mut self, transfer: &Transfer) {
        self.all.retain(|errand| {
            let is_its = transfer.ticket == Some(errand.ticket);
            if is_its {
                let (end, text) = outcome(transfer);
                errand.line.end(end, text);
            }
            !is_its
        });
    }

    /// The user stops all of them.
    pub fn cancel(&self, state: &State, engine: &Engine) {
        for transfer in &state.transfers {
            if self
                .all
                .iter()
                .any(|one| transfer.ticket == Some(one.ticket))
            {
                engine.cancel(transfer.id);
            }
        }
    }
}

impl Errand {
    /// Gives whether there is more to tell.
    fn follow(&mut self, transfer: &Transfer, engine: &Engine, has_window: bool) -> bool {
        let name = [("name", transfer.peer.name.as_str())];
        let end = |end, key| {
            engine.cancel(transfer.id);
            self.line.end(end, t_with(key, &name));
            false
        };
        if self.later {
            self.line.end(End::Done, t_with("terminal_later", &name));
            return false;
        }
        // Ctrl+C.
        if self.line.is_gone() {
            engine.cancel(transfer.id);
            return false;
        }
        self.has_left |= transfer.is_running();
        if !self.has_left && self.begun.elapsed() > LOOKS_FOR && transfer.wait() == Some(Wait::Away)
        {
            return end(End::NotFound, "terminal_away");
        }
        if matches!(transfer.phase, Phase::Pin { .. }) && !has_window {
            return end(End::Failed, "terminal_pin");
        }
        if let Some(now) = screens::devices::progress(transfer) {
            let text = wording::about(&transfer.peer.name, &now.text);
            if self.told != text {
                self.line.say(text.clone());
                self.told = text;
            }
        }
        true
    }
}

/// The known device that has this name or this code. Only a known one: anybody
/// on the network can take a name.
fn find(typed: &str, state: &State) -> Result<Fingerprint, (End, String)> {
    let typed = typed.trim();
    let is_named = |name: &str| name.to_lowercase() == typed.to_lowercase();
    let named: Vec<_> = state
        .devices
        .iter()
        .filter(|device| {
            is_named(&device.name) || device.fingerprint.code().eq_ignore_ascii_case(typed)
        })
        .collect();
    let known: Vec<_> = named
        .iter()
        .filter(|device| matches!(device.standing, Standing::Known(_)))
        .collect();
    let name = [("name", typed)];
    match known.as_slice() {
        [one] => Ok(one.fingerprint.clone()),
        [] if named.is_empty() => Err((End::NotFound, t_with("terminal_not_found", &name))),
        [] => Err((End::NotFound, t_with("terminal_unknown", &name))),
        several => {
            let lines = several
                .iter()
                .map(|device| format!("  {}  {}", device.fingerprint.code(), device.name));
            let lines = lines.collect::<Vec<_>>().join("\n");
            let text = t_with("terminal_ambiguous", &name);
            Err((End::Ambiguous, format!("{text}\n{lines}")))
        }
    }
}

/// What came of a transfer, for a terminal.
fn outcome(transfer: &Transfer) -> (End, String) {
    let has_part = transfer.files.done > 0;
    let is_partly = !transfer.is_whole() && has_part;
    let end = match &transfer.phase {
        Phase::Done if !is_partly => End::Done,
        _ if has_part => End::Partly,
        Phase::Stopped(Failure::Refused | Failure::CancelledByPeer) => End::Refused,
        _ => End::Failed,
    };
    let what = wording::what(transfer);
    let vars = [("name", transfer.peer.name.as_str()), ("what", &what)];
    let mut lines = match &transfer.phase {
        Phase::Stopped(why) => vec![t_with("not_sent", &vars), wording::explain(why)],
        _ if !has_part => vec![
            t_with("result_nothing", &vars),
            t("result_nothing_desc").to_string(),
        ],
        _ => vec![t_with("sent", &vars)],
    };
    let failures = transfer.failures.iter().take(MOST_FAILURES);
    // A name of a file can hold what a terminal obeys.
    lines.extend(failures.map(|file| {
        let name: String = file.name.chars().filter(|c| !is_deceptive(*c)).collect();
        format!("  {}", wording::about(&name, &wording::explain(&file.why)))
    }));
    let others = transfer.failures.len().saturating_sub(MOST_FAILURES) as u64;
    if others > 0 {
        lines.push(format!("  {}", wording::others(others)));
    }
    (end, lines.join("\n"))
}

/// The state for a script. The keys and the words are English and do not
/// change.
fn status(state: &State) -> Value {
    let devices = state.devices.iter().map(|device| {
        json!({
            "name": device.name,
            "code": device.fingerprint.code(),
            "kind": device.kind,
            "known": matches!(device.standing, Standing::Known(_)),
            "here": device.here,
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
        "running": true,
        "version": env!("CARGO_PKG_VERSION"),
        "name": state.me.name,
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
        Wait::Outdated => "answer",
    }
}

fn status_text(state: &State) -> String {
    let mut lines = vec![match state.reception {
        Reception::Open { port } => t_with("status_open", &[("port", &port.to_string())]),
        _ => t("status_closed").to_string(),
    }];
    lines.extend(state.devices.iter().map(|device| {
        let is_known = matches!(device.standing, Standing::Known(_));
        let key = match (is_known, device.here) {
            (true, true) => "status_known",
            (true, false) => "status_away",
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

/// The answer to `status` when no Tetrapod runs.
pub fn not_running(json: bool) -> String {
    if json {
        json!({ "running": false }).to_string()
    } else {
        t_with("status_not_running", &[("name", NAME)])
    }
}

/// Runs the engine for a terminal, without a window, until `order` is done and
/// so is what other terminals asked meanwhile. Nobody is there to answer, so
/// nothing can be received.
pub fn run(order: Order, orders: Orders) -> ExitCode {
    let path = preferences::file_path();
    let loaded = path.as_deref().map(preferences::load);
    let prefs = loaded.and_then(Result::ok).unwrap_or_default();
    prefs.apply();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let ended = runtime.and_then(|runtime| runtime.block_on(work(prefs, order, orders)));
    ended.unwrap_or_else(|error| {
        eprintln!("{}: {error}", NAME);
        ExitCode::from(End::Failed as u8)
    })
}

async fn work(prefs: Prefs, order: Order, mut orders: Orders) -> std::io::Result<ExitCode> {
    let mut settings = prefs.transfers;
    settings.door = Door::Nobody;
    let computer = Arc::new(crate::computer::ThisComputer);
    let setup = Setup::new(places::engine()?, settings, computer);
    let (engine, mut updates) = Engine::start(setup)?;
    let (line, mut replies) = Line::open();
    let mut own = Some(Asked { order, line });
    let mut printer = Printer::default();
    let mut code = None;
    let mut state = State::default();
    let mut errands = Errands::default();
    let mut pulse = tokio::time::interval(PULSE);
    let mut is_stopping = false;
    let stop = tokio::signal::ctrl_c();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            update = updates.next() => match update {
                Some(Update::State(new)) => state = *new,
                Some(Update::Event(event)) => if let Event::Finished(transfer) = *event {
                    errands.finished(&transfer);
                },
                None => break,
            },
            Some(asked) = orders.next() => errands.take(asked, &state, &engine),
            Some(reply) = replies.recv() => code = printer.print(reply).or(code),
            _ = pulse.tick() => {}
            _ = &mut stop, if !is_stopping => {
                is_stopping = true;
                errands.cancel(&state, &engine);
            }
        }
        match &state.reception {
            Reception::Starting => continue,
            Reception::NoIdentity(why) => {
                printer.clear();
                eprintln!("{}", wording::explain(why));
                return Ok(ExitCode::from(End::Failed as u8));
            }
            _ => {}
        }
        if let Some(asked) = own.take() {
            errands.take(asked, &state, &engine);
        }
        errands.follow(&state, &engine, false);
        if errands.is_empty() {
            break;
        }
    }
    // What ended in this last round is still to be printed.
    while let Ok(reply) = replies.try_recv() {
        code = printer.print(reply).or(code);
    }
    // The other device is told, which can take some seconds.
    tokio::task::spawn_blocking(move || drop(engine)).await?;
    Ok(ExitCode::from(code.unwrap_or(End::Failed as u8)))
}

/// Writes the replies: how far it is on one line that changes, only for
/// somebody who looks, then the end.
#[derive(Default)]
pub struct Printer {
    has_line: bool,
}

impl Printer {
    /// Gives the exit code once it is known.
    pub fn print(&mut self, reply: Reply) -> Option<u8> {
        use std::io::{IsTerminal, Write};
        match reply {
            Reply::News(text) => {
                let mut out = std::io::stderr();
                if out.is_terminal() {
                    let _ = write!(out, "\r\x1b[K{text}");
                    let _ = out.flush();
                    self.has_line = true;
                }
                None
            }
            Reply::End { code, text } => {
                self.clear();
                if code == End::Done as u8 {
                    println!("{text}");
                } else {
                    eprintln!("{text}");
                }
                Some(code)
            }
        }
    }

    pub fn clear(&mut self) {
        if std::mem::take(&mut self.has_line) {
            eprint!("\r\x1b[K");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::{self, LAPTOP, PHONE, TABLET, with_globals};
    use crate::engine::state::{Count, FailedFile};
    use crate::engine::{Accept, Command};

    fn finished(phase: Phase, done: u64) -> Transfer {
        Transfer {
            phase,
            files: Count { done, total: 12 },
            ..demo::sending()
        }
    }

    #[test]
    fn a_device_is_found_by_its_name_or_its_code_when_it_is_known() {
        with_globals(|| {
            let mut state = demo::calm();
            let find = |state: &State, name: &str| find(name, state).map_err(|(end, _)| end);
            let phone = Ok(demo::fingerprint(PHONE));
            assert_eq!(find(&state, "Téléphone"), phone);
            assert_eq!(find(&state, " TÉLÉPHONE "), phone);
            assert_eq!(find(&state, "017e"), phone);
            assert_eq!(find(&state, "Télé"), Err(End::NotFound));
            // Its code is on the screen, and is not a proof.
            assert_eq!(find(&state, "Tablette"), Err(End::NotFound));
            assert_eq!(find(&state, "A3F9"), Err(End::NotFound));

            // A stranger that takes the name changes nothing.
            state.devices[2].name = "Téléphone".to_string();
            state.devices[2].standing = Standing::Impostor { known_as: None };
            assert_eq!(find(&state, "Téléphone"), phone);
            // The user said that both are his.
            state.devices[2].standing = Standing::Known(Accept::Ask);
            assert_eq!(find(&state, "Téléphone"), Err(End::Ambiguous));
            assert_eq!(find(&state, "A3F9"), Ok(demo::fingerprint(TABLET)));
            let (_, text) = super::find("Téléphone", &state).unwrap_err();
            assert!(text.contains("017E") && text.contains("A3F9"), "{text}");
        });
    }

    #[test]
    fn each_end_has_its_code() {
        with_globals(|| {
            let partly = |failures| Transfer {
                failures,
                ..finished(Phase::Done, 5)
            };
            for (transfer, end) in [
                (finished(Phase::Done, 12), End::Done),
                // It has them already.
                (finished(Phase::Done, 0), End::Done),
                (partly(vec![]), End::Partly),
                (finished(Phase::Stopped(Failure::Refused), 0), End::Refused),
                (
                    finished(Phase::Stopped(Failure::CancelledByPeer), 3),
                    End::Partly,
                ),
                (finished(Phase::Stopped(Failure::Busy), 0), End::Failed),
                (finished(Phase::Stopped(Failure::Vanished), 0), End::Failed),
            ] {
                assert_eq!(outcome(&transfer).0, end, "{:?}", transfer.phase);
            }
            let hostile = FailedFile {
                name: "a\u{1b}[2J\n.txt".to_string(),
                why: Failure::Vanished,
            };
            let (_, text) = outcome(&partly(vec![hostile]));
            assert!(text.contains("a[2J.txt\u{a0}: "), "{text:?}");
            assert!(!text.contains('\u{1b}'));
        });
    }

    /// The transfer of the first errand, in this phase.
    fn during(phase: Phase) -> State {
        let mut state = demo::calm();
        state.transfers = vec![Transfer {
            ticket: Some(1),
            ..finished(phase, 0)
        }];
        state
    }

    #[test]
    fn a_terminal_waits_until_the_end_and_can_stop() {
        with_globals(|| {
            let (engine, mut commands) = Engine::recorded();
            let mut errands = Errands::default();
            let mut begin = |errands: &mut Errands, later| {
                let (line, replies) = Line::open();
                let order = Order::Send {
                    to: "PC portable".to_string(),
                    files: vec!["/a".into()],
                    later,
                };
                errands.take(Asked { order, line }, &demo::calm(), &engine);
                let posted = Command::Post {
                    ticket: errands.last,
                    to: demo::fingerprint(LAPTOP),
                    paths: vec!["/a".into()],
                    later,
                };
                let mut asked: Vec<_> = std::iter::from_fn(|| commands.try_recv().ok()).collect();
                assert_eq!(asked.pop(), Some(posted));
                (replies, asked)
            };

            let (mut replies, _) = begin(&mut errands, false);
            errands.follow(&demo::calm(), &engine, true);
            assert!(replies.try_recv().is_err(), "nothing to say yet");
            let moving = during(Phase::Moving);
            errands.follow(&moving, &engine, true);
            errands.follow(&moving, &engine, true);
            let said = Reply::News("Téléphone\u{a0}: 62\u{a0}%, 9\u{a0}Mo/s".to_string());
            assert_eq!(replies.try_recv(), Ok(said));
            assert!(replies.try_recv().is_err(), "once");
            // Cut on the way: it is waited for.
            errands.follow(&during(Phase::Waiting(Wait::Cut)), &engine, true);
            assert!(!errands.is_empty());
            drop(replies);
            errands.follow(&moving, &engine, true);
            assert!(errands.is_empty(), "Ctrl+C");

            let (mut replies, before) = begin(&mut errands, true);
            assert_eq!(before, [Command::Cancel(demo::sending().id)]);
            let mut state = during(Phase::Waiting(Wait::Away));
            state.transfers[0].ticket = Some(2);
            errands.follow(&state, &engine, true);
            let Ok(Reply::End { code: 0, .. }) = replies.try_recv() else {
                panic!("--later does not wait");
            };
            assert!(errands.is_empty());
        });
    }

    #[test]
    fn a_device_that_stays_away_is_not_found() {
        with_globals(|| {
            let (engine, _commands) = Engine::recorded();
            let (line, mut replies) = Line::open();
            let mut errands = Errands {
                last: 1,
                all: vec![Errand {
                    ticket: 1,
                    later: false,
                    begun: Instant::now(),
                    has_left: false,
                    told: String::new(),
                    line,
                }],
            };
            let away = during(Phase::Waiting(Wait::Away));
            errands.follow(&away, &engine, true);
            assert!(!errands.is_empty(), "it may answer");
            errands.all[0].begun -= LOOKS_FOR + PULSE;
            errands.follow(&away, &engine, true);
            let ends = std::iter::from_fn(|| replies.try_recv().ok());
            let ends: Vec<_> = ends.collect();
            let is_not_found = |reply: &Reply| matches!(reply, Reply::End { code: 3, .. });
            assert!(ends.iter().any(is_not_found), "{ends:?}");
        });
    }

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
            let said = status(&state);
            assert_eq!(said["port"], 53317);
            assert_eq!(said["devices"][0]["code"], "017E");
            assert_eq!(said["devices"][2]["known"], false);
            assert_eq!(said["transfers"][0]["state"], "moving");
            assert_eq!(said["transfers"][0]["files"]["total"], 12);
            assert_eq!(said["transfers"][0]["direction"], "sending");
            assert_eq!(said["transfers"][1]["waits_for"], "device");
            for text in [said.to_string(), status_text(&state)] {
                assert!(!text.contains("secret"), "{text}");
            }
        });
    }
}
