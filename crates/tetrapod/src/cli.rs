//! The command line: the window, `send`, `status` and the options.

use crate::NAME;
use crate::i18n::t_with;
use crate::instance::Order;
use crate::terminal::USAGE;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

/// What the command line asks for.
#[derive(Debug, PartialEq)]
enum Command {
    Launch(Order),
    Version,
    Help,
    /// `send` without a file.
    NoFile,
    /// `--to`, `--later` or `--yes-secrets` without the name of a device.
    NoName,
    Unknown(String),
}

fn parse(arguments: impl Iterator<Item = OsString>) -> Command {
    let mut arguments = arguments.peekable();
    let Some(first) = arguments.next() else {
        return Command::Launch(Order::Show);
    };
    let command = match first.to_str() {
        Some("show") => Command::Launch(Order::Show),
        Some("--background") => Command::Launch(Order::Run),
        Some("-V" | "--version") => return Command::Version,
        Some("-h" | "--help") => return Command::Help,
        Some("send") => return parse_send(arguments),
        Some("status") => {
            let json = arguments.next_if(|next| next == "--json").is_some();
            Command::Launch(Order::Status { json })
        }
        _ => return Command::Unknown(first.to_string_lossy().into_owned()),
    };
    match arguments.next() {
        Some(extra) => Command::Unknown(extra.to_string_lossy().into_owned()),
        None => command,
    }
}

/// `send FILE...`, with `--to NAME`, `--later` and `--yes-secrets` anywhere. After
/// `--`, a name can look like an option.
fn parse_send(mut arguments: impl Iterator<Item = OsString>) -> Command {
    let mut files = Vec::new();
    let mut to = None;
    let mut later = false;
    let mut with_secrets = false;
    let mut is_marked = false;
    while let Some(argument) = arguments.next() {
        let text = argument.to_string_lossy();
        if is_marked || !text.starts_with('-') {
            files.push(argument);
            continue;
        }
        match &*text {
            "--" => is_marked = true,
            "--later" => later = true,
            "--yes-secrets" => with_secrets = true,
            "--to" => match arguments.next() {
                Some(name) => to = Some(name.to_string_lossy().into_owned()),
                None => return Command::NoName,
            },
            text => match text.strip_prefix("--to=") {
                Some(name) => to = Some(name.to_string()),
                None => return Command::Unknown(text.to_string()),
            },
        }
    }
    match to.map(|name| name.trim().to_string()) {
        Some(name) if name.is_empty() => Command::NoName,
        // The window asks by itself.
        None if later || with_secrets => Command::NoName,
        _ if files.is_empty() => Command::NoFile,
        Some(to) => Command::Launch(Order::Send {
            to,
            files,
            later,
            with_secrets,
        }),
        None => Command::Launch(Order::Add(files)),
    }
}

/// Exactly `<binary> X.Y.Z`: the release workflow smoke-tests it.
pub const VERSION_LINE: &str = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"));

fn usage() -> String {
    t_with("usage", &[("bin", env!("CARGO_PKG_NAME")), ("name", NAME)])
}

/// Reads the arguments. `Err` when everything they ask is already done, or
/// wrong.
pub fn read(arguments: impl Iterator<Item = OsString>) -> Result<Order, ExitCode> {
    let command = parse(arguments);
    #[cfg(windows)]
    if command != Command::Launch(Order::Show) {
        attach_parent_console();
    }
    let wrong = |what: String| {
        eprintln!("{what}\n\n{}", usage());
        ExitCode::from(USAGE)
    };
    match command {
        Command::Launch(mut order) => {
            if let Order::Add(files) | Order::Send { files, .. } = &mut order {
                whole_paths(files)?;
            }
            Ok(order)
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
        Command::NoName => Err(wrong(t_with("send_no_name", &[]))),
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

    #[test]
    fn only_the_known_arguments_are_accepted() {
        assert_eq!(read_all(&[]), Command::Launch(Order::Show));
        assert_eq!(read_all(&["show"]), Command::Launch(Order::Show));
        assert_eq!(read_all(&["--background"]), Command::Launch(Order::Run));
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
            Command::Launch(Order::Add(files))
        };
        assert_eq!(read_all(&["send", "a", "b c"]), add(&["a", "b c"]));
        assert_eq!(read_all(&["send"]), Command::NoFile);
        assert_eq!(read_all(&["send", "--"]), Command::NoFile);
        assert_eq!(
            read_all(&["send", "a", "-t"]),
            Command::Unknown("-t".into())
        );
        assert_eq!(read_all(&["send", "--", "-x"]), add(&["-x"]));

        let send = |to: &str, files: &[&str], later| {
            Command::Launch(Order::Send {
                to: to.to_string(),
                files: files.iter().map(OsString::from).collect(),
                later,
                with_secrets: false,
            })
        };
        let Command::Launch(Order::Send { with_secrets, .. }) =
            read_all(&["send", "--yes-secrets", "--to", "My phone", "a"])
        else {
            panic!("not an order to send");
        };
        assert!(with_secrets);
        let phone = |later| send("My phone", &["a", "b"], later);
        assert_eq!(
            read_all(&["send", "a", "--to", "My phone", "b"]),
            phone(false)
        );
        assert_eq!(
            read_all(&["send", "--to=My phone", "--later", "a", "b"]),
            phone(true)
        );
        // A name can look like an option too.
        assert_eq!(
            read_all(&["send", "--to", "--later", "--", "--to"]),
            send("--later", &["--to"], false)
        );
        for wrong in [
            &["send", "a", "--to"][..],
            &["send", "a", "--to="],
            &["send", "a", "--later"],
            &["send", "a", "--yes-secrets"],
        ] {
            assert_eq!(read_all(wrong), Command::NoName, "{wrong:?}");
        }
        assert_eq!(read_all(&["send", "--to", "x"]), Command::NoFile);
        let status = |json| Command::Launch(Order::Status { json });
        assert_eq!(read_all(&["status"]), status(false));
        assert_eq!(read_all(&["status", "--json"]), status(true));
        assert_eq!(
            read_all(&["status", "json"]),
            Command::Unknown("json".into())
        );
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
