//! What the user chose in Preferences, and where it is kept. The page is in
//! `screens::preferences`.

use crate::NAME;
use crate::engine::Settings;
use crate::i18n::{self, Locale};
use colony_ui::paths;
use colony_ui::preferences::StandardPreferences;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The theme of a new installation: Kaya, violet light in the dark.
const THEME: (&str, &str) = ("stellar_blade", "kaya");

/// Everything Preferences can change. The Colony keys sit at the top level of
/// the file, under the names every Colony program writes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Prefs {
    #[serde(flatten)]
    pub standard: StandardPreferences,
    #[serde(default, deserialize_with = "lenient")]
    pub language: Language,
    /// Whether closing the window leaves the program running, to receive.
    #[serde(default, deserialize_with = "lenient")]
    pub on_close: OnClose,
    /// What the engine does with the network and the files.
    #[serde(default)]
    pub transfers: Settings,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            standard: StandardPreferences {
                selected_theme: THEME.0.to_string(),
                selected_variant: THEME.1.to_string(),
                ..StandardPreferences::default()
            },
            language: Language::default(),
            on_close: OnClose::default(),
            transfers: Settings::default(),
        }
    }
}

impl Prefs {
    /// Puts every preference into effect: theme, accent, both text sizes,
    /// fonts, motion, then the language.
    pub fn apply(&self) {
        self.standard.apply();
        i18n::set_locale(self.language.locale());
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// The system's language, read at each launch.
    #[default]
    Auto,
    En,
    Fr,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnClose {
    #[default]
    Stay,
    Quit,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::Auto, Self::En, Self::Fr];

    pub fn locale(self) -> Locale {
        match self {
            Self::Auto => i18n::system_locale(),
            Self::En => Locale::En,
            Self::Fr => Locale::Fr,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Auto => "preferences_language_auto",
            Self::En => "preferences_language_en",
            Self::Fr => "preferences_language_fr",
        }
    }
}

/// A value this build does not know, or of the wrong type, falls back alone
/// instead of discarding the whole file, as the Colony keys next to it do.
fn lenient<'de, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: DeserializeOwned + Default,
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// `<config>/Colony/<Program>/preferences/preferences.json`, found without
/// creating anything. `None` on a system with no configuration folder.
pub fn file_path() -> Option<PathBuf> {
    paths::locate::config_dir(NAME)
        .ok()
        .map(|dir| dir.join("preferences").join("preferences.json"))
}

/// The preferences saved at `path`. A missing file is the defaults. A file
/// that cannot be read or parsed is an error for the caller to report; the
/// file itself is left alone until the user changes something.
pub fn load(path: &Path) -> Result<Prefs, String> {
    match fs::read_to_string(path) {
        Ok(json) => serde_json::from_str(&json).map_err(|error| error.to_string()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Prefs::default()),
        Err(error) => Err(error.to_string()),
    }
}

/// Saves `prefs` to `path` without ever leaving a truncated file: the JSON
/// goes to a temporary file in the same folder, reaches the disk, then
/// replaces the old file in one rename.
pub fn save(path: &Path, prefs: &Prefs) -> io::Result<()> {
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    fs::create_dir_all(folder)?;

    let temporary = path.with_extension("json.tmp");
    let written = (|| {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(&serde_json::to_vec_pretty(prefs)?)?;
        file.sync_all()
    })()
    .and_then(|()| fs::rename(&temporary, path));

    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logging;
    use colony_ui::{FontSize, TextSize};

    /// A temporary folder, removed when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new(test: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "{}-{test}-{}",
                env!("CARGO_PKG_NAME"),
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn custom() -> Prefs {
        let mut prefs = Prefs {
            language: Language::Fr,
            ..Prefs::default()
        };
        prefs.standard.selected_theme = "nord".to_string();
        prefs.standard.selected_variant = "dark".to_string();
        prefs.standard.selected_accent = Some("violet".to_string());
        prefs.standard.font_size = FontSize::Large;
        prefs.standard.text_size_a11y = TextSize::XLarge;
        prefs.standard.dyslexia_font = true;
        prefs.transfers.limit = 1_000;
        prefs.transfers.name = Some("Desk".to_string());
        prefs
    }

    #[test]
    fn preferences_round_trip_and_leave_no_temporary_file() {
        let folder = Folder::new("prefs-round-trip");
        let path = folder.0.join("preferences").join("preferences.json");

        assert_eq!(load(&path), Ok(Prefs::default()), "no file is the defaults");
        save(&path, &Prefs::default()).unwrap();
        save(&path, &custom()).unwrap();

        assert_eq!(load(&path), Ok(custom()));
        let files: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(files, ["preferences.json"]);
    }

    #[test]
    fn a_corrupt_file_is_an_error_and_is_kept() {
        let folder = Folder::new("prefs-corrupt");
        let path = folder.0.join("preferences.json");
        fs::write(&path, "{ not json").unwrap();

        assert!(load(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");
    }

    #[test]
    fn a_bad_value_falls_back_and_keeps_the_rest() {
        let folder = Folder::new("prefs-lenient");
        let path = folder.0.join("preferences.json");
        fs::write(
            &path,
            r#"{"language": 42, "on_close": "maybe", "selected_theme": "nord", "font_size": "huge", "unknown": true}"#,
        )
        .unwrap();

        let prefs = load(&path).unwrap();

        assert_eq!(
            (prefs.language, prefs.on_close),
            (Language::Auto, OnClose::Stay)
        );
        assert_eq!(prefs.standard.selected_theme, "nord");
        assert_eq!(prefs.standard.font_size, FontSize::Default);
    }

    #[test]
    fn files_sit_in_the_colony_layout() {
        let program = Path::new("Colony").join(NAME);
        let log = concat!(env!("CARGO_PKG_NAME"), ".log");

        assert!(
            file_path()
                .unwrap()
                .ends_with(program.join("preferences").join("preferences.json"))
        );
        assert!(logging::file_path().unwrap().ends_with(program.join(log)));
    }
}
