//! Starting with the session, without a window: an entry in the autostart
//! folder of the desktop. Hyprland, Sway and niri do not read that folder by
//! themselves, so their users get the line to add to their configuration.
//! Tetrapod never changes that file.

use crate::NAME;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The entry of this user. `None` where Tetrapod cannot start without a window:
/// it needs the icon beside the clock to be reached again.
pub fn entry() -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        dirs::config_dir().map(|config| config.join("autostart").join("tetrapod.desktop"))
    } else {
        None
    }
}

/// This program, wherever it is: Colony installs it outside of `PATH`.
pub fn program() -> io::Result<PathBuf> {
    let path = std::env::current_exe()?;
    // Linux marks the address of a running program whose file was replaced, by
    // an update for one. The new file is at the same address.
    let unmarked = path
        .to_str()
        .and_then(|path| path.strip_suffix(" (deleted)"))
        .map(PathBuf::from);
    Ok(unmarked.unwrap_or(path))
}

/// `icon` is a file: no theme of the desktop has it.
pub fn add(entry: &Path, program: &Path, icon: Option<&Path>) -> io::Result<()> {
    if let Some(folder) = entry.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(entry, content(program, icon))
}

pub fn remove(entry: &Path) -> io::Result<()> {
    match fs::remove_file(entry) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Writes the entry again when the program has moved.
pub fn repair(entry: &Path, program: &Path, icon: Option<&Path>) -> io::Result<()> {
    match fs::read_to_string(entry) {
        Ok(text) if text != content(program, icon) => add(entry, program, icon),
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn content(program: &Path, icon: Option<&Path>) -> String {
    // The rules of the Exec key: a quoted word, where these four are escaped,
    // in a file that has escapes of its own, and a percent sign written twice.
    let mut quoted = String::new();
    for letter in program.to_string_lossy().chars() {
        match letter {
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => quoted.extend(['\\', '\\', letter]),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(letter),
        }
    }
    let icon = icon.map_or(String::new(), |icon| {
        format!("Icon={}\n", icon.to_string_lossy().replace('\\', r"\\"))
    });
    format!(
        "[Desktop Entry]\nType=Application\nName={NAME}\nExec=\"{quoted}\" --background\n\
         {icon}Terminal=false\nX-GNOME-Autostart-enabled=true\n"
    )
}

/// A desktop that starts nothing from the autostart folder by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnFile {
    HyprlandLua,
    /// Its older configuration file.
    HyprlandConf,
    Sway,
    Niri,
}

impl OwnFile {
    pub fn current() -> Option<Self> {
        let is_set = |name| std::env::var_os(name).is_some();
        if is_set("HYPRLAND_INSTANCE_SIGNATURE") {
            let is_old = dirs::config_dir().is_some_and(|config| {
                let folder = config.join("hypr");
                folder.join("hyprland.conf").exists() && !folder.join("hyprland.lua").exists()
            });
            Some(if is_old {
                Self::HyprlandConf
            } else {
                Self::HyprlandLua
            })
        } else if is_set("SWAYSOCK") {
            Some(Self::Sway)
        } else if is_set("NIRI_SOCKET") {
            Some(Self::Niri)
        } else {
            None
        }
    }

    /// The file, as the user would write its name.
    pub fn name(self) -> &'static str {
        match self {
            Self::HyprlandLua => "~/.config/hypr/hyprland.lua",
            Self::HyprlandConf => "~/.config/hypr/hyprland.conf",
            Self::Sway => "~/.config/sway/config",
            Self::Niri => "~/.config/niri/config.kdl",
        }
    }

    /// The line that starts Tetrapod with the session.
    pub fn line(self, program: &Path) -> String {
        let program = program.to_string_lossy();
        let shell = format!("{} --background", quoted(&program));
        match self {
            Self::HyprlandLua => format!(
                "hl.on(\"hyprland.start\", function() hl.exec_cmd(\"{}\") end)",
                in_text(&shell)
            ),
            // "#" starts a comment there, even inside a command.
            Self::HyprlandConf => format!("exec-once = {}", shell.replace('#', "##")),
            Self::Sway => format!("exec {shell}"),
            Self::Niri => format!(
                "spawn-at-startup \"{}\" \"--background\"",
                in_text(&program)
            ),
        }
    }
}

/// One word for a shell.
fn quoted(word: &str) -> String {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "/._-+".contains(letter);
    if word.chars().all(is_plain) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// Inside the double quotes of a configuration file.
fn in_text(text: &str) -> String {
    text.replace('\\', r"\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_comes_follows_the_program_and_goes() {
        let folder = tempfile::tempdir().unwrap();
        let entry = folder.path().join("autostart/tetrapod.desktop");
        let (old, new) = (Path::new("/apps/tetrapod"), Path::new("/apps/2/tetrapod"));

        let icon = Some(Path::new("/data/a b/icon.png"));
        repair(&entry, new, icon).unwrap();
        assert!(!entry.exists(), "nothing is added that was not asked for");
        add(&entry, old, None).unwrap();
        let text = fs::read_to_string(&entry).unwrap();
        assert!(text.contains("\nExec=\"/apps/tetrapod\" --background\nTerminal"));
        repair(&entry, new, icon).unwrap();
        let text = fs::read_to_string(&entry).unwrap();
        assert!(text.contains("Exec=\"/apps/2/tetrapod\""));
        assert!(text.contains("\nIcon=/data/a b/icon.png\n"));
        remove(&entry).unwrap();
        remove(&entry).unwrap();
        assert!(!entry.exists());
    }

    #[test]
    fn a_strange_folder_stays_one_word() {
        let text = content(Path::new(r#"/a b/100%/$x "y"\z"#), None);
        assert!(text.contains(r#"Exec="/a b/100%%/\\$x \\"y\\"\\\\z" --background"#));
        let line = OwnFile::HyprlandLua.line(Path::new("/L'app/tetrapod"));
        assert!(line.contains(r#"hl.exec_cmd("'/L'\\''app/tetrapod' --background")"#));
    }

    #[test]
    fn each_desktop_gets_its_own_line() {
        let line = |file: OwnFile| file.line(Path::new("/apps/tetrapod"));
        assert_eq!(
            line(OwnFile::HyprlandLua),
            "hl.on(\"hyprland.start\", function() hl.exec_cmd(\"/apps/tetrapod --background\") end)"
        );
        assert_eq!(
            line(OwnFile::HyprlandConf),
            "exec-once = /apps/tetrapod --background"
        );
        assert_eq!(line(OwnFile::Sway), "exec /apps/tetrapod --background");
        assert_eq!(
            line(OwnFile::Niri),
            "spawn-at-startup \"/apps/tetrapod\" \"--background\""
        );
    }
}
