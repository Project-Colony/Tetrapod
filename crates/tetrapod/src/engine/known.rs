//! The devices the user has exchanged with. Each is its certificate; its name
//! and addresses are only what it said last.

use super::address::Address;
use super::failure::Failure;
use super::files;
use super::fingerprint::Fingerprint;
use super::state::Kind;
use localsend::util::filename;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};
use unicode_security::confusable_detection::skeleton;

/// How many addresses are kept for a device: home, work, and its other card.
const MOST_ADDRESSES: usize = 4;

/// How old the date of the last meeting may be before it is written again. A
/// device that is around is seen all the time.
const FRESH: Duration = Duration::from_secs(60);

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
    pub addresses: Vec<Address>,
    pub accept: Accept,
}

/// What happens when a known device sends files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accept {
    /// The user is asked each time.
    #[default]
    Ask,
    /// Received at once, up to the size limit of the settings.
    Always,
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
        let (devices, failure) = match files::load(&path) {
            Ok(devices) => (devices.unwrap_or_default(), None),
            Err(error) => {
                let failure = match files::set_aside(&path, "damaged") {
                    Ok(aside) => Failure::KnownDamaged { path: aside },
                    Err(_) => Failure::storage(&path, &error),
                };
                (Vec::new(), Some(failure))
            }
        };
        (Self { path, devices }, failure)
    }

    pub fn all(&self) -> &[KnownDevice] {
        &self.devices
    }

    pub fn get(&self, fingerprint: &Fingerprint) -> Option<&KnownDevice> {
        self.devices
            .iter()
            .find(|device| device.fingerprint == *fingerprint)
    }

    /// Whether `name` belongs to a known device and this is another one: a
    /// stranger, or a known device that had another name until now.
    pub fn is_imitation(&self, fingerprint: &Fingerprint, name: &str) -> bool {
        let is_its_own = self
            .get(fingerprint)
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
            }
            None => self.devices.push(device),
        }
        self.save()
    }

    pub fn forget(&mut self, fingerprint: &Fingerprint) -> Result<(), Failure> {
        self.devices
            .retain(|device| device.fingerprint != *fingerprint);
        self.save()
    }

    /// Notes what a known device now says about itself, and an address where it
    /// has answered. Nothing for a stranger.
    pub fn seen(
        &mut self,
        fingerprint: &Fingerprint,
        name: &str,
        kind: Kind,
        address: Option<Address>,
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
        if let Some(address) = address {
            put_first(&mut device.addresses, address);
        }
        let stale = now
            .duration_since(device.last_seen)
            .is_ok_and(|age| age > FRESH);
        let changed = *device != before;
        if stale || changed {
            device.last_seen = now;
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

/// Notes the address that worked last, which may be on the list already.
pub fn put_first(addresses: &mut Vec<Address>, address: Address) {
    addresses.retain(|other| *other != address);
    addresses.insert(0, address);
    addresses.truncate(MOST_ADDRESSES);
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

    fn fingerprint(digit: char) -> Fingerprint {
        Fingerprint::parse(&digit.to_string().repeat(64)).unwrap()
    }

    fn device(digit: char, name: &str) -> KnownDevice {
        KnownDevice {
            fingerprint: fingerprint(digit),
            name: name.to_string(),
            kind: Kind::Phone,
            since: SystemTime::UNIX_EPOCH,
            last_seen: SystemTime::UNIX_EPOCH,
            addresses: Vec::new(),
            accept: Accept::Always,
        }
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
                .seen(&fingerprint(digit), name, Kind::Phone, None, now)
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
            let address = Address {
                host: format!("192.168.1.{end}"),
                port: 53317,
            };
            known
                .seen(
                    &fingerprint('A'),
                    "New name",
                    Kind::Tablet,
                    Some(address),
                    now,
                )
                .unwrap();
        }
        known
            .seen(&fingerprint('B'), "Stranger", Kind::Phone, None, now)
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
        assert_eq!(device.addresses.len(), MOST_ADDRESSES);
        assert_eq!(device.addresses[0].host, "192.168.1.6");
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
