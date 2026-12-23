//! The pictures that were pasted, which exist as files only here. They stay long
//! enough to leave, and to be sent again.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// As long as a parcel waits before the user is asked about it.
const KEPT: Duration = Duration::from_secs(7 * 24 * 3_600);

/// Removes the old ones, except those that a parcel still has to bring.
pub fn sweep(folder: &Path, needed: &[&PathBuf], now: SystemTime) {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    for path in entries.map(|entry| entry.path()) {
        let written = path
            .symlink_metadata()
            .and_then(|details| details.modified());
        let is_old = written.is_ok_and(|date| {
            let age = now.duration_since(date);
            age.is_ok_and(|age| age > KEPT)
        });
        if is_old
            && !needed.contains(&&path)
            && let Err(error) = fs::remove_file(&path)
        {
            tracing::warn!("cannot remove an old picture: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_picture_goes_unless_it_still_has_to_leave() {
        let folder = tempfile::tempdir().unwrap();
        let [old, needed, new] = ["old", "needed", "new"].map(|name| {
            let path = folder.path().join(name);
            fs::write(&path, "x").unwrap();
            path
        });
        let now = SystemTime::now();
        for path in [&old, &needed] {
            let file = fs::File::options().write(true).open(path).unwrap();
            file.set_modified(now - KEPT - Duration::from_secs(60))
                .unwrap();
        }
        sweep(folder.path(), &[&needed], now);
        assert_eq!(
            [&old, &needed, &new].map(|one| one.exists()),
            [false, true, true]
        );
        sweep(&folder.path().join("none"), &[], now);
    }
}
