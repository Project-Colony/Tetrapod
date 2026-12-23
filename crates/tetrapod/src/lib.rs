//! Tetrapod: files between the devices of a local network.
//!
//! [`engine`] does the work and knows nothing of the window. [`app`] is the
//! state of the window and what each action does, [`screens`] draws it with the
//! parts of [`ui`]. [`desktop`] is what happens outside of the window,
//! [`computer`] what the engine asks of the system, and
//! [`instance`] is how a later launch reaches the running program, and
//! [`terminal`] what a terminal can ask of it.

pub mod app;
pub mod cli;
pub mod computer;
pub mod desktop;
pub mod engine;
pub mod i18n;
pub mod instance;
pub mod logging;
pub mod places;
pub mod preferences;
mod screens;
pub mod terminal;
mod ui;
pub mod wording;

/// The program's name: a proper noun, the same in every language, and the
/// folder its files live in.
pub const NAME: &str = "Tetrapod";
