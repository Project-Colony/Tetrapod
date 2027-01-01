//! Sentences made from the values of the engine.

use crate::app::{Answer, Taken};
use crate::engine::memory::{Exchange, Outcome};
use crate::engine::state::{
    Because, Direction, Here, Offer, OfferedFile, OldFolder, Phase, Request, Secrets, Transfer,
};
use crate::engine::{Accept, Failure, MOST_FILES, RESERVE};
use crate::i18n::{Locale, locale, t, t_with};
use std::path::Path;
use std::time::{Duration, SystemTime};

/// What went wrong with a file, to read right after its name: "IMG_2044.jpg
/// a changé pendant l’envoi". The whole explanation when it has no such form.
pub fn after_name(failure: &Failure) -> String {
    match failure {
        Failure::Changed => t("after_name_changed").to_string(),
        Failure::Unreadable => t("after_name_unreadable").to_string(),
        Failure::Vanished => t("after_name_vanished").to_string(),
        other => explain(other),
    }
}

/// What went wrong and what to do about it.
pub fn explain(failure: &Failure) -> String {
    let shown = |path: &Path| path.display().to_string();
    let plain = |key| t(key).to_string();
    match failure {
        Failure::NotAnAddress => plain("failure_not_an_address"),
        Failure::Itself => plain("failure_itself"),
        Failure::Unreachable => plain("failure_unreachable"),
        Failure::SomeoneElse => plain("failure_someone_else"),
        Failure::NotEncrypted => plain("failure_not_encrypted"),
        Failure::Refused => plain("failure_refused"),
        Failure::Busy => plain("failure_busy"),
        Failure::Unclosed => plain("failure_unclosed"),
        Failure::WrongPin => plain("failure_wrong_pin"),
        Failure::Blocked => plain("failure_blocked"),
        Failure::NoAnswer => plain("failure_no_answer"),
        Failure::Unexpected { status } => {
            t_with("failure_unexpected", &[("status", &status.to_string())])
        }
        Failure::Cancelled => plain("failure_cancelled"),
        Failure::CancelledByPeer => plain("failure_cancelled_by_peer"),
        Failure::Cut => plain("failure_cut"),
        Failure::Silent => plain("failure_silent"),
        Failure::Closed => plain("failure_closed"),
        Failure::Vanished => plain("failure_vanished"),
        Failure::Unreadable => plain("failure_unreadable"),
        Failure::Changed => plain("failure_changed"),
        Failure::NotSaved => plain("failure_not_saved"),
        Failure::Damaged => plain("failure_damaged"),
        Failure::NothingToSend => plain("failure_nothing_to_send"),
        Failure::HasSecrets => plain("failure_has_secrets"),
        Failure::TooManyFiles => t_with(
            "failure_too_many_files",
            &[("most", &number(MOST_FILES as u64))],
        ),
        Failure::ImpossibleSize => plain("failure_impossible_size"),
        Failure::OnlyRepository => plain("failure_only_repository"),
        Failure::NoRoom { needed, free } => t_with(
            "failure_no_room",
            &[
                ("needed", &size(*needed)),
                ("free", &size(*free)),
                ("reserve", &size(RESERVE)),
            ],
        ),
        Failure::FolderMissing { path } => {
            t_with("failure_folder_missing", &[("path", &shown(path))])
        }
        Failure::CannotWrite { path, detail } => t_with(
            "failure_cannot_write",
            &[("path", &shown(path)), ("detail", detail)],
        ),
        Failure::IdentityDamaged { path } => {
            t_with("failure_identity_damaged", &[("path", &shown(path))])
        }
        Failure::KnownDamaged { path } => {
            t_with("failure_known_damaged", &[("path", &shown(path))])
        }
        Failure::ParcelDamaged { path } => {
            t_with("failure_parcel_damaged", &[("path", &shown(path))])
        }
        Failure::Storage { path, detail } => t_with(
            "failure_storage",
            &[("path", &shown(path)), ("detail", detail)],
        ),
    }
}

