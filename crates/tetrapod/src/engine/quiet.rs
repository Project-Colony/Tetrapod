//! Devices that were refused twice, and are not heard for a while: the card of a
//! request takes the place of all others, so nobody may bring it back again and
//! again.
//!
//! A stranger is told by its certificate and by its address, since it can make
//! another certificate each time. A known device only by its certificate: its
//! address can have been that of a stranger.

use super::fingerprint::Fingerprint;
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// How long a device is not heard, and how close two refusals must be.
pub const PAUSE: Duration = Duration::from_secs(600);

/// The devices that are remembered.
const MOST: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    Device(Fingerprint),
    Address(IpAddr),
}

#[derive(Default)]
pub struct Quiet(Vec<(Who, Refusals)>);

struct Refusals {
    last: Instant,
    twice: bool,
}

impl Quiet {
    /// Notes a refusal. Says whether that begins a silence.
    pub fn refused(&mut self, who: &[Who], now: Instant) -> bool {
        self.0.retain(|(_, refusals)| now - refusals.last < PAUSE);
        let mut begins = false;
        for one in who {
            let found = self.0.iter_mut().find(|(other, _)| other == one);
            if let Some((_, refusals)) = found {
                begins |= !refusals.twice;
                *refusals = Refusals {
                    last: now,
                    twice: true,
                };
            } else {
                if self.0.len() == MOST {
                    self.0.remove(0);
                }
                let first = Refusals {
                    last: now,
                    twice: false,
                };
                self.0.push((one.clone(), first));
            }
        }
        begins
    }

    /// How long one of them is still not heard.
    pub fn silence(&self, who: &[Who], now: Instant) -> Option<Duration> {
        let silent = self
            .0
            .iter()
            .filter(|(one, refusals)| refusals.twice && who.contains(one));
        let left = silent.filter_map(|(_, refusals)| {
            PAUSE.checked_sub(now.saturating_duration_since(refusals.last))
        });
        left.filter(|left| !left.is_zero()).max()
    }

    /// The user wants to hear them again.
    pub fn listen(&mut self, who: &[Who]) {
        self.0.retain(|(one, _)| !who.contains(one));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(digit: char) -> Who {
        Who::Device(Fingerprint::parse(&digit.to_string().repeat(64)).unwrap())
    }

    fn address(end: u8) -> Who {
        Who::Address([192, 168, 1, end].into())
    }

    #[test]
    fn two_refusals_bring_ten_minutes_of_silence() {
        let mut quiet = Quiet::default();
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let phone = [device('A')];
        assert!(!quiet.refused(&phone, start));
        assert_eq!(quiet.silence(&phone, start), None);
        assert!(quiet.refused(&phone, at(60)));
        assert_eq!(quiet.silence(&phone, at(60)), Some(PAUSE));
        assert_eq!(quiet.silence(&phone, at(659)), Some(Duration::from_secs(1)));
        assert_eq!(quiet.silence(&phone, at(660)), None);
        assert_eq!(quiet.silence(&[device('B')], at(61)), None);

        // Two that are far apart are not someone who insists.
        assert!(!quiet.refused(&phone, at(700)));
        assert!(!quiet.refused(&phone, at(1_300)));
        assert_eq!(quiet.silence(&phone, at(1_300)), None);

        assert!(quiet.refused(&phone, at(1_301)));
        quiet.listen(&phone);
        assert_eq!(quiet.silence(&phone, at(1_302)), None);
    }

    #[test]
    fn another_certificate_at_the_same_address_is_the_same_stranger() {
        let mut quiet = Quiet::default();
        let now = Instant::now();
        assert!(!quiet.refused(&[device('A'), address(9)], now));
        assert!(quiet.refused(&[device('B'), address(9)], now));
        assert!(quiet.silence(&[device('C'), address(9)], now).is_some());
        assert_eq!(quiet.silence(&[device('C'), address(8)], now), None);
    }

    #[test]
    fn the_list_has_an_end() {
        let mut quiet = Quiet::default();
        let now = Instant::now();
        for end in 0..=255 {
            for third in 0..4 {
                quiet.refused(&[Who::Address([10, 0, third, end].into())], now);
            }
        }
        assert_eq!(quiet.0.len(), MOST);
    }
}
