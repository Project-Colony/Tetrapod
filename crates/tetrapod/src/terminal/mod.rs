//! What a terminal asks: `send --to` and `status`. The errands are followed in
//! the same way by the program with its window and by one that a terminal
//! started without any, [`run`].

mod alone;
pub mod status;

pub use alone::{Printer, run};

use crate::engine::clean::is_deceptive;
use crate::engine::state::{Phase, Reception, Standing, State, Transfer, Wait};
use crate::engine::{Engine, Failure, Fingerprint, Post};
use crate::i18n::{t, t_with};
use crate::instance::{Asked, Line, Order};
use crate::{screens, wording};
use std::path::PathBuf;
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
    /// What was asked before the engine knew any device.
    early: Vec<Asked>,
}

struct Errand {
    goal: Goal,
    /// Ends once the parcel is in the outbox.
    later: bool,
    /// Since when nothing on this side is in the way.
    begun: Instant,
    /// The device answered: from then on it is waited for as long as it takes.
    was_heard: bool,
    /// What was last said.
    told: String,
    line: Line,
}

/// The transfer of an errand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Goal {
    /// The number that was given to the engine, until it says which transfer
    /// that is.
    Ticket(u64),
    /// Its own number, which it keeps on the disk.
    Transfer(u64),
}

impl Goal {
    fn is(self, transfer: &Transfer) -> bool {
        match self {
            Self::Ticket(ticket) => transfer.ticket == Some(ticket),
            Self::Transfer(id) => transfer.id == id,
        }
    }
}

impl Errands {
    pub fn is_empty(&self) -> bool {
        self.all.is_empty() && self.early.is_empty()
    }

    fn is_later(&self) -> bool {
        let early = self.early.iter().map(|asked| &asked.order);
        let mut early = early.map(|order| matches!(order, Order::Send { later: true, .. }));
        self.all.iter().any(|errand| errand.later) || early.any(|later| later)
    }

    /// Does what a terminal asks. Orders for a window are not for here.
    pub fn take(&mut self, asked: Asked, state: &State, engine: &Engine) {
        if state.reception == Reception::Starting {
            return self.early.push(asked);
        }
        let Asked { order, line } = asked;
        let errand = |goal, later, was_heard, line| Errand {
            goal,
            later,
            begun: Instant::now(),
            was_heard,
            told: String::new(),
            line,
        };
        match order {
            Order::Send { .. } | Order::Follow { .. }
                if let Reception::NoIdentity(why) = &state.reception =>
            {
                line.end(End::Failed, wording::explain(why));
            }
            Order::Send {
                to,
                files,
                later,
                with_secrets,
            } => match find(&to, state) {
                Ok(device) => {
                    self.last += 1;
                    let post = Post {
                        paths: files.into_iter().map(PathBuf::from).collect(),
                        ticket: Some(self.last),
                        later,
                        with_secrets,
                        ..Post::default()
                    };
                    engine.post(device, post);
                    let goal = Goal::Ticket(self.last);
                    self.all.push(errand(goal, later, false, line));
                }
                Err((end, text)) => line.end(end, text),
            },
            Order::Follow { parcel, was_heard } => {
                let goal = Goal::Transfer(parcel);
                self.all.push(errand(goal, false, was_heard, line));
            }
            Order::Status { json } => line.end(End::Done, status::write(state, true, json)),
            Order::Run | Order::Show | Order::Add(_) => {}
        }
    }

    /// Tells each terminal how far its transfer is, and forgets those that are
    /// told all. Without a window, nobody can type a PIN.
    pub fn follow(&mut self, state: &State, engine: &Engine, has_window: bool) {
        if state.reception == Reception::Starting {
            return;
        }
        for asked in std::mem::take(&mut self.early) {
            self.take(asked, state, engine);
        }
        self.all.retain_mut(|errand| {
            let transfer = state.transfers.iter().find(|one| errand.goal.is(one));
            match (transfer, errand.goal) {
                (Some(transfer), _) => errand.follow(transfer, engine, has_window),
                // The engine has not said anything yet.
                (None, Goal::Ticket(_)) => true,
                (None, Goal::Transfer(_)) => {
                    errand.line.end(End::Failed, t("terminal_gone").to_string());
                    false
                }
            }
        });
    }

