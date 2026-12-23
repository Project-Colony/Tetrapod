//! The devices the user has exchanged with. Each is its certificate; its name
//! and addresses are only what it said last.

use super::failure::Failure;
use super::files;
use super::fingerprint::Fingerprint;
use super::link::{self, Link};
use super::state::{Kind, Standing};
use localsend::util::filename;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use unicode_security::confusable_detection::skeleton;

/// How old the date of the last meeting may be before it is written again. A
/// device that is around is seen all the time.
const FRESH: Duration = Duration::from_secs(60);

const HOUR: Duration = Duration::from_secs(3_600);
const DAY: Duration = Duration::from_secs(24 * 3_600);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownDevice {
    pub fingerprint: Fingerprint,
    /// Never the name of another known device, unless the user said that both
    /// are his.
    pub name: String,
    pub kind: Kind,
    pub since: SystemTime,
    pub last_seen: SystemTime,
    /// The most recent one that worked first.
    #[serde(rename = "addresses")]
    pub links: Vec<Link>,
    pub accept: Accept,
    /// The user typed its address, and nothing was exchanged yet: it stays on
    /// the radar, and it is not trusted.
    #[serde(default)]
    pub typed: bool,
    /// Its place on the radar, so that the hand finds it again.
    #[serde(default)]
    pub seat: Option<u8>,
    /// Where its files go. `None`: the usual folder.
    #[serde(default)]
    pub folder: Option<PathBuf>,
    /// The user wants a folder that it sends again in the one that is here.
    #[serde(default)]
    pub completes: bool,
    /// What it has sent without a question in the last 24 hours.
    #[serde(default)]
    pub taken: Vec<Taken>,
}

/// What came without a question in about one hour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Taken {
    since: SystemTime,
    bytes: u64,
}

/// What happens when a known device sends files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accept {
    /// The user is asked each time.
    #[default]
    Ask,
    /// Received at once until then, up to the limits of the settings.
    Until(SystemTime),
    /// The same for good.
    Always,
}

impl Accept {
    /// What it means `now`: a trust that has ended is a question again.
    pub fn at(self, now: SystemTime) -> Self {
        match self {
            Self::Until(end) if end <= now => Self::Ask,
            accept => accept,
        }
    }
}

/// The list, and the file that holds it.
pub struct Known {
    path: PathBuf,
    devices: Vec<KnownDevice>,
}

impl Known {
    /// Reads the list. One that cannot be read is set aside: starting over
    /// without a word would make every device a stranger, and so would writing
    /// over it.
    pub fn open(path: PathBuf) -> (Self, Option<Failure>) {
        let (mut devices, failure) = match files::load::<Vec<KnownDevice>>(&path) {
            Ok(devices) => (devices.unwrap_or_default(), None),
            Err(error) => {
                let failure = match files::set_aside(&path, "damaged") {
                    Ok(aside) => Failure::KnownDamaged { path: aside },
                    Err(_) => Failure::storage(&path, &error),
                };
                (Vec::new(), Some(failure))
            }
        };
        // Version 0.1.0 kept no date for an address: the first one is where the
        // device was last seen.
        for device in &mut devices {
            if device.links.iter().all(|link| link.answered.is_none())
                && let Some(first) = device.links.first_mut()
                && first.called.is_none()
            {
                first.answered = Some(device.last_seen);
            }
        }
        (Self { path, devices }, failure)
    }

    /// The list as it is now, for somebody who changes nothing.
    pub fn look(path: PathBuf) -> Self {
        let devices = files::load(&path).ok().flatten().unwrap_or_default();
        Self { path, devices }
    }

    pub fn all(&self) -> &[KnownDevice] {
        &self.devices
    }

    pub fn get(&self, fingerprint: &Fingerprint) -> Option<&KnownDevice> {
        self.devices
            .iter()
            .find(|device| device.fingerprint == *fingerprint)
    }

    /// A device the user has exchanged with, not only typed the address of.
    pub fn trusted(&self, fingerprint: &Fingerprint) -> Option<&KnownDevice> {
        self.get(fingerprint).filter(|device| !device.typed)
    }

