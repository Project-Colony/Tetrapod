//! The log: one file in the data directory, and stderr.

use crate::NAME;
use colony_ui::paths;
use std::fs::File;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Mutex;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::writer::MakeWriterExt;

const FILE: &str = concat!(env!("CARGO_PKG_NAME"), ".log");

/// What the file holds at most. Anybody on the network can have a line written, by
/// calling this computer badly.
const MOST: u64 = 10 * 1024 * 1024;

/// Writes until `left` is used up, then nothing more.
struct Limited<W> {
    to: W,
    left: u64,
}

impl<W: Write> Write for Limited<W> {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        if let Some(left) = self.left.checked_sub(line.len() as u64) {
            self.left = left;
            self.to.write_all(line)?;
        } else {
            self.left = 0;
        }
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.to.flush()
    }
}

/// Where the log is, found without creating anything.
pub fn file_path() -> Option<PathBuf> {
    paths::locate::data_dir(NAME).ok().map(|dir| dir.join(FILE))
}

/// Starts logging, in a file that holds one run and starts empty at each
/// launch. A desktop launch has no terminal, and a Windows build no console,
/// so stderr alone would reach nobody. `RUST_LOG` replaces the default filter.
/// Without `stderr`, a terminal only shows what it asked for.
pub fn init(stderr: bool) {
    // iced and wgpu are chatty at info, so only their warnings are kept.
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(concat!("warn,", env!("CARGO_CRATE_NAME"), "=info")));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false);

    match paths::data_dir(NAME)
        .and_then(|dir| File::create(dir.join(FILE)))
        .map(|to| Limited { to, left: MOST })
    {
        Ok(file) if !stderr => builder.with_writer(Mutex::new(file)).init(),
        Ok(file) => builder
            .with_writer(Mutex::new(file).and(std::io::stderr))
            .init(),
        Err(error) => {
            builder.with_writer(std::io::stderr).init();
            tracing::warn!("no log file, stderr only: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_does_not_fill_the_disk() {
        let mut log = Limited {
            to: Vec::new(),
            left: 10,
        };
        for line in ["one\n", "two\n", "three\n", "4\n"] {
            log.write_all(line.as_bytes()).unwrap();
        }
        assert_eq!(log.to, b"one\ntwo\n", "whole lines, and none after");
    }
}
