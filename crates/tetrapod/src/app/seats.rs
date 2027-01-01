//! Who sits on which plate. A device keeps its seat for good, so that the hand
//! finds it again: the engine writes it down for those it keeps.

use crate::engine::Fingerprint;
use crate::engine::state::{Standing, State};

/// Something with a plate of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spot {
    Device(Fingerprint),
    /// By its address: who it is cannot be known.
    Unencrypted(String),
    /// Those that have no seat of their own, and how many.
    Others(usize),
}

/// Who gives its seat last when there are too many.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Known,
    /// It has a warning to show, or a transfer.
    Watched,
    Stranger,
}

#[derive(Debug, Clone, PartialEq)]
struct Guest {
    spot: Spot,
    rank: Rank,
    /// Where it wants to sit.
    seat: Option<usize>,
    kept: bool,
}

#[derive(Debug, Default)]
pub struct Seats(Vec<Option<Guest>>);

impl Seats {
    /// Takes in who came and who left. Gives the kept devices that have a new
    /// seat.
    pub fn follow(&mut self, state: &State) -> Vec<(Fingerprint, u8)> {
        let devices = state.devices.iter().map(|device| {
            let is_busy = |fingerprint: &Fingerprint| {
                let mut transfers = state.transfers.iter();
                transfers.any(|transfer| transfer.peer.fingerprint == *fingerprint)
            };
            Guest {
                spot: Spot::Device(device.fingerprint.clone()),
                rank: match device.standing {
                    Standing::Known(_) => Rank::Known,
                    Standing::Impostor { .. } => Rank::Watched,
                    Standing::Unknown if is_busy(&device.fingerprint) => Rank::Watched,
                    Standing::Unknown => Rank::Stranger,
                },
                seat: device.seat.map(usize::from),
                kept: device.kept,
            }
        });
        let plain = state.unencrypted.iter().map(|device| Guest {
            spot: Spot::Unencrypted(device.address.clone()),
            rank: Rank::Stranger,
            seat: None,
            kept: false,
        });
        let mut new: Vec<Guest> = devices.chain(plain).collect();

        for seat in &mut self.0 {
            let sitting = seat.take();
            let at = sitting.and_then(|sitting| {
                let mut guests = new.iter();
                guests.position(|guest| guest.spot == sitting.spot)
            });
            *seat = at.map(|at| new.remove(at));
        }
        // Those who had a seat before the others.
        new.sort_by_key(|guest| guest.seat.is_none());
        for guest in new {
            let wanted = guest.seat.filter(|seat| self.is_free(*seat));
            let seat = wanted.unwrap_or_else(|| {
                let free = (0..).find(|seat| self.is_free(*seat));
                free.expect("the numbers do not run out")
            });
            if self.0.len() <= seat {
                self.0.resize(seat + 1, None);
            }
            self.0[seat] = Some(guest);
        }

        self.taken()
            .filter(|(seat, guest)| guest.kept && guest.seat != Some(*seat))
            .filter_map(|(seat, guest)| match &guest.spot {
                Spot::Device(fingerprint) => Some((fingerprint.clone(), u8::try_from(seat).ok()?)),
                _ => None,
            })
            .collect()
    }

    /// How many have a seat.
    pub fn len(&self) -> usize {
        self.taken().count()
    }

    fn is_free(&self, seat: usize) -> bool {
        self.0.get(seat).is_none_or(Option::is_none)
    }

    fn taken(&self) -> impl Iterator<Item = (usize, &Guest)> {
        let seats = self.0.iter().enumerate();
        seats.filter_map(|(seat, guest)| Some((seat, guest.as_ref()?)))
    }

    /// Who is on each of the `room` seats that the window has. When there are
    /// too many, the strangers are counted together on one of them.
    pub fn seated(&self, room: usize) -> Vec<(usize, Spot)> {
        self.seat(room, self.len() > room)
    }

    /// The same with one seat more for the others, when they are more than
    /// `room`: each of the `room` seats keeps a device.
    pub fn with_more(&self, room: usize) -> Vec<(usize, Spot)> {
        self.seat(room + 1, self.len() > room)
    }

