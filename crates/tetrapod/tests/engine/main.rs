//! Two computers, or a computer and a phone, that exchange files over the
//! loopback.

mod desk;
mod finding;
mod going_on;
mod looks;
#[cfg(target_os = "linux")]
mod official;
mod outbox;
#[cfg(target_os = "linux")]
mod program;
mod protections;
mod receiving;
mod strangers;
mod transfers;
