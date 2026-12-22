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
    let launch = match cli::read(std::env::args_os().skip(1)) {
        Ok(launch) => launch,
        Err(code) => return code,
    };

    // Before the log, which belongs to the program that runs.
    let claim = places::runtime_folder().and_then(|folder| instance::claim(&folder, &launch.order));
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

    match app::run(launch, orders) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("cannot open the window: {error}");
            ExitCode::FAILURE
        }
    }
}
