//! The engine without a window, for a terminal, until what it asked is done and
//! so is what other terminals asked meanwhile. Nobody is there to answer, so
//! nothing can be received.
//!
//! A parcel can wait for days. When somebody opens the window meanwhile, that
//! one takes the parcels over, since they are on the disk, and this one goes on
//! telling the terminals what becomes of them.

use super::{End, Errands, Goal, PULSE, status};
use crate::computer::ThisComputer;
use crate::engine::state::Reception;
use crate::engine::{Door, Engine, Event, Failure, Setup, State, TakeUp, Update, at_rest};
use crate::i18n::t;
use crate::instance::{self, Asked, Claim, Line, Order, Orders, Reply};
use crate::preferences::{self, Prefs};
use crate::{NAME, places, wording};
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::{JoinSet, spawn_blocking};
use tokio_util::sync::CancellationToken;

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
        eprintln!("{NAME}: {error}");
        ExitCode::from(End::Failed as u8)
    })
}

async fn work(prefs: Prefs, order: Order, mut orders: Orders) -> io::Result<ExitCode> {
    let (line, replies) = Line::open();
    let mut host = Host {
        prefs,
        folder: places::runtime_folder()?,
        errands: Errands::default(),
        replies,
        printer: Printer::default(),
        code: None,
        stop: CancellationToken::new(),
    };
    let stop = host.stop.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            stop.cancel();
        }
    });
    let mut own = Some(Asked { order, line });
    while host.serve(own.take(), &mut orders).await? == After::Window {
        // The place is free from here on.
        drop(orders);
        match host.follow_window().await {
            Some(again) => orders = again,
            None => break,
        }
    }
    host.print_rest();
    Ok(ExitCode::from(host.code.unwrap_or(End::Failed as u8)))
}

struct Host {
    prefs: Prefs,
    /// Where the running program is reached.
    folder: PathBuf,
    errands: Errands,
    replies: UnboundedReceiver<Reply>,
    printer: Printer,
    /// How the command of this terminal ended.
    code: Option<u8>,
    /// Ctrl+C.
    stop: CancellationToken,
}

#[derive(Debug, PartialEq, Eq)]
enum After {
    Done,
    /// Somebody wants the window, and everything here only waits.
    Window,
}

impl Host {
    /// Runs the engine for the terminals.
    async fn serve(&mut self, own: Option<Asked>, orders: &mut Orders) -> io::Result<After> {
        let places = places::engine()?;
        let mut settings = self.prefs.transfers.clone();
        settings.door = Door::Nobody;
        settings.open_until = None;
        let mut setup = Setup::new(places.clone(), settings, Arc::new(ThisComputer));
        // The others are for the window, which can tell what became of them.
        setup.takes_up = TakeUp::Only(self.errands.parcels());
        let (engine, mut updates) = Engine::start(setup)?;
        let mut state = State::default();
        let mut pulse = tokio::time::interval(PULSE);
        let mut is_wanted = false;
        let mut is_stopping = false;
        if let Some(own) = own {
            self.errands.take(own, &state, &engine);
        }
        let after = loop {
            let has_begun = state.reception != Reception::Starting;
            tokio::select! {
                update = updates.next() => match update {
                    Some(Update::State(new)) => state = *new,
                    Some(Update::Event(event)) => match *event {
                        Event::Finished(transfer) => self.errands.finished(&transfer),
                        // The end of the command says it too.
                        Event::Trouble(why) if !self.errands.is_later() => {
                            self.printer.clear();
                            eprintln!("{}", wording::explain(&why));
                        }
                        _ => {}
                    },
                    None => break After::Done,
                },
                Some(asked) = orders.next() => match asked.order {
                    Order::Run | Order::Show | Order::Add(_) => is_wanted = true,
                    Order::Status { json } => {
                        // With what waits for the window.
                        let mut all = state.clone();
                        let kept = at_rest(&places).transfers.into_iter();
                        let is_other = |id| state.transfers.iter().all(|one| one.id != id);
                        all.transfers.extend(kept.filter(|one| is_other(one.id)));
                        asked.line.end(End::Done, status::write(&all, true, json));
                    }
                    Order::Send { .. } | Order::Follow { .. } => {
                        self.errands.take(asked, &state, &engine);
                    }
                },
                Some(reply) = self.replies.recv() => self.print(reply),
                _ = pulse.tick() => {}
                () = self.stop.cancelled(), if has_begun && !is_stopping => {
                    is_stopping = true;
                    self.errands.cancel(&state, &engine);
                }
            }
            self.errands.follow(&state, &engine, false);
            if self.errands.is_empty() {
                break After::Done;
            }
            if is_wanted && !is_stopping && self.errands.can_move(&state) {
                break After::Window;
            }
        };
        // The other device is told, which can take some seconds.
        spawn_blocking(move || drop(engine)).await?;
        Ok(after)
    }

    /// Hears from the window what becomes of the parcels. Gives the place of
    /// the running program back when no window opened.
    async fn follow_window(&mut self) -> Option<Orders> {
        loop {
            let mut calls = JoinSet::new();
            for errand in self.errands.all.drain(..) {
                // Those that move are known by it.
                let Goal::Transfer(parcel) = errand.goal else {
                    continue;
                };
                let was_heard = errand.was_heard;
                let order = Order::Follow { parcel, was_heard };
                let (folder, stop) = (self.folder.clone(), self.stop.clone());
                calls.spawn(async move {
                    let is_told = instance::follow(&folder, &order, &errand.line, &stop).await;
                    (errand, is_told)
                });
            }
            loop {
                tokio::select! {
                    over = calls.join_next() => match over {
                        Some(Ok((errand, false))) => self.errands.all.push(errand),
                        Some(_) => {}
                        None => break,
                    },
                    Some(reply) = self.replies.recv() => self.print(reply),
                }
            }
            if self.errands.is_empty() {
                return None;
            }
            let folder = self.folder.clone();
            let claimed = spawn_blocking(move || {
                match instance::claim(&folder, &Order::Status { json: false }) {
                    Ok(Claim::First(orders)) => Some(orders),
                    _ => None,
                }
            });
            if let Ok(Some(orders)) = claimed.await {
                return Some(orders);
            }
            // Another terminal has it, and Ctrl+C cannot reach the parcel.
            if self.stop.is_cancelled() {
                self.printer.clear();
                eprintln!("{}", t("terminal_closed"));
                self.code = Some(End::Failed as u8);
                return None;
            }
        }
    }

    fn print(&mut self, reply: Reply) {
        self.code = self.printer.print(reply).or(self.code);
    }

    /// What ended in the last round is still to be printed.
    fn print_rest(&mut self) {
        while let Ok(reply) = self.replies.try_recv() {
            self.print(reply);
        }
        // The window was told to cancel, and nobody waits for its answer.
        if self.code.is_none() && self.stop.is_cancelled() {
            self.printer.clear();
            eprintln!("{}", wording::explain(&Failure::Cancelled));
        }
    }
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