    /// The end of a transfer comes with its event: the state can miss it.
    pub fn finished(&mut self, transfer: &Transfer) {
        self.all.retain(|errand| {
            let is_its = errand.goal.is(transfer);
            if is_its {
                let (end, text) = outcome(transfer);
                errand.line.end(end, text);
            }
            !is_its
        });
    }

    /// The user stops all of them.
    fn cancel(&self, state: &State, engine: &Engine) {
        for transfer in &state.transfers {
            if self.all.iter().any(|errand| errand.goal.is(transfer)) {
                engine.cancel(transfer.id);
            }
        }
    }

    /// Whether another program can go on with all of them from the disk. What
    /// travels now would be cut, and its user asked again.
    fn can_move(&self, state: &State) -> bool {
        // There, the place is taken as long as a terminal is connected to it.
        let is_held = cfg!(windows) && self.all.len() > 1;
        !is_held
            && self.early.is_empty()
            && self.all.iter().all(|errand| {
                let mut transfers = state.transfers.iter();
                let transfer = transfers.find(|one| errand.goal.is(one));
                transfer.is_some_and(|one| one.wait().is_some() && one.unkept.is_none())
            })
    }

    /// The transfers that are known, by their numbers on the disk.
    fn parcels(&self) -> Vec<u64> {
        let parcels = self.all.iter().filter_map(|errand| match errand.goal {
            Goal::Transfer(id) => Some(id),
            Goal::Ticket(_) => None,
        });
        parcels.collect()
    }
}

