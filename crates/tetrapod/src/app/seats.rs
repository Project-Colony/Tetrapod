//! Who sits where on the radar. A device keeps its seat as long as it is
//! there, so that the hand finds it again.

use crate::engine::Fingerprint;
use crate::engine::state::State;

/// Something with a place on the radar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spot {
    Device(Fingerprint),
    /// By its address: who it is cannot be known.
    Unencrypted(String),
    /// Those that have no seat of their own, and how many.
    Others(usize),
}

#[derive(Debug, Default)]
pub struct Seats(Vec<Option<Spot>>);

impl Seats {
    /// Takes in who came and who left.
    pub fn follow(&mut self, state: &State) {
        let devices = state.devices.iter();
        let devices = devices.map(|device| Spot::Device(device.fingerprint.clone()));
        let plain = state.unencrypted.iter();
        let plain = plain.map(|device| Spot::Unencrypted(device.address.clone()));
        let present: Vec<Spot> = devices.chain(plain).collect();

        for seat in &mut self.0 {
            seat.take_if(|spot| !present.contains(spot));
        }
        for spot in present {
            if self.0.contains(&Some(spot.clone())) {
                continue;
            }
            match self.0.iter_mut().find(|seat| seat.is_none()) {
                Some(seat) => *seat = Some(spot),
                None => self.0.push(Some(spot)),
            }
        }
    }

    /// Who is on each of the `room` seats that the window has.
    pub fn seated(&self, room: usize) -> Vec<(usize, Spot)> {
        let taken = |seats: &[Option<Spot>], from: usize| -> Vec<(usize, Spot)> {
            let seats = seats.iter().enumerate().skip(from);
            seats
                .filter_map(|(index, spot)| Some((index, spot.clone()?)))
                .collect()
        };
        let all = taken(&self.0, 0);
        if all.iter().all(|(index, _)| *index < room) {
            return all;
        }
        let Some(last) = room.checked_sub(1) else {
            return Vec::new();
        };
        let without = taken(&self.0, last).len();
        let mut seated = taken(&self.0[..last], 0);
        seated.push((last, Spot::Others(without)));
        seated
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::{device, fingerprint};

    fn state(numbers: &[u8]) -> State {
        State {
            devices: numbers.iter().map(|number| device(*number)).collect(),
            ..State::default()
        }
    }

    fn spot(number: u8) -> Spot {
        Spot::Device(fingerprint(number))
    }

    #[test]
    fn a_device_keeps_its_seat_when_others_come_and_go() {
        let mut seats = Seats::default();
        seats.follow(&state(&[1, 2, 3]));
        seats.follow(&state(&[3, 1]));
        assert_eq!(seats.seated(8), [(0, spot(1)), (2, spot(3))]);
        seats.follow(&state(&[4, 3, 1]));
        assert_eq!(seats.seated(8), [(0, spot(1)), (1, spot(4)), (2, spot(3))]);
    }

    #[test]
    fn those_without_a_seat_are_counted_on_the_last_one() {
        let mut seats = Seats::default();
        seats.follow(&state(&[1, 2, 3, 4, 5]));
        assert_eq!(seats.seated(5).len(), 5);
        assert_eq!(
            seats.seated(3),
            [(0, spot(1)), (1, spot(2)), (2, Spot::Others(3))]
        );
        assert_eq!(seats.seated(1), [(0, Spot::Others(5))]);
        assert_eq!(seats.seated(0), []);
    }
}
