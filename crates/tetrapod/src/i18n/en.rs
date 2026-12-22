//! English, the canonical strings. A new key starts here, then goes to fr.rs.

pub(super) const STRINGS: &[(&str, &str)] = &[
    // Command line
    (
        "usage",
        "Usage: {bin} [OPTION]\n       {bin} send FILE...\n       {bin} show\n\n\
         With no argument, {name} opens its window. With send, the files and\n\
         folders are ready in the window: choose a device there. When {name}\n\
         already runs, send and show bring its window forward.\n\n\
         Options:\n\
         \x20     --background  Start without a window, to receive files\n\
         \x20 -h, --help        Print this help and exit\n\
         \x20 -V, --version     Print the version and exit",
    ),
    ("unknown_argument", "Unknown argument: {arg}"),
    ("send_no_file", "send needs at least one file or folder."),
    ("send_cannot_read", "Cannot read {file}: {error}"),
    (
        "instance_no_answer",
        "Tetrapod is running but does not answer. Close it, then try again.",
    ),
    // Sidebar
    ("nav_sections", "Sections"),
    ("nav_home", "Home"),
    (
        "nav_hint",
        "Click {name} to open Preferences, Esc to close it",
    ),
    // Home
    ("home_empty", "Nothing here yet."),
    (
        "home_empty_desc",
        "For now, this window only lists the devices around it.",
    ),
    // The engine, and what can go wrong
    ("engine_failed", "Nothing can be sent or received: {error}"),
    ("size_units", "B kB MB GB TB"),
    ("device_here", "{name} ({code}) is here"),
    ("device_away", "{name} ({code}) is away"),
    (
        "failure_not_an_address",
        "This is not an address. Type one such as 192.168.1.24, or #24 for the end of yours.",
    ),
    (
        "failure_itself",
        "This is the address of this computer. Type the one the other device shows.",
    ),
    (
        "failure_unreachable",
        "The device does not answer. Open LocalSend or Tetrapod on it, on the same network.",
    ),
    (
        "failure_someone_else",
        "Another device answers at this address. Nothing was sent. Search again to find the right one.",
    ),
    (
        "failure_not_encrypted",
        "Encryption is off on this device. Turn it on in the network settings of LocalSend.",
    ),
    ("failure_refused", "The other device refused."),
    (
        "failure_busy",
        "The other device is busy with another transfer. Try again when it is over.",
    ),
    (
        "failure_blocked",
        "Too many wrong PINs. Restart the app on the other device, then try again.",
    ),
    (
        "failure_no_answer",
        "Nobody answered on the other device. Send again when someone is in front of it.",
    ),
    (
        "failure_unexpected",
        "The other device gave an answer that Tetrapod does not understand (code {status}). Update the app there.",
    ),
    ("failure_cancelled", "Cancelled."),
    (
        "failure_cancelled_by_peer",
        "Cancelled on the other device.",
    ),
    (
        "failure_cut",
        "The connection was cut. Check the Wi-Fi of both devices, then send again.",
    ),
    (
        "failure_silent",
        "Nothing has arrived for a minute, so the transfer was stopped. Keep the app open on the other device and send again.",
    ),
    ("failure_closed", "Tetrapod was closed during the transfer."),
    ("failure_vanished", "The file is no longer there."),
    (
        "failure_unreadable",
        "The file cannot be read. Check its permissions.",
    ),
    (
        "failure_changed",
        "The file changed while it was being sent. Send it again.",
    ),
    (
        "failure_not_saved",
        "The other device could not save the file. Check its free space.",
    ),
    (
        "failure_damaged",
        "What arrived is not what was announced, so the file was not kept. Send it again.",
    ),
    (
        "failure_nothing_to_send",
        "There is no file in what you chose.",
    ),
    (
        "failure_too_many_files",
        "A transfer of more than {most} files was refused. Ask for a zip, or for several transfers.",
    ),
    (
        "failure_impossible_size",
        "A transfer was refused because its announced size is impossible.",
    ),
    (
        "failure_no_room",
        "Not enough room: {needed} to receive, {free} free, and {reserve} must stay free. Choose another folder or make room.",
    ),
    (
        "failure_folder_missing",
        "The folder {path} is not there. Plug in its disk or choose another folder.",
    ),
    (
        "failure_cannot_write",
        "Cannot write in {path}: {detail}. Choose another folder.",
    ),
    (
        "failure_identity_damaged",
        "The certificate of this computer cannot be read, in {path}. Put a copy of the file back, or make a new certificate: your devices will then see this computer as a new one.",
    ),
    (
        "failure_known_damaged",
        "The list of known devices cannot be read. It was kept as {path}, and a new one starts empty: accept your devices again.",
    ),
    (
        "failure_storage",
        "Cannot write {path}: {detail}. Check the free space and the permissions.",
    ),
    // Preferences, beyond the shared Colony labels
    ("preferences_section_language", "Language"),
    (
        "preferences_language_desc",
        "The language of the interface. A change applies at once.",
    ),
    ("preferences_language", "Interface language"),
    (
        "preferences_language_auto_desc",
        "Automatic follows the language of your system.",
    ),
    ("preferences_language_auto", "Automatic"),
    ("preferences_language_en", "English"),
    ("preferences_language_fr", "Français"),
    (
        "preferences_about_desc",
        "Files between the devices of your network, with the LocalSend protocol.",
    ),
    ("preferences_about_version", "Version {version}"),
    ("preferences_about_license", "License: GPL-3.0-or-later"),
    ("preferences_about_source", "Source code: {url}"),
    ("preferences_about_file", "Preferences file: {path}"),
    ("preferences_about_log", "Log file: {path}"),
    (
        "preferences_about_no_folder",
        "none, this system has no folder for it",
    ),
    (
        "preferences_save_failed",
        "Cannot save preferences: {error}",
    ),
    (
        "preferences_load_failed",
        "Cannot read the saved preferences, so the defaults are in use: {error}",
    ),
];
