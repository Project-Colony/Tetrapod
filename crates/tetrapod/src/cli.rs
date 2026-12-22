//! The command line: the window, `tetrapod send FILE...` and the options.

use crate::NAME;
use crate::i18n::t_with;
use crate::instance::Order;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

/// What the command line asks for.
#[derive(Debug, PartialEq)]
enum Command {
    Launch(Launch),
    Version,
    Help,
    /// `send` without a file.
    NoFile,
    Unknown(String),
}

/// How the program starts, when it is not running yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Launch {
    pub order: Order,
    /// Without a window: for the start of the session.
    pub background: bool,
}

fn parse(arguments: impl Iterator<Item = OsString>) -> Command {
    let mut arguments = arguments.peekable();
    let window = |background| {
        Command::Launch(Launch {
            order: Order::Show,
            background,
        })
    };
    let Some(first) = arguments.next() else {
        return window(false);
    };
    let command = match first.to_str() {
        Some("show") => window(false),
        Some("--background") => window(true),
        Some("-V" | "--version") => return Command::Version,
        Some("-h" | "--help") => return Command::Help,
        Some("send") => {
            // After `--`, a name can look like an option.
            let is_marked = arguments.next_if(|next| next == "--").is_some();
            let files: Vec<OsString> = arguments.collect();
            let option = files
                .iter()
                .find(|file| !is_marked && file.to_string_lossy().starts_with('-'));
            return match option {
                Some(option) => Command::Unknown(option.to_string_lossy().into_owned()),
                None if files.is_empty() => Command::NoFile,
                None => Command::Launch(Launch {
                    order: Order::Add(files),
                    background: false,
                }),
            };
        }
        _ => return Command::Unknown(first.to_string_lossy().into_owned()),
    };
    match arguments.next() {
        Some(extra) => Command::Unknown(extra.to_string_lossy().into_owned()),
        None => command,
    }
}

/// Exactly `<binary> X.Y.Z`: the release workflow smoke-tests it.
pub const VERSION_LINE: &str = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"));

fn usage() -> String {
    t_with("usage", &[("bin", env!("CARGO_PKG_NAME")), ("name", NAME)])
}

/// Reads the arguments. `Err` when everything they ask is already done, or
/// wrong.
pub fn read(arguments: impl Iterator<Item = OsString>) -> Result<Launch, ExitCode> {
    let command = parse(arguments);
    #[cfg(windows)]
    if !matches!(&command, Command::Launch(launch) if launch.order == Order::Show) {
        attach_parent_console();
    }
    let wrong = |what: String| {
        eprintln!("{what}\n\n{}", usage());
        ExitCode::from(2)
    };
    match command {
        Command::Launch(mut launch) => {
            if let Order::Add(files) = &mut launch.order {
                whole_paths(files)?;
            }
            Ok(launch)
        }
        Command::Version => {
            println!("{VERSION_LINE}");
            Err(ExitCode::SUCCESS)
        }
        Command::Help => {
            println!("{VERSION_LINE}\n\n{}", usage());
            Err(ExitCode::SUCCESS)
        }
        Command::NoFile => Err(wrong(t_with("send_no_file", &[]))),
        Command::Unknown(argument) => Err(wrong(t_with("unknown_argument", &[("arg", &argument)]))),
    }
}

/// Makes the paths whole and checks that they exist: here is where the user
/// can read that one does not.
fn whole_paths(files: &mut [OsString]) -> Result<(), ExitCode> {
    let mut missing = false;
    for file in files.iter_mut() {
        let there = Path::new(file)
            .symlink_metadata()
            .and_then(|_| std::path::absolute(&*file));
        match there {
            Ok(path) => *file = path.into(),
            Err(error) => {
                missing = true;
                let error = error.to_string();
                eprintln!(
                    "{}",
                    t_with(
                        "send_cannot_read",
                        &[("file", &file.to_string_lossy()), ("error", &error)]
                    )
                );
            }
        }
    }
    if missing {
        Err(ExitCode::FAILURE)
    } else {
        Ok(())
    }
}

/// A windowed build starts with no console, so the text of `--version`,
/// `--help` or an error would show nowhere even when a terminal started it.
/// This borrows that terminal's console. Output redirected to a file or a pipe
/// still goes there. Not for a normal launch: a process attached to a console
/// ends with it.
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;

    // SAFETY: AttachConsole takes a process ID and touches nothing in this
    // process's memory. Its only failure, no console to attach to, is ignored
    // on purpose.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_all(arguments: &[&str]) -> Command {
        parse(arguments.iter().map(OsString::from))
    }

    fn launch(order: Order, background: bool) -> Command {
        Command::Launch(Launch { order, background })
    }

    #[test]
    fn only_the_known_arguments_are_accepted() {
        assert_eq!(read_all(&[]), launch(Order::Show, false));
        assert_eq!(read_all(&["show"]), launch(Order::Show, false));
        assert_eq!(read_all(&["--background"]), launch(Order::Show, true));
        assert_eq!(read_all(&["--version"]), Command::Version);
        assert_eq!(read_all(&["-V"]), Command::Version);
        assert_eq!(read_all(&["--help"]), Command::Help);
        assert_eq!(read_all(&["-h"]), Command::Help);
        assert_eq!(read_all(&["--nope"]), Command::Unknown("--nope".into()));
        assert_eq!(read_all(&["show", "x"]), Command::Unknown("x".into()));
        assert_eq!(
            read_all(&["file.txt", "--version"]),
            Command::Unknown("file.txt".into())
        );
        assert_eq!(read_all(&[""]), Command::Unknown(String::new()));
    }

    #[test]
    fn send_takes_files_and_leaves_room_for_options() {
        let add = |files: &[&str]| {
            let files = files.iter().map(OsString::from).collect();
            launch(Order::Add(files), false)
        };
        assert_eq!(read_all(&["send", "a", "b c"]), add(&["a", "b c"]));
        assert_eq!(read_all(&["send"]), Command::NoFile);
        assert_eq!(read_all(&["send", "--"]), Command::NoFile);
        assert_eq!(
            read_all(&["send", "a", "--to"]),
            Command::Unknown("--to".into())
        );
        assert_eq!(read_all(&["send", "--", "-x"]), add(&["-x"]));
    }

    #[test]
    fn a_path_is_whole_and_exists() {
        let folder = tempfile::tempdir().unwrap();
        let there = folder.path().join("there");
        std::fs::write(&there, "x").unwrap();
        let mut files = [OsString::from(&there)];
        assert!(whole_paths(&mut files).is_ok());
        assert_eq!(files[0], there);
        let mut files = [OsString::from(&there), folder.path().join("gone").into()];
        assert!(whole_paths(&mut files).is_err());
    }
}
