//! When each parcel leaves. A parcel whose device is away, busy or cut in the
//! middle waits here, and the hub asks [`Outbox::steps`] what to do now. No
//! network, no disk and no clock of its own: the time is given.

use super::failure::Failure;
use super::fingerprint::Fingerprint;
use super::state::Wait;
use std::collections::HashMap;
use std::time::{Duration, SystemTime};

/// How many parcels travel at once, each to its own device.
const AT_ONCE: usize = 2;

/// How long to wait between two tries. Shorter in the tests.
#[derive(Debug, Clone, Copy)]
pub struct Rhythm {
    /// Between two questions to a device that is away. They go out, so they
    /// work where a firewall keeps its calls from coming in.
    pub ask: Duration,
    /// After a try that brought nothing over, then after the second one, and so
    /// on. The last one is for all the others.
    pub pauses: [Duration; 3],
    /// After a try that brought a part over.
    pub resume: Duration,
    /// Between two tries at a device that receives something else.
    pub busy: Duration,
    /// Between two tries at a device that no longer listens, after wrong PINs.
    pub blocked: Duration,
    /// After so long, one that is still busy or blocked is given up.
    pub patience: Duration,
    /// How long a parcel waits before the user is asked about it.
    pub kept: Duration,
}

impl Default for Rhythm {
    fn default() -> Self {
        let minutes = |count: u64| Duration::from_secs(60 * count);
        Self {
            ask: Duration::from_secs(30),
            pauses: [Duration::from_secs(30), minutes(2), minutes(10)],
            resume: Duration::from_secs(5),
            busy: Duration::from_secs(15),
            blocked: minutes(1),
            patience: minutes(10),
            kept: minutes(7 * 24 * 60),
        }
    }
}

/// What the hub has to do now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// This parcel leaves.
    Leave(u64),
    /// Is this device there?
    Ask(Fingerprint),
    /// The user has to say whether this parcel still has to go.
    Outdated(u64),
    GiveUp(u64, Failure),
}

/// How a try ended.
#[derive(Debug, Clone)]
pub struct End<'a> {
    pub result: &'a Result<(), Failure>,
    /// The device is a known one, so that Tetrapod may try again by itself.
    pub is_known: bool,
    /// A part of the parcel has left, in this try or before.
    pub has_begun: bool,
    /// This try brought a whole file over.
    pub has_moved: bool,
    /// The device may still wait for the rest of a try that was cut.
    pub is_open_there: bool,
}

struct Stay {
    id: u64,
    to: Fingerprint,
    /// When the user sent it, or last said to keep it.
    since: SystemTime,
    stage: Stage,
    /// Why it waited last, and since when. Kept while it tries again, so that a
    /// device is not busy for ever.
    reason: (Wait, SystemTime),
    /// The end of the last try, or when it began to wait.
    tried: SystemTime,
    /// How many tries in a row brought nothing over.
    fruitless: usize,
    /// The time to let go by after `tried`.
    pause: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Waiting,
    /// `asks_pin` while the user looks for a PIN, which can take a while: the
    /// others do not wait for that.
    Travelling {
        asks_pin: bool,
    },
}

pub struct Outbox {
    rhythm: Rhythm,
    stays: Vec<Stay>,
    /// When each device was last asked whether it is there.
    asked: HashMap<Fingerprint, SystemTime>,
}

impl Outbox {
    pub fn new(rhythm: Rhythm) -> Self {
        Self {
            rhythm,
            stays: Vec::new(),
            asked: HashMap::new(),
        }
    }

    /// Takes a parcel in. It leaves at the next step when it only waits for its
    /// turn.
    pub fn add(
        &mut self,
        id: u64,
        to: Fingerprint,
        wait: Wait,
        since: SystemTime,
        now: SystemTime,
    ) {
        self.stays.push(Stay {
            id,
            to,
            since,
            stage: Stage::Waiting,
            reason: (wait, now),
            tried: now,
            fruitless: 0,
            pause: Duration::ZERO,
        });
    }

