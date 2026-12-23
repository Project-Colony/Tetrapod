//! A folder that is held open, to write what others send in it. Everything is
//! reached from the folder itself, one name at a time, and a link is never
//! followed: whatever is put in the way meanwhile, nothing lands elsewhere.
//!
//! Each name must be a single one, as `names::parts` gives them. On Windows
//! there is no such handle in the standard library, and the paths are checked
//! before each use instead.

use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// What tells a folder from another one that has its path later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    inode: u64,
    /// In nanoseconds after 1970, where the disk keeps it.
    born: Option<u64>,
}

impl Mark {
    fn of(details: &fs::Metadata) -> Self {
        let born = details.created().ok();
        let born = born.and_then(|born| born.duration_since(UNIX_EPOCH).ok());
        #[cfg(unix)]
        let inode = std::os::unix::fs::MetadataExt::ino(details);
        #[cfg(not(unix))]
        let inode = 0;
        Self {
            inode,
            born: born.and_then(|born| u64::try_from(born.as_nanos()).ok()),
        }
    }

    /// `None` when there is no folder, or a link in its place.
    pub fn at(path: &Path) -> Option<Self> {
        let details = fs::symlink_metadata(path).ok()?;
        details.is_dir().then(|| Self::of(&details))
    }
}

#[derive(Debug)]
pub struct Folder {
    #[cfg(unix)]
    handle: File,
    path: PathBuf,
}

#[cfg(unix)]
mod system {
    use super::{File, Folder, Path, io};
    use rustix::fs::{self, AtFlags, Mode, OFlags};
    use rustix::io::Errno;

    const FOLDER: OFlags = OFlags::DIRECTORY.union(OFlags::CLOEXEC);

    impl Folder {
        /// The folder the user chose. It can be a link.
        pub fn open(path: &Path) -> io::Result<Self> {
            let handle = fs::open(path, FOLDER.union(OFlags::RDONLY), Mode::empty())?;
            Ok(Self {
                handle: handle.into(),
                path: path.into(),
            })
        }

        pub fn again(&self) -> io::Result<Self> {
            Ok(Self {
                handle: self.handle.try_clone()?,
                path: self.path.clone(),
            })
        }

        /// The folder `name` in this one. Fails on a link.
        pub fn enter(&self, name: &str) -> io::Result<Self> {
            let flags = FOLDER | OFlags::RDONLY | OFlags::NOFOLLOW;
            let handle = fs::openat(&self.handle, name, flags, Mode::empty())?;
            Ok(Self {
                handle: handle.into(),
                path: self.path.join(name),
            })
        }

        pub fn make(&self, name: &str) -> io::Result<()> {
            Ok(fs::mkdirat(&self.handle, name, Mode::from_raw_mode(0o755))?)
        }

        /// One that other users cannot look into.
        pub fn make_private(&self, name: &str) -> io::Result<()> {
            Ok(fs::mkdirat(&self.handle, name, Mode::RWXU)?)
        }

        /// A new file. Never one that can be run.
        pub fn create(&self, name: &str) -> io::Result<File> {
            let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL;
            let flags = flags | OFlags::NOFOLLOW | OFlags::CLOEXEC;
            let mode = Mode::from_raw_mode(0o644);
            Ok(fs::openat(&self.handle, name, flags, mode)?.into())
        }

        /// Whether anything has this name, a link included.
        pub fn has(&self, name: &str) -> bool {
            fs::statat(&self.handle, name, AtFlags::SYMLINK_NOFOLLOW).is_ok()
        }

        pub fn remove(&self, name: &str) -> io::Result<()> {
            Ok(fs::unlinkat(&self.handle, name, AtFlags::empty())?)
        }

        /// Removes an empty folder.
        pub fn remove_folder(&self, name: &str) -> io::Result<()> {
            Ok(fs::unlinkat(&self.handle, name, AtFlags::REMOVEDIR)?)
        }

        pub(super) fn rename(&self, name: &str, to: &Self, new: &str) -> io::Result<()> {
            Ok(fs::renameat(&self.handle, name, &to.handle, new)?)
        }

        /// The same, which the system refuses when `new` is taken. `None` where
        /// it cannot promise that.
        #[cfg(any(target_os = "linux", target_os = "android", target_os = "macos"))]
        pub(super) fn rename_to_free(
            &self,
            name: &str,
            to: &Self,
            new: &str,
        ) -> Option<io::Result<()>> {
            let flags = fs::RenameFlags::NOREPLACE;
            match fs::renameat_with(&self.handle, name, &to.handle, new, flags) {
                // Some network and USB disks do not know the flag. A name they
                // refuse gives the same error, and is refused again after this.
                Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) => None,
                result => Some(result.map_err(io::Error::from)),
            }
        }

        #[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos")))]
        pub(super) fn rename_to_free(
            &self,
            _name: &str,
            _to: &Self,
            _new: &str,
        ) -> Option<io::Result<()>> {
            None
        }
    }
}

#[cfg(not(unix))]
mod system {
    use super::{File, Folder, Path, fs, io};

    impl Folder {
        /// The folder the user chose. It can be a link.
        pub fn open(path: &Path) -> io::Result<Self> {
            if !fs::metadata(path)?.is_dir() {
                return Err(io::ErrorKind::NotADirectory.into());
            }
            Ok(Self { path: path.into() })
        }

        pub fn again(&self) -> io::Result<Self> {
            Ok(Self {
                path: self.path.clone(),
            })
        }

