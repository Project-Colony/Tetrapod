//! The entry in the menu of Nautilus: a script in its folder, which sends what is
//! selected. Nautilus shows it under "Scripts" after a right click on a file.

use crate::i18n::{Locale, t, t_in};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Tells our script from one that somebody else wrote under the same name.
const MARK: &str = "# Written by Tetrapod, which replaces it. Switch it off in its Preferences.";

/// The folder of the scripts of this user. `None` where there is no Nautilus.
pub fn folder() -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        dirs::data_dir().map(|data| data.join("nautilus").join("scripts"))
    } else {
        None
    }
}

/// Whether Nautilus is on this computer.
pub fn has_nautilus() -> bool {
    std::env::var_os("PATH").is_some_and(|folders| {
        std::env::split_paths(&folders).any(|folder| folder.join("nautilus").exists())
    })
}

/// The script, under its name in any language.
pub fn find(folder: &Path) -> Option<PathBuf> {
    let names = [Locale::En, Locale::Fr].map(|locale| t_in(locale, "script_name"));
    let mut paths = names.into_iter().map(|name| folder.join(name));
    paths.find(|path| is_ours(path))
}

fn is_ours(path: &Path) -> bool {
    let is_file = path
        .symlink_metadata()
        .is_ok_and(|details| details.is_file());
    is_file && fs::read_to_string(path).is_ok_and(|text| text.contains(MARK))
}

/// Writes the script, under its name in the language of now. A file of somebody
/// else that has this name stays as it is, and this is an error.
pub fn add(folder: &Path, program: &Path) -> io::Result<()> {
    let path = folder.join(t("script_name"));
    if path.symlink_metadata().is_ok() && !is_ours(&path) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let old = find(folder).filter(|old| *old != path);
    fs::create_dir_all(folder)?;
    // In one move: Nautilus can read it at any moment. Hidden, so that it is not
    // in the menu meanwhile.
    let new = folder.join(".tetrapod.tmp");
    let written = fs::write(&new, content(program))
        .and_then(|()| make_runnable(&new))
        .and_then(|()| fs::rename(&new, &path));
    if written.is_err() {
        let _ = fs::remove_file(&new);
    }
    written?;
    old.map_or(Ok(()), fs::remove_file)
}

pub fn remove(folder: &Path) -> io::Result<()> {
    find(folder).map_or(Ok(()), fs::remove_file)
}

/// Writes the script again when the program has moved or the language is another
/// one. Nothing when it was not asked for.
pub fn repair(folder: &Path, program: &Path) -> io::Result<()> {
    let Some(path) = find(folder) else {
        return Ok(());
    };
    let is_right = path
        .file_name()
        .is_some_and(|name| name == t("script_name"))
        && fs::read_to_string(&path)? == content(program);
    if is_right {
        return Ok(());
    }
    add(folder, program)
}

fn content(program: &Path) -> String {
    let program = program.to_string_lossy().replace('\'', r"'\''");
    // Nautilus gives the names without their folder, and runs it there. After the
    // two dashes, a name can start with one.
    format!("#!/bin/sh\n{MARK}\nexec '{program}' send -- \"$@\"\n")
}

#[cfg(unix)]
fn make_runnable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_runnable(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;
    use crate::i18n::set_locale;
    use std::process::Command;

    fn names(folder: &Path) -> Vec<String> {
        let entries = fs::read_dir(folder).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        names.collect()
    }

    #[test]
    fn the_script_sends_what_nautilus_gives_whatever_the_names() {
        with_globals(|| {
            let root = tempfile::tempdir().unwrap();
            let folder = root.path().join("nautilus/scripts");
            // A program that says what it was asked, in a folder with a quote.
            let program = root.path().join("L'app/tetrapod");
            fs::create_dir_all(program.parent().unwrap()).unwrap();
            fs::write(&program, "#!/bin/sh\nprintf '[%s]' \"$@\"\n").unwrap();
            make_runnable(&program).unwrap();
            add(&folder, &program).unwrap();
            let script = find(&folder).unwrap();
            assert_eq!(script.file_name().unwrap(), "Envoyer avec Tetrapod");
            let said = Command::new(&script)
                .args(["-rf", "a b", "$(x)", "--to"])
                .output()
                .unwrap();
            let said = String::from_utf8(said.stdout).unwrap();
            assert_eq!(said, "[send][--][-rf][a b][$(x)][--to]");
        });
    }

    #[test]
    fn the_script_follows_the_program_and_the_language_and_goes() {
        with_globals(|| {
            let root = tempfile::tempdir().unwrap();
            let folder = root.path().join("scripts");
            let (old, new) = (Path::new("/apps/tetrapod"), Path::new("/apps/2/tetrapod"));
            repair(&folder, new).unwrap();
            assert!(!folder.exists(), "nothing is added that was not asked for");
            add(&folder, old).unwrap();
            repair(&folder, new).unwrap();
            let text = fs::read_to_string(find(&folder).unwrap()).unwrap();
            assert!(text.contains("exec '/apps/2/tetrapod' send"));
            set_locale(Locale::En);
            repair(&folder, new).unwrap();
            assert_eq!(names(&folder), ["Send with Tetrapod"]);
            remove(&folder).unwrap();
            remove(&folder).unwrap();
            assert!(names(&folder).is_empty());
        });
    }

    #[test]
    fn a_script_of_somebody_else_stays() {
        with_globals(|| {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("Envoyer avec Tetrapod");
            let program = Path::new("/apps/tetrapod");
            fs::write(&path, "#!/bin/sh\necho mine\n").unwrap();
            let error = add(folder.path(), program).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
            repair(folder.path(), program).unwrap();
            remove(folder.path()).unwrap();
            let kept = fs::read_to_string(&path).unwrap();
            assert_eq!(kept, "#!/bin/sh\necho mine\n");
            // A link could lead to any file.
            fs::remove_file(&path).unwrap();
            let elsewhere = folder.path().join("elsewhere");
            fs::write(&elsewhere, content(program)).unwrap();
            std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
            assert!(add(folder.path(), program).is_err());
            assert_eq!(names(folder.path()).len(), 2);
        });
    }
}
