//! What the user chooses on the card of a request, before the answer. And how a
//! device is trusted, which is chosen there and on its own card.

use crate::engine::state::{Here, OfferedFile, OldFolder};
use crate::engine::{Accept, Completes, Yes};
use std::collections::HashSet;
use std::time::{Duration, SystemTime};

/// How long a device comes in without a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    Ask,
    Day,
    Month,
    Always,
}

const DAY: Duration = Duration::from_secs(24 * 3_600);
const MONTH: Duration = Duration::from_secs(30 * 24 * 3_600);

impl Trust {
    pub const ALL: [Self; 4] = [Self::Ask, Self::Day, Self::Month, Self::Always];

    /// From `now` on.
    pub fn accept(self, now: SystemTime) -> Accept {
        match self {
            Self::Ask => Accept::Ask,
            Self::Day => Accept::Until(now + DAY),
            Self::Month => Accept::Until(now + MONTH),
            Self::Always => Accept::Always,
        }
    }

    /// The one that says best what is left of a trust.
    pub fn of(accept: Accept, now: SystemTime) -> Self {
        match accept.at(now) {
            Accept::Ask => Self::Ask,
            Accept::Until(end) if end.duration_since(now).is_ok_and(|left| left <= DAY) => {
                Self::Day
            }
            Accept::Until(_) => Self::Month,
            Accept::Always => Self::Always,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Answer {
    /// The request that can be answered now.
    pub(super) ready: Option<u64>,
    pub details: bool,
    /// The files that are not as they were at first: a new one that is left, one
    /// that is here already and is taken again.
    changed: HashSet<usize>,
    pub completes: Option<Completes>,
    pub trust: Option<Trust>,
    /// The user has picked another folder.
    pub has_moved: bool,
    /// The device keeps it.
    pub keeps_folder: bool,
}

/// The files that would be taken.
pub struct Taken<'a> {
    pub files: Vec<&'a OfferedFile>,
    pub bytes: u64,
}

impl Answer {
    pub fn is_ticked(&self, at: usize, file: &OfferedFile) -> bool {
        match file.here {
            Here::New => !self.changed.contains(&at),
            Here::Already => self.changed.contains(&at),
            Here::Refused => false,
        }
    }

    /// Ticks the files from `from` on, or takes the ticks away when all of them
    /// have one.
    pub fn tick_all(&mut self, files: &[OfferedFile], from: usize) {
        let ticked = !self.are_ticked(files, from);
        for (at, file) in files.iter().enumerate().skip(from) {
            if file.here != Here::Refused && self.is_ticked(at, file) != ticked {
                self.tick(at);
            }
        }
    }

    /// Whether every file from `from` on is taken, except for those that never
    /// are.
    pub fn are_ticked(&self, files: &[OfferedFile], from: usize) -> bool {
        let mut files = files.iter().enumerate().skip(from);
        files.all(|(at, file)| file.here == Here::Refused || self.is_ticked(at, file))
    }

    pub fn tick(&mut self, at: usize) {
        if !self.changed.remove(&at) {
            self.changed.insert(at);
        }
    }

    pub fn taken<'a>(&self, files: &'a [OfferedFile]) -> Taken<'a> {
        let taken = files.iter().enumerate();
        let taken = taken.filter(|(at, file)| self.is_ticked(*at, file));
        let files: Vec<_> = taken.map(|(_, file)| file).collect();
        Taken {
            bytes: files.iter().map(|file| file.bytes).sum(),
            files,
        }
    }

    /// Whether the files of a folder go into the one that is there.
    pub fn completes(&self, old: &[OldFolder]) -> Completes {
        self.completes.unwrap_or_else(|| {
            if old.is_empty() || !old.iter().all(|old| old.is_usual) {
                Completes::No
            } else if old.iter().all(|old| old.always) {
                Completes::Always
            } else {
                Completes::Once
            }
        })
    }

    pub(super) fn yes(&self, files: &[OfferedFile], now: SystemTime) -> Yes {
        let ticked = || {
            let files = files.iter().enumerate();
            let ticked = files.filter(|(at, file)| self.is_ticked(*at, file));
            ticked.map(|(at, _)| at).collect()
        };
        Yes {
            files: (!self.changed.is_empty()).then(ticked),
            completes: self.completes,
            trust: self.trust.map(|trust| trust.accept(now)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Vec<OfferedFile> {
        let all = [Here::New, Here::New, Here::Already, Here::Refused];
        let files = all.into_iter().enumerate().map(|(at, here)| OfferedFile {
            name: format!("{at}.jpg"),
            bytes: 1 << at,
            here,
            odd: None,
            elsewhere: None,
        });
        files.collect()
    }

    #[test]
    fn only_what_is_ticked_is_taken() {
        let files = files();
        let now = SystemTime::now();
        let mut answer = Answer::default();
        assert_eq!(answer.taken(&files).bytes, 3, "the new ones");
        assert_eq!(answer.yes(&files, now).files, None);

        answer.tick(0);
        answer.tick(2);
        // Never, whatever is asked.
        answer.tick(3);
        assert_eq!(answer.taken(&files).bytes, 6);
        assert_eq!(answer.yes(&files, now).files, Some(vec![1, 2]));

        answer.tick_all(&files, 0);
        assert!(answer.are_ticked(&files, 0));
        assert_eq!(answer.taken(&files).bytes, 7);
        answer.tick_all(&files, 2);
        assert_eq!(answer.taken(&files).bytes, 3);
        answer.tick_all(&files, 0);
        answer.tick_all(&files, 0);
        assert_eq!(answer.yes(&files, now).files, Some(vec![]));
    }

    #[test]
    fn a_trust_is_told_by_what_is_left_of_it() {
        let now = SystemTime::now();
        for trust in Trust::ALL {
            assert_eq!(Trust::of(trust.accept(now), now), trust);
        }
        let month = Trust::Month.accept(now);
        assert_eq!(Trust::of(month, now + MONTH - DAY), Trust::Day);
        assert_eq!(Trust::of(month, now + MONTH), Trust::Ask);
    }
}