    /// What the user decided about a device that calls itself `name`.
    pub fn standing(&self, fingerprint: &Fingerprint, name: &str) -> Standing {
        let known = self.trusted(fingerprint);
        if self.is_imitation(fingerprint, name) {
            return Standing::Impostor {
                known_as: known.map(|device| device.name.clone()),
            };
        }
        known.map_or(Standing::Unknown, |device| {
            Standing::Known(device.accept.at(SystemTime::now()))
        })
    }

    /// Whether `name` belongs to a known device and this is another one: a
    /// stranger, or a known device that had another name until now.
    pub fn is_imitation(&self, fingerprint: &Fingerprint, name: &str) -> bool {
        let is_its_own = self
            .trusted(fingerprint)
            .is_some_and(|device| look_alike(&device.name, name));
        !is_its_own
            && self
                .devices
                .iter()
                .any(|device| device.fingerprint != *fingerprint && look_alike(&device.name, name))
    }

    /// Adds a device, or changes how a known one is accepted. The user has read
    /// its name.
    pub fn remember(&mut self, device: KnownDevice) -> Result<(), Failure> {
        match self.position(&device.fingerprint) {
            Some(at) => {
                self.devices[at].accept = device.accept;
                self.devices[at].name = device.name;
                self.devices[at].typed = device.typed;
            }
            None => self.devices.push(device),
        }
        self.save()
    }

    /// Notes the place of a device on the radar.
    pub fn sit(&mut self, fingerprint: &Fingerprint, seat: u8) -> Result<(), Failure> {
        match self.position(fingerprint) {
            Some(at) if self.devices[at].seat != Some(seat) => {
                self.devices[at].seat = Some(seat);
                self.save()
            }
            _ => Ok(()),
        }
    }

    /// Changes where the files of a device go.
    pub fn put_in(
        &mut self,
        fingerprint: &Fingerprint,
        folder: Option<PathBuf>,
    ) -> Result<(), Failure> {
        match self.position(fingerprint) {
            Some(at) if self.devices[at].folder != folder => {
                self.devices[at].folder = folder;
                self.save()
            }
            _ => Ok(()),
        }
    }

    /// Changes whether a device completes the folders that it sends again.
    pub fn complete(&mut self, fingerprint: &Fingerprint, completes: bool) -> Result<(), Failure> {
        match self.position(fingerprint) {
            Some(at) if self.devices[at].completes != completes => {
                self.devices[at].completes = completes;
                self.save()
            }
            _ => Ok(()),
        }
    }

    /// What a device has sent without a question in the 24 hours before `now`.
    pub fn taken(&self, fingerprint: &Fingerprint, now: SystemTime) -> u64 {
        let taken = self.get(fingerprint).map(|device| &device.taken);
        let recent = taken
            .into_iter()
            .flatten()
            .filter(|one| is_recent(one, now));
        recent.fold(0, |sum, one| sum.saturating_add(one.bytes))
    }

    /// Adds to it.
    pub fn take(
        &mut self,
        fingerprint: &Fingerprint,
        bytes: u64,
        now: SystemTime,
    ) -> Result<(), Failure> {
        let Some(at) = self.position(fingerprint) else {
            return Ok(());
        };
        let taken = &mut self.devices[at].taken;
        taken.retain(|one| is_recent(one, now));
        // A phone that sends its photos one by one is one line for each hour.
        let last = taken.last_mut().filter(|last| {
            let age = now.duration_since(last.since);
            age.is_ok_and(|age| age < HOUR)
        });
        match last {
            Some(last) => last.bytes = last.bytes.saturating_add(bytes),
            None => taken.push(Taken { since: now, bytes }),
        }
        self.save()
    }

    pub fn forget(&mut self, fingerprint: &Fingerprint) -> Result<(), Failure> {
        self.devices
            .retain(|device| device.fingerprint != *fingerprint);
        self.save()
    }