        /// The folder `name` in this one. Fails on a link.
        pub fn enter(&self, name: &str) -> io::Result<Self> {
            let path = self.path.join(name);
            if !fs::symlink_metadata(&path)?.is_dir() {
                return Err(io::ErrorKind::NotADirectory.into());
            }
            Ok(Self { path })
        }

        pub fn make(&self, name: &str) -> io::Result<()> {
            fs::create_dir(self.path.join(name))
        }

        /// The folder of the user is already closed to the others.
        pub fn make_private(&self, name: &str) -> io::Result<()> {
            self.make(name)
        }

        pub fn create(&self, name: &str) -> io::Result<File> {
            let mut options = File::options();
            let options = options.write(true).create_new(true);
            options.open(self.path.join(name))
        }

        /// Whether anything has this name, a link included.
        pub fn has(&self, name: &str) -> bool {
            fs::symlink_metadata(self.path.join(name)).is_ok()
        }

        pub fn remove(&self, name: &str) -> io::Result<()> {
            fs::remove_file(self.path.join(name))
        }

        /// Removes an empty folder.
        pub fn remove_folder(&self, name: &str) -> io::Result<()> {
            fs::remove_dir(self.path.join(name))
        }

        pub(super) fn rename(&self, name: &str, to: &Self, new: &str) -> io::Result<()> {
            fs::rename(self.path.join(name), to.path.join(new))
        }

        pub(super) fn rename_to_free(
            &self,
            _name: &str,
            _to: &Self,
            _new: &str,
        ) -> Option<io::Result<()>> {
            None
        }
    }
}

impl Folder {
    /// Where it was when it was opened, for messages and lists.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Waits until what was written on this disk, these files among it, is
    /// really there.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn sync(&self, _files: &[PathBuf]) -> io::Result<()> {
        Ok(rustix::fs::syncfs(&self.handle)?)
    }

    /// Here each file is waited for, one after the other.
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    pub fn sync(&self, files: &[PathBuf]) -> io::Result<()> {
        for file in files {
            // The user may have moved it since.
            if let Ok(file) = File::options().write(true).open(file) {
                file.sync_all()?;
            }
        }
        Ok(())
    }

    /// Gives the file `name` its place in the folder `to`, on the same disk.
    /// Fails when `new` is taken, by whatever it is.
    pub fn publish(&self, name: &str, to: &Self, new: &str) -> io::Result<()> {
        if let Some(result) = self.rename_to_free(name, to, new) {
            return result;
        }
        // Made empty, it is ours alone: the rename replaces nothing of anyone's.
        drop(to.create(new)?);
        self.rename(name, to, new).inspect_err(|_| {
            let _ = to.remove(new);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_is_taken_is_refused_in_both_ways() {
        let root = tempfile::tempdir().unwrap();
        let folder = Folder::open(root.path()).unwrap();
        folder.make_private("staging").unwrap();
        let staging = folder.enter("staging").unwrap();
        fs::write(root.path().join("a.txt"), "mine").unwrap();
        for name in ["0", "1"] {
            fs::write(staging.path().join(name), name).unwrap();
        }

        let taken = staging.publish("0", &folder, "a.txt").unwrap_err();
        assert_eq!(taken.kind(), io::ErrorKind::AlreadyExists);
        staging.publish("0", &folder, "b.txt").unwrap();
        let read = |name| fs::read_to_string(root.path().join(name)).unwrap();
        assert_eq!((read("a.txt"), read("b.txt")), ("mine".into(), "0".into()));

        // As where the system cannot do it in one step.
        assert!(folder.create("b.txt").is_err());
        drop(folder.create("c.txt").unwrap());
        staging.rename("1", &folder, "c.txt").unwrap();
        assert_eq!(read("c.txt"), "1");
        assert_eq!(staging.path().read_dir().unwrap().count(), 0);
        folder.remove_folder("staging").unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_neither_entered_nor_written_through() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        symlink(outside.path(), root.path().join("folder")).unwrap();
        symlink(outside.path().join("new"), root.path().join("file")).unwrap();
        let folder = Folder::open(root.path()).unwrap();
        assert!(folder.enter("folder").is_err());
        assert!(folder.create("file").is_err());
        assert!(folder.has("file"));
        fs::write(root.path().join("0"), "x").unwrap();
        assert!(folder.publish("0", &folder, "file").is_err());
        assert_eq!(outside.path().read_dir().unwrap().count(), 0);

        // The folder stays the one that was opened, whatever takes its path.
        folder.make("inside").unwrap();
        let inside = folder.enter("inside").unwrap();
        fs::rename(root.path().join("inside"), root.path().join("moved")).unwrap();
        symlink(outside.path(), root.path().join("inside")).unwrap();
        drop(inside.create("late").unwrap());
        assert!(root.path().join("moved/late").exists());
        assert_eq!(outside.path().read_dir().unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn what_is_received_cannot_be_run_nor_changed_by_others() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let folder = Folder::open(root.path()).unwrap();
        drop(folder.create("a.sh").unwrap());
        folder.make_private("hidden").unwrap();
        let mode = |name| {
            let details = fs::metadata(root.path().join(name)).unwrap();
            details.permissions().mode() & 0o777
        };
        assert_eq!(mode("a.sh") & 0o133, 0);
        assert_eq!(mode("hidden"), 0o700);
    }
}