/// `2 104` in French, `2,104` in English.
pub fn number(value: u64) -> String {
    let digits = value.to_string();
    let separator = match locale() {
        Locale::Fr => '\u{a0}',
        Locale::En => ',',
    };
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(separator);
        }
        text.push(digit);
    }
    text
}

/// A size with the units a file manager shows, in thousands.
pub fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = "";
    for name in t("size_units").split(' ') {
        unit = name;
        // What would be written "1000" goes to the next unit.
        if value < 999.5 {
            break;
        }
        value /= 1000.0;
    }
    let decimals = usize::from(value < 9.95 && bytes >= 1000);
    let text = format!("{value:.decimals$}");
    let text = text.strip_suffix(".0").unwrap_or(&text);
    let text = match locale() {
        Locale::Fr => text.replace('.', ","),
        Locale::En => text.to_string(),
    };
    format!("{text}\u{a0}{unit}")
}

/// One of two sentences, for one thing or for several. French counts zero as
/// one.
fn counted(one: &str, many: &str, count: u64) -> String {
    let is_one = count == 1 || (count == 0 && locale() == Locale::Fr);
    let key = if is_one { one } else { many };
    t_with(key, &[("count", &number(count))])
}

pub fn files(count: u64) -> String {
    counted("files_one", "files_many", count)
}

pub fn files_sent(count: u64) -> String {
    counted("files_sent_one", "files_sent_many", count)
}

/// "photo.jpg: the file is no longer there."
pub fn about(name: &str, text: &str) -> String {
    t_with("about", &[("name", name), ("text", text)])
}

/// What a list that was cut leaves out.
pub fn others(count: u64) -> String {
    counted("others_one", "others_many", count)
}

pub fn files_parked(count: u64) -> String {
    t_with("files_parked", &[("count", &number(count))])
}

pub fn parcels_waiting(count: u64) -> String {
    counted("parcels_waiting_one", "parcels_waiting_many", count)
}

pub fn picked(count: u64) -> String {
    counted("picked_one", "picked_many", count)
}

pub fn retry(count: u64) -> String {
    counted("retry_one", "retry_many", count)
}

pub fn wrong_pin(left: u8) -> String {
    counted("pin_wrong_one", "pin_wrong_many", u64::from(left))
}

/// What quitting would lose: texts, and files that could not be written down,
/// with the names of the devices they wait for.
pub fn lost_texts(names: &[String], count: usize) -> String {
    let key = if count == 1 {
        "quit_text"
    } else {
        "quit_texts"
    };
    t_with(key, &[("names", &some_of(names))])
}

pub fn forget_waiting(count: u64) -> String {
    counted("forget_waiting_one", "forget_waiting_many", count)
}

/// How long a parcel still waits before the user is asked.
pub fn kept_for(left: Duration) -> String {
    let days = left.as_secs().div_ceil(86_400);
    counted("kept_one", "kept_many", days)
}

/// "5 fichiers sur 12".
pub fn arrived(done: u64, total: u64) -> String {
    let total = number(total);
    let count = number(done);
    let is_one = done == 1 || (done == 0 && locale() == Locale::Fr);
    let key = if is_one {
        "arrived_one"
    } else {
        "arrived_many"
    };
    t_with(key, &[("done", &count), ("total", &total)])
}

/// The first names of a list, and how many others there are.
pub fn some_of(names: &[String]) -> String {
    const MOST: usize = 3;
    let shown = names.iter().take(MOST).cloned().collect::<Vec<_>>();
    let shown = shown.join(", ");
    match names.len().saturating_sub(MOST) as u64 {
        0 => shown,
        rest => format!("{shown} {}", others(rest)),
    }
}

/// "Il en reste 7 à refaire".
pub fn left_to_redo(count: u64) -> String {
    counted("left_to_redo_one", "left_to_redo_many", count)
}

