#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::process::ExitCode;
use tetrapod::i18n::{self, t};
use tetrapod::instance::{self, Claim};
use tetrapod::{app, cli, logging, places};

fn main() -> ExitCode {
    // The system's language until the preferences are read: --help uses it.
    i18n::set_locale(i18n::system_locale());

    // Before the log, the preferences and the window, so --version and --help
    // work without a display and leave nothing on the disk.
    let order = match cli::read(std::env::args_os().skip(1)) {
        Ok(order) => order,
        Err(code) => return code,
    };

    without_opengl();

    // Before the log, which belongs to the program that runs.
    let claim = places::runtime_folder().and_then(|folder| instance::claim(&folder, &order));
    let orders = match claim {
        Ok(Claim::First(orders)) => orders,
        Ok(Claim::Handed) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{} ({error})", t("instance_no_answer"));
            return ExitCode::FAILURE;
        }
    };

    logging::init();
    tracing::info!("{}", cli::VERSION_LINE);

    // iced panics without one. The desktop can start its programs a little
    // before it accepts windows.
    if !has_display() {
        tracing::error!("no display");
        eprintln!("{}", t("no_display"));
        return ExitCode::FAILURE;
    }
    match app::run(order, orders) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("cannot open the window: {error}");
            ExitCode::FAILURE
        }
    }
}

fn has_display() -> bool {
    let is_set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    cfg!(not(target_os = "linux"))
        || ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"]
            .into_iter()
            .any(is_set)
}

/// Through OpenGL, iced shows only the last shape of a layer: most of the radar
/// would be missing. A computer without Vulkan gets iced's software renderer.
fn without_opengl() {
    const CHOICE: &str = "WGPU_BACKEND";
    if std::env::var_os(CHOICE).is_none() {
        // SAFETY: called at the start of main, before any other thread.
        unsafe { std::env::set_var(CHOICE, "vulkan,metal,dx12") };
    }
}
