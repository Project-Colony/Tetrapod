//! Sentences made from the values of the engine.

use crate::engine::{Failure, MOST_FILES, RESERVE};
use crate::i18n::{Locale, locale, t, t_with};
use std::path::Path;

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
        Failure::TooManyFiles => t_with(
            "failure_too_many_files",
            &[("most", &number(MOST_FILES as u64))],
        ),
        Failure::ImpossibleSize => plain("failure_impossible_size"),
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
    let text = match locale() {
        Locale::Fr => text.replace('.', ","),
        Locale::En => text,
    };
    format!("{text}\u{a0}{unit}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::set_locale;

    /// One test, because the language belongs to the whole process.
    #[test]
    fn each_language_has_its_own_words() {
        let full = Failure::NoRoom {
            needed: 84_200_000,
            free: 2_140_000_000,
        };
        set_locale(Locale::Fr);
        assert_eq!(number(1_234_567), "1\u{a0}234\u{a0}567");
        assert_eq!(size(512), "512\u{a0}o");
        assert_eq!(size(999_999), "1,0\u{a0}Mo");
        assert!(
            explain(&full)
                .starts_with("Pas assez de place\u{a0}: 84\u{a0}Mo à recevoir, 2,1\u{a0}Go libres")
        );

        set_locale(Locale::En);
        assert_eq!(number(999), "999");
        assert_eq!(size(41_000_000_000), "41\u{a0}GB");
        assert!(explain(&Failure::TooManyFiles).contains("10,000 files"));
        assert!(explain(&full).contains("2.1\u{a0}GB free"));
    }
}