    pub fn remove(&mut self, id: u64) {
        self.stays.retain(|stay| stay.id != id);
        let stays = &self.stays;
        self.asked
            .retain(|device, _| stays.iter().any(|stay| stay.to == *device));
    }

    /// Whether a parcel travels or waits.
    pub fn has(&self, id: u64) -> bool {
        self.stays.iter().any(|stay| stay.id == id)
    }

    /// Why a parcel waits, `None` when it travels or is not here.
    pub fn wait(&self, id: u64) -> Option<Wait> {
        let stay = self.stays.iter().find(|stay| stay.id == id)?;
        (stay.stage == Stage::Waiting).then_some(stay.reason.0)
    }

    /// When the user is asked about it.
    pub fn kept_until(&self, id: u64) -> Option<SystemTime> {
        let stay = self.stays.iter().find(|stay| stay.id == id)?;
        Some(stay.since + self.rhythm.kept)
    }

    /// Whether time alone can change something.
    pub fn is_waiting(&self) -> bool {
        let mut stays = self.stays.iter();
        stays.any(|stay| stay.stage == Stage::Waiting && !stay.reason.0.is_question())
    }

    /// The user looks for the PIN of the other device, or has typed it.
    pub fn asks_pin(&mut self, id: u64, asks_pin: bool) {
        if let Some(stay) = self.stay(id)
            && stay.stage != Stage::Waiting
        {
            stay.stage = Stage::Travelling { asks_pin };
        }
    }

    /// The user wants it to go now.
    pub fn hurry(&mut self, id: u64, now: SystemTime) {
        if let Some(stay) = self.stay(id)
            && stay.stage == Stage::Waiting
        {
            stay.renew(Wait::Turn, now);
        }
    }

    /// There are keys or passwords in it: it stays until the user has said what to
    /// do.
    pub fn hold(&mut self, id: u64, now: SystemTime) {
        if let Some(stay) = self.stay(id)
            && stay.stage == Stage::Waiting
        {
            stay.reason = (Wait::Secrets, now);
        }
    }

    /// The user still wants it to go, some day.
    pub fn keep(&mut self, id: u64, now: SystemTime) {
        if let Some(stay) = self.stay(id)
            && stay.stage == Stage::Waiting
        {
            stay.renew(Wait::Away, now);
        }
    }

    /// A try is over. Gives why the parcel waits now, or `None` when nothing
    /// more is tried: it is then no longer here.
    pub fn ended(&mut self, id: u64, end: &End, now: SystemTime) -> Option<Wait> {
        let rhythm = self.rhythm;
        let stay = self.stay(id)?;
        let wait = stay.after(end, &rhythm);
        match wait {
            None => self.remove(id),
            Some(wait) => {
                stay.stage = Stage::Waiting;
                stay.tried = now;
                stay.fruitless = if end.has_moved { 0 } else { stay.fruitless + 1 };
                stay.pause = match stay.fruitless {
                    0 => rhythm.resume,
                    count => rhythm.pauses[(count - 1).min(rhythm.pauses.len() - 1)],
                };
                let is_same = wait.is_refusal() && stay.reason.0.is_refusal() && !end.has_moved;
                let begun = if is_same { stay.reason.1 } else { now };
                stay.reason = (wait, begun);
            }
        }
        wait
    }

