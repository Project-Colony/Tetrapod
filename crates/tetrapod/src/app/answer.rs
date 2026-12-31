//! What the user chooses on the card of a request, before the answer. And how a
//! device is trusted, which is chosen there and on its own card.

use crate::engine::state::{Here, Offer, OfferedFile, OldFolder, Request, Standing};
use crate::engine::{Accept, Yes};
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
    /// The details are those of the folder and of the device, not the files.
    pub options: bool,
    /// The files that are not as they were at first: a new one that is left, one
    /// that is here already and is taken again.
    changed: HashSet<usize>,
    /// Whether a folder goes into the one that is here, this time and the next
    /// ones.
    pub completes: Option<bool>,
    pub habit: Option<bool>,
    pub trust: Option<Trust>,
    /// A guest stays among the known devices.
    pub keeps_device: bool,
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

    /// Whether a folder goes into the one that is here.
    pub fn completes(&self, request: &Request) -> bool {
        let old = old(request);
        let is_usual = old.iter().all(|old| old.is_usual);
        let chosen = self.completes.or(self.habit);
        !old.is_empty() && chosen.unwrap_or(is_usual || self.begins_trust(request))
    }

    /// The same for the next times, with what is true of the device now. One
    /// that is no longer asked about completes its folders unless the user says
    /// otherwise: each photo would have a folder of its own.
    pub fn habit(&self, request: &Request, now: bool) -> bool {
        let habit = self.habit;
        habit.unwrap_or(now || self.begins_trust(request))
    }

    /// The device was asked about until now.
    fn begins_trust(&self, request: &Request) -> bool {
        let is_trusted =
            matches!(request.standing, Standing::Known(accept) if accept != Accept::Ask);
        !is_trusted && self.trust.is_some_and(|trust| trust != Trust::Ask)
    }

    /// Whether the device is a known one once its request is accepted.
    pub fn keeps(&self, request: &Request) -> bool {
        match request.standing {
            Standing::Known(_) => true,
            Standing::Unknown => !request.is_guest || self.keeps_device,
            Standing::Impostor { .. } => false,
        }
    }

    /// `habit` is what is true of the device now.
    pub(super) fn yes(&self, request: &Request, habit: bool, now: SystemTime) -> Yes {
        let ticked = || {
            let files = files(request).iter().enumerate();
            let ticked = files.filter(|(at, file)| self.is_ticked(*at, file));
            ticked.map(|(at, _)| at).collect()
        };
        let completes = self.completes(request);
        let is_usual = old(request).iter().all(|old| old.is_usual);
        let has_old = !old(request).is_empty();
        let is_kept = request.is_guest && self.keeps_device;
        let trust = self.trust.or(is_kept.then_some(Trust::Ask));
        let wanted = self.habit(request, habit);
        Yes {
            files: (!self.changed.is_empty()).then(ticked),
            completes: (has_old && completes != is_usual).then_some(completes),
            trust: trust
                .filter(|_| self.keeps(request))
                .map(|trust| trust.accept(now)),
            habit: (self.keeps(request) && wanted != habit).then_some(wanted),
        }
    }
}

/// The files of a request.
pub fn files(request: &Request) -> &[OfferedFile] {
    match &request.offer {
        Offer::Files { files, .. } => files,
        Offer::Text(_) => &[],
    }
}

fn old(request: &Request) -> &[OldFolder] {
    match &request.offer {
        Offer::Files { old, .. } => old,
        Offer::Text(_) => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(old: &[bool]) -> Request {
        let all = [Here::New, Here::New, Here::Already, Here::Refused];
        let files = all.into_iter().enumerate().map(|(at, here)| OfferedFile {
            name: format!("{at}.jpg"),
            bytes: 1 << at,
            here,
            odd: None,
            elsewhere: None,
        });
        let old = old.iter().map(|is_usual| OldFolder {
            sent: "Camera".to_string(),
            name: "Camera".to_string(),
            new: "Camera (1)".to_string(),
            is_usual: *is_usual,
        });
        Request {
            offer: Offer::Files {
                files: files.collect(),
                folder: "/received".into(),
                free: None,
                old: old.collect(),
            },
            ..crate::engine::invented::request()
        }
    }

    #[test]
    fn only_what_is_ticked_is_taken() {
        let request = request(&[]);
        let files = files(&request);
        let taken = |answer: &Answer| answer.yes(&request, false, SystemTime::now()).files;
        let mut answer = Answer::default();
        assert_eq!(answer.taken(files).bytes, 3, "the new ones");
        assert_eq!(taken(&answer), None);

        answer.tick(0);
        answer.tick(2);
        // Never, whatever is asked.
        answer.tick(3);
        assert_eq!(answer.taken(files).bytes, 6);
        assert_eq!(taken(&answer), Some(vec![1, 2]));

        answer.tick_all(files, 0);
        assert!(answer.are_ticked(files, 0));
        assert_eq!(answer.taken(files).bytes, 7);
        answer.tick_all(files, 2);
        assert_eq!(answer.taken(files).bytes, 3);
        answer.tick_all(files, 0);
        answer.tick_all(files, 0);
        assert_eq!(taken(&answer), Some(vec![]));
    }

    #[test]
    fn a_folder_is_completed_when_it_was_chosen_or_when_nobody_will_be_asked() {
        let said = |answer: &Answer, request: &Request, habit| {
            let yes = answer.yes(request, habit, SystemTime::now());
            (yes.completes, yes.habit)
        };
        let answer = Answer::default();
        for (request, habit) in [(request(&[]), false), (request(&[true]), true)] {
            assert_eq!(said(&answer, &request, habit), (None, None));
        }
        let trusting = |completes, habit| Answer {
            trust: Some(Trust::Always),
            completes,
            habit,
            ..Answer::default()
        };
        // The first time there is nothing to complete yet.
        let first = said(&trusting(None, None), &request(&[]), false);
        assert_eq!(first, (None, Some(true)));
        let again = request(&[false]);
        let both = said(&trusting(None, None), &again, false);
        assert_eq!(both, (Some(true), Some(true)));
        let never = said(&trusting(None, Some(false)), &again, false);
        assert_eq!(never, (None, None));
        let next_time = said(&trusting(Some(false), None), &again, false);
        assert_eq!(next_time, (None, Some(true)));

        // One that is trusted already keeps what was chosen for it.
        let mut trusted = again;
        trusted.standing = Standing::Known(Accept::Always);
        assert_eq!(said(&trusting(None, None), &trusted, false), (None, None));
    }

    #[test]
    fn a_guest_stays_one_unless_it_is_kept() {
        let mut guest = request(&[]);
        guest.standing = Standing::Unknown;
        guest.is_guest = true;
        let trust = |answer: &Answer| answer.yes(&guest, false, SystemTime::now()).trust;
        let mut answer = Answer::default();
        assert_eq!(trust(&answer), None);
        answer.keeps_device = true;
        assert_eq!(trust(&answer), Some(Accept::Ask));
        answer.trust = Some(Trust::Always);
        assert_eq!(trust(&answer), Some(Accept::Always));
        // The box was cleared after the choice.
        answer.keeps_device = false;
        assert_eq!(answer.yes(&guest, false, SystemTime::now()), Yes::default());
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
