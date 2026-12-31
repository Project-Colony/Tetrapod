//! What is on the disk, for somebody who asks while no engine shows it.

use super::Places;
use super::known::Known;
use super::parcel::{Chosen, name_of};
use super::shelf::{Found, Shelf};
use super::state::{Count, Device, State, Transfer, Wait};

/// The known devices, of which nobody knows whether they are there, and the
/// parcels that wait. Changes nothing.
pub fn at_rest(places: &Places) -> State {
    let known = Known::look(places.known());
    let devices = known.all().iter().map(|device| Device {
        folder: device.folder.clone(),
        completes: device.completes,
        is_silenced: false,
        exchanges: [].into(),
        fingerprint: device.fingerprint.clone(),
        name: device.name.clone(),
        kind: device.kind,
        model: String::new(),
        standing: known.standing(&device.fingerprint, &device.name),
        here: false,
        last_seen: device.last_seen,
        links: device.links.clone(),
        near: false,
        kept: true,
        seat: device.seat,
    });
    let found = Shelf::new(places.outbox()).look();
    State {
        devices: devices.collect(),
        transfers: found.iter().map(waiting).collect(),
        ..State::default()
    }
}

/// A parcel of the shelf, as the window shows it.
pub(super) fn waiting(found: &Found) -> Transfer {
    let Found {
        id,
        waybill,
        settled,
    } = found;
    let has_begun = waybill.open.is_some() || !settled.done.is_empty();
    let wait = if has_begun { Wait::Cut } else { Wait::Away };
    let first = waybill.files.first().map(|file| file.sent_as.clone());
    Transfer {
        title: first.unwrap_or_else(|| first_name(&waybill.chosen)),
        files: Count {
            done: settled.done.len() as u64,
            total: waybill.files.len() as u64,
        },
        bytes: settled.weigh(&waybill.files),
        renewed: waybill.renewed.clone(),
        ..Transfer::to(*id, waybill.to.clone(), wait)
    }
}

/// What a parcel is called before its files are listed.
pub(super) fn first_name(chosen: &[Chosen]) -> String {
    let first = chosen.first();
    first.map(|one| name_of(&one.path)).unwrap_or_default()
}