    /// What to do now. `answered` is when a device last answered this computer.
    pub fn steps(
        &mut self,
        now: SystemTime,
        answered: impl Fn(&Fingerprint) -> Option<SystemTime>,
    ) -> Vec<Step> {
        self.set_clock(now);
        let rhythm = self.rhythm;
        let age = |date: SystemTime| now.duration_since(date).unwrap_or_default();
        let mut steps = Vec::new();
        for at in 0..self.stays.len() {
            let is_free = self.has_room_for(&self.stays[at].to);
            let stay = &mut self.stays[at];
            if stay.stage != Stage::Waiting {
                continue;
            }
            let (wait, begun) = stay.reason;
            let is_ready = match wait {
                Wait::Outdated | Wait::Secrets => continue,
                Wait::Turn => true,
                Wait::Busy | Wait::Stuck | Wait::Blocked if age(begun) >= rhythm.patience => {
                    let why = match wait {
                        Wait::Blocked => Failure::Blocked,
                        Wait::Stuck => Failure::Unclosed,
                        _ => Failure::Busy,
                    };
                    steps.push(Step::GiveUp(stay.id, why));
                    continue;
                }
                Wait::Busy | Wait::Stuck => age(stay.tried) >= rhythm.busy,
                Wait::Blocked => age(stay.tried) >= rhythm.blocked,
                Wait::Away | Wait::Cut if age(stay.since) >= rhythm.kept => {
                    stay.reason = (Wait::Outdated, now);
                    steps.push(Step::Outdated(stay.id));
                    continue;
                }
                Wait::Away | Wait::Cut => {
                    let last = answered(&stay.to);
                    let is_there =
                        last.is_some_and(|last| last > stay.tried && age(last) <= rhythm.ask);
                    let asked = self.asked.get(&stay.to).copied();
                    if !is_there && asked.is_none_or(|asked| age(asked) >= rhythm.ask) {
                        // Silent since the last question: it left, and there is
                        // no reason to make it wait once it is back.
                        if asked.is_some_and(|asked| asked > stay.tried && last < Some(asked)) {
                            stay.pause = Duration::ZERO;
                        }
                        self.asked.insert(stay.to.clone(), now);
                        steps.push(Step::Ask(stay.to.clone()));
                    }
                    is_there && age(stay.tried) >= stay.pause
                }
            };
            if !is_ready {
                continue;
            }
            if is_free {
                stay.stage = Stage::Travelling { asks_pin: false };
                steps.push(Step::Leave(stay.id));
            } else if wait == Wait::Away {
                stay.reason = (Wait::Turn, now);
            }
        }
        steps
    }

    /// Each device takes one parcel at a time.
    fn has_room_for(&self, device: &Fingerprint) -> bool {
        let travelling = self
            .stays
            .iter()
            .filter(|stay| stay.stage != Stage::Waiting);
        let mut count = 0;
        for stay in travelling {
            if stay.to == *device {
                return false;
            }
            count += usize::from(stay.stage == Stage::Travelling { asks_pin: false });
        }
        count < AT_ONCE
    }

    /// Dates of the future are from before the clock was set back. Left as they
    /// are, nothing would leave until they are past again.
    fn set_clock(&mut self, now: SystemTime) {
        for stay in &mut self.stays {
            stay.since = stay.since.min(now);
            stay.tried = stay.tried.min(now);
            stay.reason.1 = stay.reason.1.min(now);
        }
        for asked in self.asked.values_mut() {
            *asked = (*asked).min(now);
        }
    }

    fn stay(&mut self, id: u64) -> Option<&mut Stay> {
        self.stays.iter_mut().find(|stay| stay.id == id)
    }
}

impl Stay {
    /// Starts to wait again as if nothing had been tried.
    fn renew(&mut self, wait: Wait, now: SystemTime) {
        self.since = now;
        self.reason = (wait, now);
        self.tried = now;
        self.fruitless = 0;
        self.pause = Duration::ZERO;
    }

    fn after(&self, end: &End, rhythm: &Rhythm) -> Option<Wait> {
        let later = if end.has_begun { Wait::Cut } else { Wait::Away };
        match end.result {
            Err(Failure::Busy) if end.is_open_there => Some(Wait::Stuck),
            Err(Failure::Busy) => Some(Wait::Busy),
            Err(Failure::Blocked) => Some(Wait::Blocked),
            Err(Failure::HasSecrets) => Some(Wait::Secrets),
            // Its user has seen the question that many times.
            Err(Failure::NoAnswer) if self.fruitless >= rhythm.pauses.len() => None,
            Err(
                Failure::NoAnswer
                | Failure::Unreachable
                | Failure::SomeoneElse
                | Failure::Cut
                | Failure::Silent,
            ) if end.is_known => Some(later),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const MINUTE: u64 = 60;
    const DAY: u64 = 24 * 60 * MINUTE;

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + seconds)
    }

