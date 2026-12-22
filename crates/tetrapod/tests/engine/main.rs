//! Two computers, or a computer and a phone, that exchange files over the
//! loopback.

mod desk;
mod finding;
#[cfg(target_os = "linux")]
mod official;
mod protections;
mod transfers;
