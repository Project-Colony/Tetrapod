//! What the user chooses about transfers. Kept in the preferences file, beside
//! the look of the window.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use std::path::PathBuf;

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
    /// The most a device can send without a question, in bytes, once it is
    /// accepted always.
    #[serde(deserialize_with = "lenient_limit")]
    pub limit: u64,
    #[serde(deserialize_with = "lenient_port")]
    pub port: u16,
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

impl Settings {
    pub const DEFAULT_LIMIT: u64 = 5 * GIGABYTE;
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            name: None,
            folder: None,
            door: Door::default(),
            limit: Self::DEFAULT_LIMIT,
            port: USUAL_PORT,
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
            read(r#"{"door": "all", "limit": "5 GB", "port": 99999, "name": 3, "folder": []}"#),
            Settings::default()
        );
        let kept = read(r#"{"door": "nobody", "limit": 10, "port": "x", "name": "Desk"}"#);
        assert_eq!((kept.door, kept.limit), (Door::Nobody, 10));
        assert_eq!(kept.name.as_deref(), Some("Desk"));
    }
}