    /// Notes what a known device now says about itself, and what was learnt of
    /// the ways to it. Nothing for a stranger.
    pub fn seen(
        &mut self,
        fingerprint: &Fingerprint,
        name: &str,
        kind: Kind,
        links: &[Link],
        now: SystemTime,
    ) -> Result<(), Failure> {
        let Some(at) = self.position(fingerprint) else {
            return Ok(());
        };
        // The old name is what gives such a device away.
        let keeps_name = name.is_empty() || self.is_imitation(fingerprint, name);
        let device = &mut self.devices[at];
        let before = device.clone();
        if !keeps_name {
            device.name = name.to_string();
        }
        device.kind = kind;
        for link in links {
            // One that never worked is not a way to it.
            if link.answered.is_some() || link.called.is_some() {
                link::learn(&mut device.links, link.clone());
            }
        }
        device.last_seen = device.last_seen.max(now);
        if is_news(&before, device) {
            self.save()?;
        }
        Ok(())
    }

    fn position(&self, fingerprint: &Fingerprint) -> Option<usize> {
        self.devices
            .iter()
            .position(|device| device.fingerprint == *fingerprint)
    }

    fn save(&self) -> Result<(), Failure> {
        files::save(&self.path, &self.devices).map_err(|error| Failure::storage(&self.path, &error))
    }
}

/// A date after `now` counts too: setting the clock back frees nothing.
fn is_recent(taken: &Taken, now: SystemTime) -> bool {
    let age = now.duration_since(taken.since).unwrap_or_default();
    age < DAY
}

/// Whether the change is worth a write. The dates of a device that is around
/// move all the time.
fn is_news(before: &KnownDevice, now: &KnownDevice) -> bool {
    let is_old = |before: Option<SystemTime>, now: Option<SystemTime>| match (before, now) {
        (Some(before), Some(now)) => now.duration_since(before).is_ok_and(|age| age > FRESH),
        (before, now) => before != now,
    };
    let same_ways = before.links.len() == now.links.len()
        && before.links.iter().zip(&now.links).all(|(before, now)| {
            (&before.address, before.called_port) == (&now.address, now.called_port)
                && !is_old(before.answered, now.answered)
                && !is_old(before.called, now.called)
        });
    (&before.name, before.kind) != (&now.name, now.kind)
        || is_old(Some(before.last_seen), Some(now.last_seen))
        || !same_ways
}

