//! What can go wrong, as plain values. `crate::wording` turns each one into a
//! sentence that also says what to do.

use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    // Reaching a device.
    /// The text typed is not an address.
    NotAnAddress,
    /// The address typed is this computer.
    Itself,
    /// Nothing answers.
    Unreachable,
    /// Another device answers at the address of this one, with its own
    /// certificate. Nothing was sent to it.
    SomeoneElse,
    /// The device has encryption switched off.
    NotEncrypted,

    // The answer of the other device.
    /// Its user said no.
    Refused,
    /// It is already receiving something.
    Busy,
    /// It still waits for the rest of a transfer that was cut, and takes nothing
    /// else.
    Unclosed,
    /// The user typed a wrong PIN for the last time.
    WrongPin,
    /// Too many wrong PINs: it no longer listens to this computer for a while.
    Blocked,
    /// Its user did not answer.
    NoAnswer,
    /// It answered something else than the protocol allows.
    Unexpected { status: u16 },

    // During a transfer.
    /// Stopped here.
    Cancelled,
    /// Stopped by the other device.
    CancelledByPeer,
    /// The connection broke.
    Cut,
    /// No data for a minute.
    Silent,
    /// Tetrapod was closed.
    Closed,

    // One file.
    /// It is no longer there.
    Vanished,
    /// It cannot be read.
    Unreadable,
    /// It was written to while it was being sent.
    Changed,
    /// The other device could not save it.
    NotSaved,
    /// Its content is not what the sender announced.
    Damaged,

    // Sending.
    /// No file in what was chosen.
    NothingToSend,
    /// There are keys or passwords in it, and the user was not asked.
    HasSecrets,

    // Receiving.
    /// More files than [`super::MOST_FILES`].
    TooManyFiles,
    /// The announced sizes make no sense.
    ImpossibleSize,
    /// Nothing but the inside of a repository.
    OnlyRepository,
    /// The disk would be full.
    NoRoom { needed: u64, free: u64 },
    /// The folder for received files is not there: a disk that was unplugged.
    FolderMissing { path: PathBuf },
    /// The folder refuses to be written to.
    CannotWrite { path: PathBuf, detail: String },

    // Tetrapod's own files.
    /// The certificate of this computer cannot be read. It is left as it is.
    IdentityDamaged { path: PathBuf },
    /// The list of known devices could not be read; it was set aside at `path`.
    KnownDamaged { path: PathBuf },
    /// A parcel that was waiting could not be read; it was set aside at `path`.
    ParcelDamaged { path: PathBuf },
    /// One of Tetrapod's files cannot be written.
    Storage { path: PathBuf, detail: String },
}

impl Failure {
    /// For an error on one of Tetrapod's own files.
    pub fn storage(path: &Path, error: &io::Error) -> Self {
        Self::Storage {
            path: path.into(),
            detail: error.to_string(),
        }
    }
}