    fn device(digit: char) -> Fingerprint {
        Fingerprint::parse(&digit.to_string().repeat(64)).unwrap()
    }

    fn failed(why: Failure) -> Result<(), Failure> {
        Err(why)
    }

    fn end(result: &Result<(), Failure>) -> End<'_> {
        End {
            result,
            is_known: true,
            has_begun: false,
            has_moved: false,
            is_open_there: false,
        }
    }

    /// Devices of which A may be there, and the hub around the outbox.
    struct World {
        outbox: Outbox,
        /// When A last answered.
        heard: Cell<Option<SystemTime>>,
        is_there: bool,
        asked: usize,
    }

    impl World {
        fn new() -> Self {
            Self {
                outbox: Outbox::new(Rhythm::default()),
                heard: Cell::new(None),
                is_there: false,
                asked: 0,
            }
        }

        /// One look, with the answer to its question if there is one.
        fn look(&mut self, seconds: u64) -> Vec<Step> {
            let now = at(seconds);
            let mut all = Vec::new();
            loop {
                let heard = self.heard.get();
                let steps = self
                    .outbox
                    .steps(now, |to| heard.filter(|_| *to == device('A')));
                let is_asked = steps.contains(&Step::Ask(device('A')));
                self.asked += usize::from(is_asked);
                all.extend(
                    steps
                        .into_iter()
                        .filter(|step| !matches!(step, Step::Ask(_))),
                );
                if !is_asked || !self.is_there {
                    return all;
                }
                self.heard.set(Some(now + Duration::from_millis(5)));
            }
        }

        /// Looks every second, and gives the first moment something happens.
        fn until(&mut self, from: u64, to: u64) -> Option<(u64, Vec<Step>)> {
            (from..=to).find_map(|second| {
                let steps = self.look(second);
                (!steps.is_empty()).then_some((second, steps))
            })
        }
    }

    #[test]
    fn a_device_that_comes_back_after_an_hour_gets_its_parcel_at_once() {
        let mut world = World::new();
        world.outbox.add(1, device('A'), Wait::Away, at(0), at(0));
        assert_eq!(world.until(0, 3_600), None);
        assert_eq!(world.outbox.wait(1), Some(Wait::Away));
        assert_eq!(world.asked, 121, "every 30 seconds");

        world.is_there = true;
        let (when, steps) = world.until(3_601, 3_700).unwrap();
        assert_eq!((when, steps), (3_630, vec![Step::Leave(1)]));
        assert_eq!(world.outbox.wait(1), None, "it travels");
        assert_eq!(world.look(3_631), []);
    }

    #[test]
    fn a_device_that_calls_does_not_wait_for_the_next_question() {
        let mut world = World::new();
        world.outbox.add(1, device('A'), Wait::Away, at(0), at(0));
        assert_eq!(world.look(0), []);
        // It opened its application, and answered this computer.
        world.heard.set(Some(at(7)));
        assert_eq!(world.look(7), [Step::Leave(1)]);

        // An answer from before the parcel says nothing of now.
        let mut world = World::new();
        world.heard.set(Some(at(1)));
        world.outbox.add(1, device('A'), Wait::Away, at(2), at(2));
        assert_eq!(world.look(3), []);
        assert_eq!(world.asked, 1);
    }

    #[test]
    fn nothing_leaves_for_another_device() {
        let mut world = World::new();
        world.outbox.add(1, device('B'), Wait::Away, at(0), at(0));
        world.is_there = true;
        world.heard.set(Some(at(1)));
        assert_eq!(world.until(1, 300), None);
    }

    #[test]
    fn a_device_that_fails_each_time_is_left_alone_longer_and_longer() {
        let mut world = World::new();
        world.is_there = true;
        world.outbox.add(1, device('A'), Wait::Turn, at(0), at(0));
        assert_eq!(world.look(0), [Step::Leave(1)]);
        let cut = failed(Failure::Cut);
        let mut now = 0;
        for pause in [30, 120, 600, 600] {
            let begun = End {
                has_begun: true,
                ..end(&cut)
            };
            assert_eq!(world.outbox.ended(1, &begun, at(now)), Some(Wait::Cut));
            let (when, steps) = world.until(now, now + 1_000).unwrap();
            assert_eq!(steps, [Step::Leave(1)]);
            // The question before it leaves can be half a minute old.
            assert!(
                (pause..=pause + 30).contains(&(when - now)),
                "{when} after {now}"
            );
            now = when;
        }

        // A part got over: no reason to wait.
        let moved = End {
            has_begun: true,
            has_moved: true,
            ..end(&cut)
        };
        world.outbox.ended(1, &moved, at(now));
        let (when, _) = world.until(now, now + 1_000).unwrap();
        assert!((5..=30).contains(&(when - now)), "{when} after {now}");
    }

    #[test]
    fn a_device_that_left_and_is_back_does_not_wait_for_the_end_of_the_pause() {
        let mut world = World::new();
        world.is_there = true;
        world.outbox.add(1, device('A'), Wait::Turn, at(0), at(0));
        world.look(0);
        let cut = failed(Failure::Cut);
        for now in [10, 200, 500] {
            world.outbox.ended(1, &end(&cut), at(now));
            if now < 500 {
                world.until(now, now + 180).unwrap();
            }
        }
        // Ten minutes from now. But the phone goes away, then comes back.
        world.is_there = false;
        assert_eq!(world.until(500, 580), None);
        world.is_there = true;
        let (when, _) = world.until(581, 1_100).unwrap();
        assert!(when <= 611, "{when}");
    }

    #[test]
    fn a_busy_device_is_tried_every_15_seconds_for_10_minutes() {
        let mut world = World::new();
        world.outbox.add(1, device('A'), Wait::Turn, at(0), at(0));
        world.look(0);
        let busy = failed(Failure::Busy);
        let mut now = 0;
        let mut tries = 0;
        loop {
            assert_eq!(
                world.outbox.ended(1, &end(&busy), at(now)),
                Some(Wait::Busy)
            );
            let (when, steps) = world.until(now, now + 700).unwrap();
            if steps == [Step::GiveUp(1, Failure::Busy)] {
                assert_eq!(when, 600);
                break;
            }
            assert_eq!((when - now, steps), (15, vec![Step::Leave(1)]));
            (now, tries) = (when, tries + 1);
        }
        assert_eq!(tries, 39);
        assert_eq!(world.asked, 0, "it is there: no need to ask");

        // What it still waits for is a parcel of this computer.
        let mut world = World::new();
        world.outbox.add(1, device('A'), Wait::Turn, at(0), at(0));
        world.look(0);
        let own = End {
            is_open_there: true,
            ..end(&busy)
        };
        assert_eq!(world.outbox.ended(1, &own, at(1)), Some(Wait::Stuck));
    }

    #[test]
    fn what_the_other_user_decided_is_final() {
        for why in [
            Failure::Refused,
            Failure::CancelledByPeer,
            Failure::Cancelled,
            Failure::WrongPin,
            Failure::NothingToSend,
            Failure::Unexpected { status: 500 },
        ] {
            let mut world = World::new();
            world.is_there = true;
            world.outbox.add(1, device('A'), Wait::Turn, at(0), at(0));
            world.look(0);
            let result = failed(why);
            assert_eq!(world.outbox.ended(1, &end(&result), at(1)), None);
            assert_eq!(world.until(2, 2_000), None);
        }
    }

    #[test]
    fn a_question_nobody_answers_is_asked_four_times() {
        let mut world = World::new();
        world.is_there = true;
        world.outbox.add(1, device('A'), Wait::Turn, at(0), at(0));
        world.look(0);
        let nobody = failed(Failure::NoAnswer);
        let mut now = 0;
        let mut tries = 1;
        while world.outbox.ended(1, &end(&nobody), at(now)).is_some() {
            now = world.until(now, now + 1_000).unwrap().0 + 300;
            tries += 1;
        }
        assert_eq!(tries, 4);
    }

    #[test]
    fn nothing_is_tried_again_by_itself_at_a_stranger() {
        let mut outbox = Outbox::new(Rhythm::default());
        for (id, why, wait) in [
            (1, Failure::Unreachable, None),
            (2, Failure::Cut, None),
            (3, Failure::Busy, Some(Wait::Busy)),
        ] {
            outbox.add(id, device('A'), Wait::Turn, at(0), at(0));
            let result = failed(why);
            let stranger = End {
                is_known: false,
                ..end(&result)
            };
            assert_eq!(outbox.ended(id, &stranger, at(0)), wait);
        }
    }

    #[test]
    fn two_parcels_travel_at_once_and_one_for_each_device() {
        let mut outbox = Outbox::new(Rhythm::default());
        for (id, to) in [(1, 'A'), (2, 'A'), (3, 'B'), (4, 'C')] {
            outbox.add(id, device(to), Wait::Turn, at(0), at(0));
        }
        let steps = |outbox: &mut Outbox| outbox.steps(at(1), |_| None);
        assert_eq!(steps(&mut outbox), [Step::Leave(1), Step::Leave(3)]);
        assert_eq!(steps(&mut outbox), []);
        assert_eq!(outbox.wait(4), Some(Wait::Turn));
        // The one that waits for a PIN leaves its place, but not its device.
        outbox.asks_pin(1, true);
        assert_eq!(steps(&mut outbox), [Step::Leave(4)]);
        outbox.ended(3, &end(&Ok(())), at(1));
        assert_eq!(steps(&mut outbox), []);
        outbox.ended(1, &end(&Ok(())), at(1));
        assert_eq!(steps(&mut outbox), [Step::Leave(2)]);
    }

    #[test]
    fn after_a_week_the_user_is_asked_once() {
        let mut world = World::new();
        world.outbox.add(1, device('A'), Wait::Away, at(0), at(0));
        assert_eq!(world.outbox.kept_until(1), Some(at(7 * DAY)));
        assert_eq!(world.until(7 * DAY - 100, 7 * DAY - 1), None);
        assert_eq!(world.look(7 * DAY), [Step::Outdated(1)]);
        assert!(!world.outbox.is_waiting());
        // Even if the device comes back before the answer.
        world.is_there = true;
        world.heard.set(Some(at(7 * DAY + 50)));
        assert_eq!(world.until(7 * DAY + 1, 7 * DAY + 100), None);

        world.outbox.keep(1, at(8 * DAY));
        assert_eq!(world.look(8 * DAY + 1), [Step::Leave(1)]);
    }

    #[test]
    fn a_clock_that_is_set_back_keeps_nothing_waiting() {
        let mut world = World::new();
        world.is_there = true;
        world
            .outbox
            .add(1, device('A'), Wait::Turn, at(DAY), at(DAY));
        world.look(DAY);
        let busy = failed(Failure::Busy);
        world.outbox.ended(1, &end(&busy), at(DAY));
        assert_eq!(world.look(100), []);
        assert_eq!(world.look(100 + 15), [Step::Leave(1)]);
        let cut = failed(Failure::Cut);
        world.outbox.ended(1, &end(&cut), at(DAY));
        world.heard.set(Some(at(DAY)));
        assert!(world.until(200, 400).is_some());
    }

    #[test]
    fn the_user_can_make_it_leave_now() {
        let mut world = World::new();
        world.outbox.add(1, device('A'), Wait::Away, at(0), at(0));
        assert_eq!(world.look(1), []);
        world.outbox.hurry(1, at(2));
        assert_eq!(world.look(2), [Step::Leave(1)]);
        // Not a second time while it travels.
        world.outbox.hurry(1, at(3));
        assert_eq!(world.look(3), []);
    }
}