/// Whether two names look the same to someone in a hurry: without their case,
/// their spaces and their signs, or with letters of another alphabet.
fn look_alike(one: &str, other: &str) -> bool {
    let letters = |name: &str| -> String {
        let name = filename::normalize(name);
        name.chars().filter(|c| c.is_alphanumeric()).collect()
    };
    let (a, b) = (letters(one), letters(other));
    // A name made of emoji.
    if a.is_empty() || b.is_empty() {
        return one == other;
    }
    let drawn = |name: &str| skeleton(name).collect::<String>().to_lowercase();
    a.to_lowercase() == b.to_lowercase() || drawn(&a) == drawn(&b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::address::Address;

    fn fingerprint(digit: char) -> Fingerprint {
        Fingerprint::parse(&digit.to_string().repeat(64)).unwrap()
    }

    fn address(end: u8) -> Address {
        Address {
            host: format!("192.168.1.{end}"),
            port: 53317,
        }
    }

    fn device(digit: char, name: &str) -> KnownDevice {
        KnownDevice {
            fingerprint: fingerprint(digit),
            name: name.to_string(),
            kind: Kind::Phone,
            since: SystemTime::UNIX_EPOCH,
            last_seen: SystemTime::UNIX_EPOCH,
            links: Vec::new(),
            accept: Accept::Always,
            typed: false,
            seat: None,
            folder: None,
            completes: false,
            taken: Vec::new(),
        }
    }

    #[test]
    fn a_trust_ends_and_goes_back_to_asking() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("known.json");
        let (mut known, _) = Known::open(path.clone());
        let now = SystemTime::now();
        for (digit, end) in [('A', now + DAY), ('B', now - HOUR)] {
            let device = KnownDevice {
                accept: Accept::Until(end),
                ..device(digit, &digit.to_string())
            };
            known.remember(device).unwrap();
        }
        let (known, failure) = Known::open(path);
        assert_eq!(failure, None);
        let standing = |digit: char| known.standing(&fingerprint(digit), &digit.to_string());
        let trusted = Standing::Known(Accept::Until(now + DAY));
        assert_eq!(standing('A'), trusted);
        assert_eq!(standing('B'), Standing::Known(Accept::Ask));
        // The name of the other one takes the trust away.
        let known_as = Some("A".to_string());
        let impostor = Standing::Impostor { known_as };
        assert_eq!(known.standing(&fingerprint('A'), "B"), impostor);
    }

    #[test]
    fn what_comes_without_a_question_is_counted_over_a_day() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("known.json");
        let (mut known, _) = Known::open(path.clone());
        known.remember(device('A', "Phone")).unwrap();
        let start = SystemTime::now();
        let phone = fingerprint('A');
        for (hours, bytes) in [(0, 5), (0, 6), (2, 7), (20, 8)] {
            known.take(&phone, bytes, start + HOUR * hours).unwrap();
        }
        let (mut known, _) = Known::open(path);
        assert_eq!(known.get(&phone).unwrap().taken.len(), 3);
        let taken = |known: &Known, hours| known.taken(&phone, start + HOUR * hours);
        assert_eq!(taken(&known, 20), 26);
        assert_eq!(taken(&known, 24), 15);
        assert_eq!(taken(&known, 26), 8);
        assert_eq!(known.taken(&phone, start - HOUR), 26, "the clock went back");
        known.take(&phone, 1, start + HOUR * 45).unwrap();
        assert_eq!(known.get(&phone).unwrap().taken.len(), 1);
        assert_eq!(known.taken(&fingerprint('B'), start), 0);
    }

    #[test]
    fn a_name_is_not_a_device() {
        let folder = tempfile::tempdir().unwrap();
        let (mut known, _) = Known::open(folder.path().join("known.json"));
        known.remember(device('A', "Ada's phone")).unwrap();

        // The last one has a Cyrillic letter.
        for name in [
            "Ada's phone",
            "ada’s  PHONE",
            "Adas phone",
            "Ada's ph\u{43e}ne",
        ] {
            assert!(known.is_imitation(&fingerprint('B'), name), "{name}");
        }
        assert!(!known.is_imitation(&fingerprint('B'), "Bob's phone"));
        assert!(!known.is_imitation(&fingerprint('A'), "Ada's phone"));
        assert!(known.get(&fingerprint('B')).is_none());
    }

    #[test]
    fn a_known_device_does_not_take_the_name_of_another() {
        let folder = tempfile::tempdir().unwrap();
        let (mut known, _) = Known::open(folder.path().join("known.json"));
        known.remember(device('A', "My phone")).unwrap();
        known.remember(device('B', "Tom")).unwrap();
        let now = SystemTime::now();
        let says = |known: &mut Known, digit, name| {
            known
                .seen(&fingerprint(digit), name, Kind::Phone, &[], now)
                .unwrap();
            known.is_imitation(&fingerprint(digit), name)
        };

        assert!(says(&mut known, 'B', "MY PHONE"));
        assert!(says(&mut known, 'B', "My phone"), "still the next time");
        assert_eq!(known.get(&fingerprint('B')).unwrap().name, "Tom");
        assert!(
            !says(&mut known, 'A', "My phone"),
            "the older one is itself"
        );
        assert!(!says(&mut known, 'B', "Tom's tablet"));

        // The user said that both are his.
        known.remember(device('B', "My phone")).unwrap();
        assert!(!says(&mut known, 'B', "My phone"));
        assert!(!says(&mut known, 'A', "My phone"));
    }

    #[test]
    fn the_list_survives_a_restart_and_follows_the_device() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("known.json");
        let (mut known, failure) = Known::open(path.clone());
        assert_eq!(failure, None);
        known.remember(device('A', "Phone")).unwrap();

        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        for end in 1..=6 {
            let link = Link {
                answered: Some(now),
                ..Link::to(address(end))
            };
            known
                .seen(&fingerprint('A'), "New name", Kind::Tablet, &[link], now)
                .unwrap();
        }
        known
            .seen(&fingerprint('B'), "Stranger", Kind::Phone, &[], now)
            .unwrap();

        let (known, _) = Known::open(path);
        let [device] = known.all() else {
            panic!("a stranger was added")
        };
        assert_eq!(
            (device.name.as_str(), device.kind),
            ("New name", Kind::Tablet)
        );
        assert_eq!(device.last_seen, now);
        assert_eq!(device.accept, Accept::Always);
        assert_eq!(device.links.len(), link::MOST);
        assert_eq!(device.links[0].address, address(6));
    }

    #[test]
    fn a_device_whose_address_was_typed_stays_and_is_not_trusted() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("known.json");
        let (mut known, _) = Known::open(path.clone());
        let typed = KnownDevice {
            typed: true,
            ..device('A', "Phone")
        };
        known.remember(typed).unwrap();
        known.sit(&fingerprint('A'), 3).unwrap();
        assert!(known.trusted(&fingerprint('A')).is_none());
        assert!(!known.is_imitation(&fingerprint('A'), "Phone"));
        // Someone else at the same address, under the same name.
        assert!(known.is_imitation(&fingerprint('B'), "Phone"));
        // Another device already has the name it was found under.
        known.remember(device('C', "phone")).unwrap();
        assert!(known.is_imitation(&fingerprint('A'), "Phone"));
        assert!(!known.is_imitation(&fingerprint('C'), "phone"));

        // An exchange makes it known, at the same place.
        known.remember(device('A', "Phone")).unwrap();
        let (known, _) = Known::open(path);
        let device = known.trusted(&fingerprint('A')).unwrap();
        assert_eq!(device.seat, Some(3));
    }

    #[test]
    fn the_list_of_the_first_version_keeps_everything() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("known.json");
        let old = r#"[{
            "fingerprint": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "name": "Phone",
            "kind": "phone",
            "since": {"secs_since_epoch": 1000, "nanos_since_epoch": 0},
            "last_seen": {"secs_since_epoch": 2000, "nanos_since_epoch": 0},
            "addresses": [{"host": "192.168.1.1", "port": 53317}, {"host": "10.0.0.2", "port": 4000}],
            "accept": "always"
        }]"#;
        std::fs::write(&path, old).unwrap();

        let (known, failure) = Known::open(path);
        assert_eq!(failure, None);
        let device = known.trusted(&fingerprint('A')).unwrap();
        assert_eq!((&*device.name, device.accept), ("Phone", Accept::Always));
        assert_eq!((device.seat, device.completes), (None, false));
        assert_eq!(device.links[0].address, address(1));
        assert_eq!(device.links[0].answered, Some(device.last_seen));
        assert_eq!(
            device.links[1],
            Link::to(Address {
                host: "10.0.0.2".into(),
                port: 4000
            })
        );
    }

    #[test]
    fn a_device_that_is_around_is_not_written_all_the_time() {
        let at = |seconds| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        let link = |answered, called| Link {
            answered: Some(at(answered)),
            called,
            ..Link::to(address(1))
        };
        let seen = |links: Vec<Link>, last| KnownDevice {
            links,
            last_seen: at(last),
            ..device('A', "Phone")
        };
        let before = seen(vec![link(100, None)], 100);
        assert!(!is_news(&before, &seen(vec![link(150, None)], 150)));
        assert!(is_news(&before, &seen(vec![link(161, None)], 161)));
        assert!(is_news(&before, &seen(vec![link(150, Some(at(150)))], 150)));
        assert!(is_news(&before, &seen(Vec::new(), 150)));
    }

    #[test]
    fn a_damaged_list_is_kept_beside_the_new_one() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("known.json");
        std::fs::write(&path, "[{").unwrap();

        let (mut known, failure) = Known::open(path.clone());
        let aside = folder.path().join("known.damaged");
        assert_eq!(
            failure,
            Some(Failure::KnownDamaged {
                path: aside.clone()
            })
        );
        known.remember(device('A', "Phone")).unwrap();

        assert_eq!(std::fs::read_to_string(aside).unwrap(), "[{");
        assert_eq!(Known::open(path).0.all().len(), 1);
    }
}
