//! What happened last, for the report of a user who asks for help. A step holds
//! numbers and the kind of a failure, never a name, an address, a path or a
//! fingerprint.

use super::failure::Failure;
use super::state::{Direction, Wait};
use std::collections::VecDeque;
use std::fmt;
use std::time::SystemTime;

/// How many steps are kept.
const MOST: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    PortOpen {
        usual: bool,
    },
    PortTaken,
    PortClosed,
    Searching {
        known: usize,
        by_hand: bool,
    },
    NoMulticast,
    SearchOver {
        here: usize,
        plain: usize,
    },
    Knocking {
        doors: usize,
    },
    KnockingOver {
        here: usize,
        plain: usize,
    },
    Typed(Result<(), Failure>),
    /// A device came to this computer.
    Reached,
    NetworkChanged {
        networks: usize,
    },
    Woke,
    MulticastBroke,
    Asked {
        files: usize,
    },
    TurnedAway(Failure),
    /// A transfer out did not go through, and is tried again later.
    Waits(Wait),
    TransferOver(Direction, Result<(), Failure>),
}

/// The name of a failure without what it holds, which can be a path.
fn label(failure: &Failure) -> String {
    let whole = format!("{failure:?}");
    whole.chars().take_while(|c| c.is_alphanumeric()).collect()
}

impl fmt::Display for Step {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let how = |result: &Result<(), Failure>| match result {
            Ok(()) => "well".to_string(),
            Err(why) => label(why),
        };
        match self {
            Self::PortOpen { usual: true } => write!(out, "the usual port is open"),
            Self::PortOpen { usual: false } => write!(out, "another port than usual is open"),
            Self::PortTaken => write!(out, "the port is taken"),
            Self::PortClosed => write!(out, "the port cannot be opened"),
            Self::Searching { known, by_hand } => {
                let who = if *by_hand { "by hand" } else { "by itself" };
                write!(out, "search started {who}, {known} known addresses")
            }
            Self::NoMulticast => write!(out, "no multicast"),
            Self::SearchOver { here, plain } => {
                write!(out, "search over: {here} here, {plain} without encryption")
            }
            Self::Knocking { doors } => write!(out, "trying {doors} addresses of the network"),
            Self::KnockingOver { here, plain } => {
                write!(out, "tried: {here} here, {plain} without encryption")
            }
            Self::Typed(result) => write!(out, "an address typed by hand: {}", how(result)),
            Self::Reached => write!(out, "a device reached this computer"),
            Self::NetworkChanged { networks } => {
                write!(out, "the network changed, {networks} now")
            }
            Self::Woke => write!(out, "the computer woke up"),
            Self::MulticastBroke => write!(out, "multicast broke"),
            Self::Asked { files } => write!(out, "a request for {files} files"),
            Self::TurnedAway(why) => write!(out, "a request turned away: {}", label(why)),
            Self::Waits(why) => write!(out, "a transfer out waits: {why:?}"),
            Self::TransferOver(Direction::Sending, result) => {
                write!(out, "a transfer out ended: {}", how(result))
            }
            Self::TransferOver(Direction::Receiving, result) => {
                write!(out, "a transfer in ended: {}", how(result))
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct Journal(VecDeque<(SystemTime, Step)>);

impl Journal {
    pub fn note(&mut self, step: Step) {
        if self.0.len() == MOST {
            self.0.pop_front();
        }
        self.0.push_back((SystemTime::now(), step));
    }

    pub fn steps(&self) -> impl Iterator<Item = &(SystemTime, Step)> {
        self.0.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_is_told_without_what_it_holds() {
        let missing = Failure::FolderMissing {
            path: "/home/ada/secret".into(),
        };
        let step = Step::TransferOver(Direction::Receiving, Err(missing));
        assert_eq!(step.to_string(), "a transfer in ended: FolderMissing");
        assert_eq!(label(&Failure::Cut), "Cut");
    }

    #[test]
    fn only_the_last_steps_are_kept() {
        let mut journal = Journal::default();
        journal.note(Step::Woke);
        for _ in 0..MOST {
            journal.note(Step::Reached);
        }
        assert_eq!(journal.steps().count(), MOST);
        assert!(journal.steps().all(|(_, step)| *step == Step::Reached));
    }
}
