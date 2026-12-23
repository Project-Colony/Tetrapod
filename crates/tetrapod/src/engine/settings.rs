//! What the user chooses about transfers. Kept in the preferences file, beside
//! the look of the window.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// The port of LocalSend, where every device expects the others.
pub const USUAL_PORT: u16 = 53317;

const GIGABYTE: u64 = 1_000_000_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The name other devices see. `None`: the name of the computer.
    #[serde(deserialize_with = "lenient")]
    pub name: Option<String>,
    /// Where received files go. `None`: the download folder.
    #[serde(deserialize_with = "lenient")]
    pub folder: Option<PathBuf>,
    #[serde(deserialize_with = "lenient")]
    pub door: Door,
    /// Until then the door is open to everyone, whatever the line above says.
    /// A date, so that it closes after a restart too.
    #[serde(deserialize_with = "lenient")]
    pub open_until: Option<SystemTime>,
    /// The most a device can send without a question, in bytes, once it is
    /// accepted always.
    #[serde(deserialize_with = "lenient_limit")]
    pub limit: u64,
    /// The same for all that it sends in 24 hours.
    #[serde(deserialize_with = "lenient_day")]
    pub day_limit: u64,
    /// Where some kinds of files go, when they come without a folder.
    #[serde(deserialize_with = "lenient")]
    pub rules: Vec<Rule>,
    #[serde(deserialize_with = "lenient_port")]
    pub port: u16,
    /// Whether the last exchanges with each device are written down.
    #[serde(deserialize_with = "lenient_yes")]
    pub remembers: bool,
}

/// Who can ask to send something.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Door {
    #[default]
    Everyone,
    Known,
    Nobody,
}

/// Files with one of these extensions go to this folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// As they are typed: "cbz, .CBR".
    pub extensions: String,
    pub folder: PathBuf,
}

impl Rule {
    pub fn takes(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        let typed = self.extensions.to_lowercase();
        let mut extensions = typed
            .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';'))
            .map(|one| one.trim_start_matches(['*', '.']))
            .filter(|one| !one.is_empty());
        // A name that is only an extension is a hidden file.
        extensions.any(|one| {
            let stem = name
                .strip_suffix(one)
                .and_then(|stem| stem.strip_suffix('.'));
            stem.is_some_and(|stem| !stem.is_empty())
        })
    }
}

impl Settings {
    pub const DEFAULT_LIMIT: u64 = 5 * GIGABYTE;
    pub const DEFAULT_DAY_LIMIT: u64 = 20 * GIGABYTE;
    /// How long the door opens for everyone when it is asked for a moment.
    pub const MOMENT: Duration = Duration::from_secs(600);

    /// Who can ask `now`.
    pub fn door_at(&self, now: SystemTime) -> Door {
        match self.open_for(now) {
            Some(_) => Door::Everyone,
            None => self.door,
        }
    }

    /// How long the door stays open to everyone, when that ends by itself.
    pub fn open_for(&self, now: SystemTime) -> Option<Duration> {
        let left = self.open_until?.duration_since(now).ok()?;
        // Longer than it can be: the clock was set back.
        (!left.is_zero() && left <= Self::MOMENT).then_some(left)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            name: None,
            folder: None,
            door: Door::default(),
            open_until: None,
            limit: Self::DEFAULT_LIMIT,
            day_limit: Self::DEFAULT_DAY_LIMIT,
            rules: Vec::new(),
            port: USUAL_PORT,
            remembers: true,
        }
    }
}

/// A value this version cannot read falls back alone, instead of discarding the
/// whole file.
fn lenient<'de, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: DeserializeOwned + Default,
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

fn lenient_limit<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    Ok(lenient::<Option<u64>, D>(deserializer)?.unwrap_or(Settings::DEFAULT_LIMIT))
}

fn lenient_day<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    Ok(lenient::<Option<u64>, D>(deserializer)?.unwrap_or(Settings::DEFAULT_DAY_LIMIT))
}

fn lenient_yes<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(lenient::<Option<bool>, D>(deserializer)?.unwrap_or(true))
}

fn lenient_port<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u16, D::Error> {
    Ok(lenient::<Option<u16>, D>(deserializer)?.unwrap_or(USUAL_PORT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_value_does_not_open_the_door_wider_than_the_default() {
        let read = |json: &str| serde_json::from_str::<Settings>(json).unwrap();
        assert_eq!(read("{}"), Settings::default());
        assert_eq!(
            read(
                r#"{"door": "all", "limit": "5 GB", "port": 99999, "name": 3, "folder": [],
                "open_until": "always", "day_limit": -1, "remembers": "no", "rules": [{"folder": 3}]}"#
            ),
            Settings::default()
        );
        let kept = read(r#"{"door": "nobody", "limit": 10, "port": "x", "name": "Desk"}"#);
        assert_eq!((kept.door, kept.limit), (Door::Nobody, 10));
        assert_eq!(kept.name.as_deref(), Some("Desk"));
    }

    #[test]
    fn the_door_closes_by_itself() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let at = |seconds| start + Duration::from_secs(seconds);
        let settings = Settings {
            door: Door::Nobody,
            open_until: Some(start + Settings::MOMENT),
            ..Settings::default()
        };
        // Written and read again, as by a restart in between.
        let json = serde_json::to_string(&settings).unwrap();
        let settings: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(settings.door_at(start), Door::Everyone);
        assert_eq!(settings.door_at(at(599)), Door::Everyone);
        assert_eq!(settings.open_for(at(540)), Some(Duration::from_secs(60)));
        assert_eq!(settings.door_at(at(600)), Door::Nobody);
        assert_eq!(settings.door_at(at(700)), Door::Nobody);
        let before = start - Duration::from_secs(86_400);
        assert_eq!(
            settings.door_at(before),
            Door::Nobody,
            "the clock went back"
        );
    }

    #[test]
    fn a_rule_takes_the_extensions_that_were_typed() {
        let rule = |typed: &str| Rule {
            extensions: typed.to_string(),
            folder: "/books".into(),
        };
        let comics = rule("cbz, .CBR *.tar.gz");
        for name in ["one.cbz", "Two.CBZ", "three.cbr", "a.tar.gz"] {
            assert!(comics.takes(name), "{name}");
        }
        for name in ["cbz", ".cbz", "a.zip", "a.gz", "acbz"] {
            assert!(!comics.takes(name), "{name}");
        }
        for nothing in ["", " , ", ".", "*"] {
            assert!(!rule(nothing).takes("a.b"), "{nothing:?}");
        }
    }
}