impl Errand {
    /// Gives whether there is more to tell.
    fn follow(&mut self, transfer: &Transfer, engine: &Engine, has_window: bool) -> bool {
        self.goal = Goal::Transfer(transfer.id);
        self.was_heard |= transfer.was_heard;
        let name = [("name", transfer.peer.name.as_str())];
        let give_up = |end, text| {
            engine.cancel(transfer.id);
            self.line.end(end, text);
            false
        };
        // The answer is an option of the command: nobody may be at the window.
        if transfer.wait() == Some(Wait::Secrets) {
            let names = transfer.secrets.names.iter().map(|name| shown(name));
            let mut lines: Vec<String> = names.take(MOST_FAILURES).collect();
            let others = transfer.secrets.count.saturating_sub(lines.len() as u64);
            if others > 0 {
                lines.push(format!("  {}", wording::others(others)));
            }
            let text = t_with("terminal_secrets", &[("files", &lines.join("\n"))]);
            return give_up(End::Failed, text);
        }
        if self.later {
            if let Some(why) = &transfer.unkept {
                let vars = [name[0], ("why", &wording::explain(why))];
                return give_up(End::Failed, t_with("terminal_not_kept", &vars));
            }
            // Once it is listed, what changes until it leaves can be named.
            if transfer.files.total == 0 && self.begun.elapsed() < LOOKS_FOR {
                return true;
            }
            self.line.end(End::Done, t_with("terminal_later", &name));
            return false;
        }
        // It ended before anybody followed it.
        if transfer.is_over() {
            let (end, text) = outcome(transfer);
            self.line.end(end, text);
            return false;
        }
        // Ctrl+C.
        if self.line.is_gone() {
            engine.cancel(transfer.id);
            return false;
        }
        match transfer.phase {
            // It lists the files, or another transfer goes first.
            Phase::Preparing | Phase::Waiting(Wait::Turn) => self.begun = Instant::now(),
            Phase::Asking | Phase::Waiting(Wait::Away)
                if !self.was_heard && self.begun.elapsed() > LOOKS_FOR =>
            {
                return give_up(End::NotFound, t_with("terminal_away", &name));
            }
            Phase::Pin { .. } if !has_window => {
                return give_up(End::Failed, t_with("terminal_pin", &name));
            }
            _ => {}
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

/// A line of a list. A name of a file can hold what a terminal obeys.
fn shown(line: &str) -> String {
    let line: String = line.chars().filter(|c| !is_deceptive(*c)).collect();
    format!("  {line}")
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
        // The window quit. What is on the disk leaves the next time: sent again, it
        // would arrive twice.
        Phase::Stopped(Failure::Closed) if transfer.unkept.is_none() => {
            vec![t("terminal_closed").to_string()]
        }
        Phase::Stopped(why) => vec![t_with("not_sent", &vars), wording::explain(why)],
        _ if !has_part => vec![
            t_with("result_nothing", &vars),
            t("result_nothing_desc").to_string(),
        ],
        _ => vec![t_with("sent", &vars)],
    };
    let failures = transfer.failures.iter().take(MOST_FAILURES);
    lines.extend(failures.map(|file| {
        let text = wording::explain(&file.why);
        shown(&wording::about(&file.name, &text))
    }));
    let others = transfer.failures.len().saturating_sub(MOST_FAILURES) as u64;
    if others > 0 {
        lines.push(format!("  {}", wording::others(others)));
    }
    (end, lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::{self, LAPTOP, PHONE, TABLET, with_globals};
    use crate::engine::state::{Count, FailedFile};
    use crate::engine::{Accept, Command};
    use crate::instance::Reply;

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
            // The window quit in the middle of it.
            let mut closed = finished(Phase::Stopped(Failure::Closed), 5);
            let kept = t("terminal_closed").to_string();
            assert_eq!(outcome(&closed), (End::Partly, kept.clone()));
            closed.unkept = Some(Failure::Unreadable);
            assert_ne!(outcome(&closed).1, kept);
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
                    with_secrets: false,
                };
                errands.take(Asked { order, line }, &demo::calm(), &engine);
                let post = Post {
                    paths: vec!["/a".into()],
                    ticket: Some(errands.last),
                    later,
                    ..Post::default()
                };
                let posted = Command::Post(demo::fingerprint(LAPTOP), post);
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

    /// The first errand, for transfer 1.
    fn errand(later: bool) -> (Errands, tokio::sync::mpsc::UnboundedReceiver<Reply>) {
        let (line, replies) = Line::open();
        let errands = Errands {
            last: 1,
            all: vec![Errand {
                goal: Goal::Ticket(1),
                later,
                begun: Instant::now(),
                was_heard: false,
                told: String::new(),
                line,
            }],
            early: Vec::new(),
        };
        (errands, replies)
    }

    /// The code of the end, if it was told.
    fn end(replies: &mut tokio::sync::mpsc::UnboundedReceiver<Reply>) -> Option<u8> {
        let mut replies = std::iter::from_fn(|| replies.try_recv().ok());
        replies.find_map(|reply| match reply {
            Reply::End { code, .. } => Some(code),
            Reply::News(_) => None,
        })
    }

    #[test]
    fn a_device_that_never_answers_is_not_found() {
        with_globals(|| {
            let (engine, _commands) = Engine::recorded();
            let away = during(Phase::Waiting(Wait::Away));
            // One that is still drawn as here is tried first.
            for before in [away.clone(), during(Phase::Asking)] {
                let (mut errands, mut replies) = errand(false);
                errands.follow(&before, &engine, true);
                assert!(!errands.is_empty(), "it may answer");
                errands.all[0].begun -= LOOKS_FOR + PULSE;
                errands.follow(&away, &engine, true);
                assert_eq!(end(&mut replies), Some(3));
                assert!(errands.is_empty());
            }

            // It answered, then it left: it is waited for.
            let (mut errands, mut replies) = errand(false);
            let mut heard = during(Phase::Asking);
            heard.transfers[0].was_heard = true;
            errands.follow(&heard, &engine, true);
            errands.all[0].begun -= LOOKS_FOR + PULSE;
            errands.follow(&away, &engine, true);
            assert_eq!(end(&mut replies), None);

            // The time to read many files does not count.
            let (mut errands, mut replies) = errand(false);
            errands.all[0].begun -= LOOKS_FOR + PULSE;
            errands.follow(&during(Phase::Preparing), &engine, true);
            errands.follow(&during(Phase::Asking), &engine, true);
            assert_eq!(end(&mut replies), None);
        });
    }

    #[test]
    fn later_fails_when_nothing_was_kept() {
        with_globals(|| {
            let (engine, mut commands) = Engine::recorded();
            let (mut errands, mut replies) = errand(true);
            let mut state = during(Phase::Waiting(Wait::Away));
            state.transfers[0].unkept = Some(Failure::Storage {
                path: "/home/ada/outbox".into(),
                detail: "disk full".to_string(),
            });
            errands.follow(&state, &engine, true);
            let Ok(Reply::End { code: 1, text }) = replies.try_recv() else {
                panic!("it says that all is well");
            };
            assert!(text.contains("disk full"), "{text}");
            // What it called lost must not leave after all.
            let id = state.transfers[0].id;
            assert_eq!(commands.try_recv(), Ok(Command::Cancel(id)));
        });
    }

    #[test]
    fn keys_stop_a_command_that_does_not_name_them() {
        with_globals(|| {
            let (engine, mut commands) = Engine::recorded();
            for later in [false, true] {
                let (mut errands, mut replies) = errand(later);
                let mut state = during(Phase::Waiting(Wait::Secrets));
                state.transfers[0].secrets.add("site/.env");
                errands.follow(&state, &engine, true);
                let Ok(Reply::End { code: 1, text }) = replies.try_recv() else {
                    panic!("it goes on");
                };
                assert!(text.contains("\n  site/.env\n") && text.contains("--yes-secrets"));
                let id = state.transfers[0].id;
                assert_eq!(commands.try_recv(), Ok(Command::Cancel(id)));
            }
        });
    }

    #[test]
    fn what_is_asked_before_the_engine_is_there_waits_for_it() {
        with_globals(|| {
            let (engine, mut commands) = Engine::recorded();
            let mut errands = Errands::default();
            let (line, _replies) = Line::open();
            let order = Order::Send {
                to: "Téléphone".to_string(),
                files: vec!["/a".into()],
                later: false,
                with_secrets: false,
            };
            let starting = State::default();
            errands.take(Asked { order, line }, &starting, &engine);
            errands.follow(&starting, &engine, true);
            assert!(!errands.is_empty() && commands.try_recv().is_err());
            errands.follow(&demo::calm(), &engine, true);
            assert!(matches!(commands.try_recv(), Ok(Command::Post { .. })));
        });
    }

    #[test]
    fn a_window_goes_on_with_what_a_terminal_began() {
        with_globals(|| {
            let (engine, _commands) = Engine::recorded();
            let (mut errands, _replies) = errand(false);
            let moving = during(Phase::Moving);
            errands.follow(&moving, &engine, false);
            assert!(!errands.can_move(&moving), "it would be cut");
            let mut cut = during(Phase::Waiting(Wait::Cut));
            assert!(errands.can_move(&cut));
            assert_eq!(errands.parcels(), [demo::sending().id]);
            cut.transfers[0].unkept = Some(Failure::Unreadable);
            assert!(!errands.can_move(&cut), "it is nowhere else");

            // On the other side.
            let follow = |errands: &mut Errands, parcel| {
                let (line, replies) = Line::open();
                let was_heard = true;
                let order = Order::Follow { parcel, was_heard };
                errands.take(Asked { order, line }, &demo::calm(), &engine);
                replies
            };
            let mut window = Errands::default();
            let mut replies = follow(&mut window, demo::sending().id);
            let mut lost = follow(&mut window, 99);
            let away = during(Phase::Waiting(Wait::Away));
            window.all[0].begun -= LOOKS_FOR + PULSE;
            window.follow(&away, &engine, true);
            assert_eq!(end(&mut lost), Some(1), "nothing has this number");
            assert_eq!(end(&mut replies), None);
            window.follow(&during(Phase::Stopped(Failure::Refused)), &engine, true);
            assert_eq!(end(&mut replies), Some(2));
            assert!(window.is_empty());
        });
    }
}
