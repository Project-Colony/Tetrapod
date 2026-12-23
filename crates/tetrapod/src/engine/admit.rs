//! What happens to a request before the user sees it: refused, accepted, or
//! asked about, and why.

use super::MOST_FILES;
use super::failure::Failure;
use super::known::Accept;
use super::settings::Door;
use super::state::{Because, Standing};

/// What a request asks for, before anything is looked at on the disk.
#[derive(Debug, Clone, Copy)]
pub enum Asked {
    Message,
    Files {
        count: usize,
        /// `None` when the sizes do not add up.
        bytes: Option<u64>,
    },
}

/// Whether a device may ask at all. The error has a reason when the user should
/// hear about it: someone who may not knock makes no noise.
pub fn knock(
    door: Door,
    standing: &Standing,
    is_silenced: bool,
    asked: Asked,
) -> Result<(), Option<Failure>> {
    let is_known = matches!(standing, Standing::Known(_));
    let may_ask = match door {
        Door::Everyone => true,
        Door::Known => is_known,
        Door::Nobody => false,
    };
    if !may_ask || is_silenced {
        return Err(None);
    }
    match asked {
        Asked::Files { count, .. } if count > MOST_FILES => Err(Some(Failure::TooManyFiles)),
        Asked::Files { bytes: None, .. } => Err(Some(Failure::ImpossibleSize)),
        _ => Ok(()),
    }
}

/// What was found on the disk about an offer of files.
#[derive(Debug, Clone, Copy)]
pub struct Found {
    pub new: usize,
    pub already: usize,
    /// Of the new ones.
    pub bytes: u64,
    /// Their folders are there, with enough room.
    pub fits: bool,
    /// It is the rest of what the user has accepted.
    pub goes_on: bool,
}

/// What a device can send without a question, in bytes.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub parcel: u64,
    pub day: u64,
    /// What it has sent in the last 24 hours without one.
    pub taken: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Admission {
    /// With the reason, for a device that is not asked about usually.
    Ask(Option<Because>),
    Accept,
    /// Everything is here already.
    NothingNew,
    Refuse(Failure),
}

/// Decides about files, for a device that may ask.
pub fn admit(standing: &Standing, limits: Limits, found: Found) -> Admission {
    if found.new == 0 && found.already == 0 {
        return Admission::Refuse(Failure::OnlyRepository);
    }
    // One with a warning is always asked about.
    let Standing::Known(accept) = standing else {
        return Admission::Ask(None);
    };
    if found.new == 0 {
        return Admission::NothingNew;
    }
    let is_trusted = *accept != Accept::Ask;
    if !found.fits || !(is_trusted || found.goes_on) {
        return Admission::Ask(None);
    }
    let because = if found.goes_on {
        return Admission::Accept;
    } else if found.bytes > limits.parcel {
        Because::Large
    } else if limits.taken.saturating_add(found.bytes) > limits.day {
        Because::Day
    } else {
        return Admission::Accept;
    };
    Admission::Ask(Some(because))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    const FILES: Asked = Asked::Files {
        count: 3,
        bytes: Some(10),
    };

    fn standings() -> [Standing; 4] {
        [
            Standing::Unknown,
            Standing::Impostor { known_as: None },
            Standing::Known(Accept::Ask),
            Standing::Known(Accept::Always),
        ]
    }

    #[test]
    fn only_those_who_may_knock_are_heard() {
        let heard = |door, is_silenced| {
            standings().map(|standing| knock(door, &standing, is_silenced, FILES).is_ok())
        };
        assert_eq!(heard(Door::Everyone, false), [true; 4]);
        assert_eq!(heard(Door::Known, false), [false, false, true, true]);
        assert_eq!(heard(Door::Nobody, false), [false; 4]);
        assert_eq!(heard(Door::Everyone, true), [false; 4]);

        let trusted = Standing::Known(Accept::Always);
        let absurd = |count, bytes| {
            knock(
                Door::Everyone,
                &trusted,
                false,
                Asked::Files { count, bytes },
            )
            .unwrap_err()
        };
        assert_eq!(absurd(MOST_FILES + 1, Some(1)), Some(Failure::TooManyFiles));
        assert_eq!(absurd(1, None), Some(Failure::ImpossibleSize));
    }

    #[test]
    fn only_a_trusted_device_enters_without_a_question() {
        let limits = Limits {
            parcel: 100,
            day: 1_000,
            taken: 0,
        };
        let found = Found {
            new: 3,
            already: 0,
            bytes: 10,
            fits: true,
            goes_on: false,
        };
        let ask = |because| Admission::Ask(because);
        let answers = |limits, found| standings().map(|one| admit(&one, limits, found));
        assert_eq!(
            answers(limits, found),
            [ask(None), ask(None), ask(None), Admission::Accept]
        );
        let until = Standing::Known(Accept::Until(SystemTime::now()));
        assert_eq!(admit(&until, limits, found), Admission::Accept);

        // The reason is only for those who usually come in.
        for (limits, found, because) in [
            (
                limits,
                Found {
                    bytes: 101,
                    ..found
                },
                Because::Large,
            ),
            (
                Limits {
                    taken: 991,
                    ..limits
                },
                found,
                Because::Day,
            ),
        ] {
            let trusted = Admission::Ask(Some(because));
            assert_eq!(
                answers(limits, found),
                [ask(None), ask(None), ask(None), trusted]
            );
        }
        let full = Found {
            fits: false,
            goes_on: true,
            ..found
        };
        assert_eq!(answers(limits, full), [(); 4].map(|()| ask(None)));

        // The rest of what was accepted. Not to one that is in doubt.
        let rest = Found {
            goes_on: true,
            bytes: 5_000,
            ..found
        };
        let enter = || Admission::Accept;
        assert_eq!(
            answers(limits, rest),
            [ask(None), ask(None), enter(), enter()]
        );

        let same = Found {
            new: 0,
            already: 3,
            ..found
        };
        let nothing = || Admission::NothingNew;
        assert_eq!(
            answers(limits, same),
            [ask(None), ask(None), nothing(), nothing()]
        );
        let repository = Found { already: 0, ..same };
        for answer in answers(limits, repository) {
            assert_eq!(answer, Admission::Refuse(Failure::OnlyRepository));
        }
    }
}
