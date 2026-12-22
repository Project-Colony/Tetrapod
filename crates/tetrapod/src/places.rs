//! The folders of the program, found by the rules of the organisation.

use crate::NAME;
use crate::engine::Places;
use colony_ui::paths;
use std::io;
use std::path::PathBuf;

/// Where the engine keeps the certificate and the known devices.
pub fn engine() -> io::Result<Places> {
    Ok(Places::inside(&paths::data_dir(NAME)?))
}

/// Where the running program can be reached: a folder that is empty again after
/// a restart when the system has one, else the data folder.
pub fn runtime_folder() -> io::Result<PathBuf> {
    match dirs::runtime_dir() {
        Some(folder) => Ok(folder),
        None => paths::data_dir(NAME),
    }
}