    fn seat(&self, room: usize, is_crowded: bool) -> Vec<(usize, Spot)> {
        let mut guests: Vec<(usize, &Guest)> = self.taken().collect();
        let all = guests.len();
        if is_crowded {
            let Some(own) = room.checked_sub(1) else {
                return Vec::new();
            };
            guests.retain(|(_, guest)| guest.rank != Rank::Stranger);
            guests.sort_by_key(|(seat, guest)| (guest.rank, *seat));
            guests.truncate(own);
        }
        let (sitting, moved): (Vec<_>, Vec<_>) =
            guests.into_iter().partition(|(seat, _)| *seat < room);
        let free = (0..room).filter(|seat| !sitting.iter().any(|(taken, _)| taken == seat));
        let mut free: Vec<usize> = free.collect();
        // The last one, where nobody has to leave it.
        let crowd = is_crowded.then(|| free.pop()).flatten();
        let count = all - sitting.len() - moved.len();
        let moved = free
            .into_iter()
            .zip(moved.into_iter().map(|(_, guest)| guest));
        let mut seated: Vec<(usize, Spot)> = sitting
            .into_iter()
            .chain(moved)
            .map(|(seat, guest)| (seat, guest.spot.clone()))
            .chain(crowd.map(|seat| (seat, Spot::Others(count))))
            .collect();
        seated.sort_by_key(|(seat, _)| *seat);
        seated
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::{device, fingerprint, sending};
    use crate::engine::state::{Device, Peer, Transfer};

    /// One that never had a seat.
    fn new(number: u8) -> Device {
        Device {
            seat: None,
            ..device(number)
        }
    }

    fn state(numbers: &[u8]) -> State {
        State {
            devices: numbers.iter().map(|number| new(*number)).collect(),
            ..State::default()
        }
    }

    fn spot(number: u8) -> Spot {
        Spot::Device(fingerprint(number))
    }

    // Among the devices of the tests, 1, 2 and 4 are known.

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
    fn a_kept_device_finds_its_seat_again_after_a_restart() {
        let mut seats = Seats::default();
        // The phone came after a stranger.
        assert_eq!(seats.follow(&state(&[3])), []);
        let told = seats.follow(&state(&[1, 3]));
        assert_eq!(told, [(fingerprint(1), 1)], "the stranger is not kept");

        let mut kept = state(&[2, 1, 3]);
        kept.devices[1].seat = Some(1);
        let mut seats = Seats::default();
        let told = seats.follow(&kept);
        assert_eq!(told, [(fingerprint(2), 0)]);
        assert_eq!(seats.seated(8), [(0, spot(2)), (1, spot(1)), (2, spot(3))]);
        // Nothing is told again once it is written.
        kept.devices[0].seat = Some(0);
        assert_eq!(seats.follow(&kept), []);
    }

    #[test]
    fn strangers_share_a_seat_when_there_are_too_many() {
        let mut seats = Seats::default();
        seats.follow(&state(&[3, 1, 5, 6, 2]));
        assert_eq!(seats.seated(5).len(), 5);
        // The known ones stay where they are.
        assert_eq!(
            seats.seated(4),
            [(0, spot(2)), (1, spot(1)), (3, Spot::Others(3))]
        );
        assert_eq!(seats.seated(2), [(0, Spot::Others(4)), (1, spot(1))]);
        assert_eq!(seats.seated(1), [(0, Spot::Others(5))]);
        assert_eq!(seats.seated(0), []);
    }

    #[test]
    fn the_plates_of_a_row_keep_a_device_each_and_the_others_go_at_the_end() {
        let mut seats = Seats::default();
        seats.follow(&state(&[3, 1, 5, 6, 2]));
        assert_eq!(seats.len(), 5);
        // Two plates and "+N": the known ones first, then a stranger.
        let row = seats.with_more(2);
        let devices: Vec<_> = row
            .iter()
            .filter(|(_, spot)| !matches!(spot, Spot::Others(_)))
            .collect();
        assert_eq!(devices.len(), 2, "{row:?}");
        assert!(
            row.contains(&(1, spot(1))) && row.iter().any(|(_, spot)| *spot == Spot::Others(3))
        );
        // One too many is no crowd for `seated`, it is one for the row: the
        // strangers go together behind "+N", as on any crowded row.
        assert_eq!(seats.seated(5).len(), 5);
        let row = seats.with_more(4);
        let has = |wanted: Spot| row.iter().any(|(_, spot)| *spot == wanted);
        assert!(has(spot(1)) && has(spot(2)), "{row:?}");
        assert!(has(Spot::Others(3)), "{row:?}");
        assert_eq!(seats.with_more(5).len(), 5, "all of them fit");
    }

    #[test]
    fn a_place_left_by_someone_is_used_before_anybody_is_hidden() {
        let mut seats = Seats::default();
        seats.follow(&state(&[1, 2, 3, 5]));
        seats.follow(&state(&[1, 3, 5]));
        assert_eq!(seats.seated(3), [(0, spot(1)), (1, spot(5)), (2, spot(3))]);
    }

    #[test]
    fn a_warning_or_a_transfer_is_not_hidden_among_strangers() {
        let mut crowd = state(&[3, 5, 6, 7, 8]);
        crowd.devices[3].standing = Standing::Impostor { known_as: None };
        crowd.transfers = vec![Transfer {
            peer: Peer {
                fingerprint: fingerprint(6),
                ..sending().peer
            },
            ..sending()
        }];
        let mut seats = Seats::default();
        seats.follow(&crowd);
        assert_eq!(
            seats.seated(4),
            [(1, Spot::Others(3)), (2, spot(6)), (3, spot(7))]
        );
    }
}