/// "gardé 7 jours", for a parcel that waits.
pub fn kept_short(left: Duration) -> String {
    let days = left.as_secs().div_ceil(86_400);
    counted("kept_short_one", "kept_short_many", days)
}

pub fn left_there(count: u64) -> String {
    counted("left_there_one", "left_there_many", count)
}

pub fn devices(count: u64) -> String {
    counted("devices_one", "devices_many", count)
}

pub fn addresses(count: u64) -> String {
    counted("addresses_one", "addresses_many", count)
}

/// The last part of a path. A whole disk has none.
pub fn file_name(path: &Path) -> String {
    let name = path.file_name();
    name.map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// How many files and folders joined the parcel while it was out of sight.
pub fn added(count: u64) -> String {
    counted("added_one", "added_many", count)
}

/// How many of a list are not files of this computer.
pub fn not_here(count: u64) -> String {
    counted("not_here_one", "not_here_many", count)
}

pub fn secrets_count(count: u64) -> String {
    counted("secrets_one", "secrets_many", count)
}

/// The names of the first keys and passwords, and how many others there are.
pub fn secrets(secrets: &Secrets) -> String {
    const MOST: usize = 3;
    let names = secrets.names.iter().take(MOST);
    let names = names.map(|name| name.rsplit('/').next().unwrap_or(name));
    let names = names.collect::<Vec<_>>().join(", ");
    match secrets.count.saturating_sub(MOST as u64) {
        0 => names,
        rest => format!("{names} {}", others(rest)),
    }
}

/// What an exchange was about: "Vacances", or "12 fichiers".
pub fn exchanged(exchange: &Exchange) -> String {
    let is_one = exchange.paths.len() == 1 && !exchange.is_cut_short;
    if let Some(only) = exchange.paths.first().filter(|_| is_one) {
        return file_name(&only.0);
    }
    if exchange.files.total <= 1 {
        return file_name(Path::new(&exchange.title));
    }
    files(exchange.files.total)
}

/// How it ended, with the size of what went over: "envoyé, 64 Mo".
pub fn outcome(exchange: &Exchange) -> String {
    let is_sent = exchange.direction == Direction::Sending;
    let key = match exchange.outcome {
        Outcome::Whole if is_sent => "caption_sent",
        Outcome::Whole => "caption_received",
        Outcome::Partly => {
            let count = exchange.files;
            return arrived(count.done, count.total);
        }
        Outcome::NotNeeded => "caption_nothing",
        Outcome::Refused => "caption_refused",
        Outcome::Cancelled => "outcome_cancelled",
        Outcome::CancelledThere => "outcome_cancelled_there",
        Outcome::Failed if is_sent => "caption_not_sent",
        Outcome::Failed => "caption_not_received",
    };
    if exchange.outcome != Outcome::Whole {
        return t(key).to_string();
    }
    format!("{}, {}", t(key), size(exchange.bytes))
}

pub fn missing(count: u64) -> String {
    counted("missing_one", "missing_many", count)
}

pub fn left_out(count: u64) -> String {
    counted("left_out_one", "left_out_many", count)
}

/// What is offered and how much of it there is: "photos.zip" and "84 Mo", or
/// "Camera" and "312 fichiers, 967 Mo".
pub fn offer(taken: &Taken<'_>) -> (String, String) {
    let files = taken.files.as_slice();
    let what = cargo(files);
    let size = size(taken.bytes);
    let count = self::files(files.len() as u64);
    if files.len() < 2 || what == count {
        return (what, size);
    }
    let size = t_with("parcel_total", &[("files", &count), ("size", &size)]);
    (what, size)
}

/// What is offered: the name of the only file or of the folder that holds
/// everything, else how many files.
fn cargo(offered: &[&OfferedFile]) -> String {
    match offered {
        [only] => only.name.clone(),
        [first, others @ ..] => {
            let top = first.name.split_once('/').map(|(top, _)| top);
            let same = |file: &&OfferedFile| file.name.split_once('/').map(|(top, _)| top) == top;
            match top {
                Some(top) if others.iter().all(same) => top.to_string(),
                _ => files(offered.len() as u64),
            }
        }
        [] => files(0),
    }
}

/// What a request is about, for someone who missed it.
pub fn asked(request: &Request) -> String {
    match &request.offer {
        Offer::Text(_) => t("text_title").to_string(),
        Offer::Files { files, .. } => {
            let (what, size) = offer(&Answer::default().taken(files));
            t_with("parcel_total", &[("files", &what), ("size", &size)])
        }
    }
}

/// The folders that the files go to, by their last names.
pub fn destination(taken: &Taken<'_>, folder: &Path, old: &[OldFolder], completes: bool) -> String {
    let mut names: Vec<String> = Vec::new();
    for file in &taken.files {
        let top = file.name.split_once('/').map(|(top, _)| top);
        let old = old.iter().find(|old| Some(old.sent.as_str()) == top);
        let name = match (&file.elsewhere, old) {
            (Some(elsewhere), _) => folder_name(elsewhere),
            (None, Some(old)) if completes => old.name.clone(),
            (None, Some(old)) => old.new.clone(),
            (None, None) => folder_name(folder),
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if names.is_empty() {
        return folder_name(folder);
    }
    some_of(&names)
}

/// How many of the files are here from an earlier transfer.
pub fn already(files: &[OfferedFile]) -> Option<String> {
    let here = files.iter().filter(|file| file.here == Here::Already);
    let count = here.count() as u64;
    (count > 0).then(|| counted("already_one", "already_many", count))
}

/// The same once the transfer has begun.
pub fn known_left(count: u64) -> String {
    counted("known_left_one", "known_left_many", count)
}

/// How many of them never come in.
pub fn refused_files(files: &[OfferedFile]) -> Option<String> {
    let refused = files.iter().filter(|file| file.here == Here::Refused);
    refused_count(refused.count() as u64)
}

pub fn refused_count(count: u64) -> Option<String> {
    (count > 0).then(|| counted("repository_one", "repository_many", count))
}

/// What a transfer left out on this side, on a line each. Nobody may have been
/// asked about it.
pub fn left_here(transfer: &Transfer) -> String {
    let known = (transfer.known > 0).then(|| known_left(transfer.known));
    let left = [known, refused_count(transfer.refused)];
    let left: Vec<String> = left.into_iter().flatten().collect();
    left.join("\n")
}

/// The folder that holds all of these files, when there is one.
pub fn top_of(files: &[OfferedFile]) -> Option<&str> {
    let (top, _) = files.first()?.name.split_once('/')?;
    let is_in = |file: &OfferedFile| file.name.split_once('/').is_some_and(|(one, _)| one == top);
    files.iter().all(is_in).then_some(top)
}

/// Where the files of a transfer are: the folder that came, when it is all that
/// came, else the folders they were put in.
pub fn landed(transfer: &Transfer, folder: &Path) -> String {
    if let [one] = transfer.received.as_slice()
        && transfer.files.total > 1
    {
        return folder_name(one);
    }
    let mut names: Vec<String> = Vec::new();
    for path in &transfer.received {
        let name = folder_name(path.parent().unwrap_or(folder));
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if names.is_empty() {
        return folder_name(folder);
    }
    some_of(&names)
}

pub fn characters(count: u64) -> String {
    counted("characters_one", "characters_many", count)
}

/// How long the user still has to answer. In steps of ten seconds, so that it
/// does not run under the eyes.
pub fn ends_in(until: SystemTime, now: Option<SystemTime>) -> Option<String> {
    let left = until.duration_since(now?).unwrap_or_default();
    let left = (left.as_secs_f32().ceil() as u64)
        .next_multiple_of(10)
        .max(10);
    let (minutes, seconds) = (left / 60, left % 60);
    let seconds = t_with("seconds", &[("count", &seconds.to_string())]);
    let time = match minutes {
        0 => seconds,
        minutes => {
            let minutes = t_with("minutes", &[("count", &minutes.to_string())]);
            if left.is_multiple_of(60) {
                minutes
            } else {
                format!("{minutes} {seconds}")
            }
        }
    };
    Some(t_with("ends_in", &[("time", &time)]))
}

/// The names of the files that deserve a second look.
pub fn odd(files: &[OfferedFile]) -> Option<String> {
    let odd = files.iter().filter(|file| file.here != Here::Refused);
    let odd: Vec<String> = odd
        .filter(|file| file.odd.is_some())
        .map(|file| file.name.clone())
        .collect();
    let names = [("names", &*some_of(&odd))];
    (!odd.is_empty()).then(|| t_with("odd_names", &names))
}

/// Why a device that comes in without a question is asked about.
pub fn because(why: Because) -> String {
    t(match why {
        Because::Large => "because_large",
        Because::Day => "because_day",
    })
    .to_string()
}

pub fn nothing_new(name: &str, count: u64) -> String {
    let files = files(count);
    let key = if count == 1 {
        "nothing_new_one"
    } else {
        "nothing_new_many"
    };
    t_with(key, &[("name", name), ("files", &files)])
}

pub fn copy_paths(count: usize) -> String {
    t(if count == 1 {
        "copy_path"
    } else {
        "copy_paths"
    })
    .to_string()
}

pub fn take(count: u64) -> String {
    counted("take_one", "take_many", count)
}

/// How long a device still comes in without a question.
pub fn trusted_for(accept: Accept, now: Option<SystemTime>) -> Option<String> {
    let Accept::Until(end) = accept else {
        return None;
    };
    let left = end.duration_since(now?).ok()?;
    Some(t_with("trust_left", &[("time", &lasting(left))]))
}

/// What a transfer holds, in a few words. When it is over, only what went
/// through counts.
pub fn what(transfer: &Transfer) -> String {
    let all = files(transfer.files.total);
    if transfer.text.is_some() {
        t("a_text").to_string()
    } else if transfer.files.total <= 1 && !transfer.title.is_empty() {
        transfer.title.clone()
    } else if part(transfer).is_some() {
        let done = number(transfer.files.done);
        t_with("files_part", &[("done", &done), ("files", &all)])
    } else {
        all
    }
}

/// "310 sur 312", when it is over and a part did not go through.
pub fn part(transfer: &Transfer) -> Option<String> {
    let is_part = transfer.phase == Phase::Done && !transfer.is_whole();
    is_part.then(|| {
        let done = number(transfer.files.done);
        let total = number(transfer.files.total);
        t_with("bytes_of", &[("done", &done), ("total", &total)])
    })
}

/// The last part of a folder, which is enough to know it.
pub fn folder_name(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Never 100 before the end.
pub fn percent(part: f32) -> String {
    let percent = (part * 100.0).floor().clamp(0.0, 100.0) as u64;
    t_with("percent", &[("value", &percent.to_string())])
}

pub fn speed(bytes_per_second: u64) -> String {
    t_with("speed", &[("size", &size(bytes_per_second))])
}

/// How long something takes, in its largest unit.
pub fn lasting(time: Duration) -> String {
    let seconds = time.as_secs();
    let (key, value) = match seconds {
        0..60 => ("seconds", seconds),
        60..3_600 => ("minutes", seconds.div_ceil(60)),
        3_600..86_400 => ("hours", seconds / 3_600),
        _ => ("days", seconds / 86_400),
    };
    t_with(key, &[("count", &value.to_string())])
}

/// When something was seen, from how long ago.
pub fn ago(time: Duration) -> String {
    if time < Duration::from_secs(60) {
        t("just_now").to_string()
    } else {
        t_with("ago", &[("time", &lasting(time))])
    }
}

/// The same from a date. The clock of the computer can have been set back.
pub fn since(now: Option<SystemTime>, when: SystemTime) -> String {
    let age = now.and_then(|now| now.duration_since(when).ok());
    ago(age.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::set_locale;

    /// A failure read after the name of its file does not start again with
    /// "the file".
    #[test]
    fn a_failure_after_a_name_goes_on_from_it() {
        crate::app::demo::with_globals(|| {
            for (locale, changed) in [
                (Locale::Fr, "a changé pendant l’envoi"),
                (Locale::En, "changed while it was sent"),
            ] {
                set_locale(locale);
                assert_eq!(after_name(&Failure::Changed), changed);
                for failure in [Failure::Changed, Failure::Unreadable, Failure::Vanished] {
                    let told = after_name(&failure);
                    assert!(
                        told.chars().next().is_some_and(char::is_lowercase),
                        "{told}"
                    );
                }
                assert_eq!(after_name(&Failure::Refused), explain(&Failure::Refused));
            }
            set_locale(Locale::Fr);
        });
    }

    #[test]
    fn each_language_has_its_own_words() {
        crate::app::demo::with_globals(check);
    }

    fn check() {
        let full = Failure::NoRoom {
            needed: 84_200_000,
            free: 2_140_000_000,
        };
        set_locale(Locale::Fr);
        assert_eq!(number(1_234_567), "1\u{a0}234\u{a0}567");
        assert_eq!(size(512), "512\u{a0}o");
        assert_eq!(size(999_999), "1\u{a0}Mo");
        assert!(
            explain(&full)
                .starts_with("Pas assez de place\u{a0}: 84\u{a0}Mo à recevoir, 2,1\u{a0}Go libres")
        );

        set_locale(Locale::En);
        assert_eq!(number(999), "999");
        assert_eq!(size(41_000_000_000), "41\u{a0}GB");
        assert!(explain(&Failure::TooManyFiles).contains("10,000 files"));
        assert!(explain(&full).contains("2.1\u{a0}GB free"));
        assert_eq!((files(0), files(1)), ("0 files".into(), "1 file".into()));
        assert_eq!(lasting(Duration::from_secs(61)), "2 min");
        assert_eq!(ago(Duration::from_secs(7_300)), "2 h ago");
        assert_eq!(percent(0.999), "99%");
        assert_eq!(characters(1), "1 character");
        let now = SystemTime::now();
        let ends = |seconds| ends_in(now + Duration::from_secs(seconds), Some(now));
        let soon = "No answer: refused in 50 s";
        assert_eq!(
            (ends(50).as_deref(), ends(41).as_deref()),
            (Some(soon), Some(soon))
        );
        assert_eq!(
            ends(155).as_deref(),
            Some("No answer: refused in 2 min 40 s")
        );
        assert_eq!(ends(180).as_deref(), Some("No answer: refused in 3 min"));

        let offered = |names: &[&str]| {
            let file = |name: &&str| OfferedFile {
                name: name.to_string(),
                bytes: 1,
                here: Here::New,
                odd: None,
                elsewhere: None,
            };
            let files: Vec<_> = names.iter().map(file).collect();
            cargo(&files.iter().collect::<Vec<_>>())
        };
        assert_eq!(offered(&["photos.zip"]), "photos.zip");
        assert_eq!(offered(&["Camera/1.jpg", "Camera/b/2.jpg"]), "Camera");
        assert_eq!(offered(&["Camera/1.jpg", "2.jpg"]), "2 files");
        assert_eq!(offered(&["1.jpg", "2.jpg"]), "2 files");
        set_locale(Locale::Fr);
        assert_eq!(files(0), "0 fichier");
        assert_eq!(speed(9_000_000), "9\u{a0}Mo/s");
        assert_eq!(speed(2_140_000), "2,1\u{a0}Mo/s");
        set_locale(Locale::En);
    }
}
