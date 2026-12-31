//! The folders that a program makes again when it needs them, and that weigh more
//! than the work beside them. They leave with the rest unless the user says no.

use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bulk {
    /// What cargo builds.
    Target,
    /// What npm downloads.
    NodeModules,
    /// The history of a repository. Nothing makes it again, but the other device
    /// seldom needs it, and another Tetrapod takes none.
    Git,
}

impl Bulk {
    pub const ALL: [Self; 3] = [Self::Target, Self::NodeModules, Self::Git];

    /// The name of its folder.
    pub fn name(self) -> &'static str {
        match self {
            Self::Target => "target",
            Self::NodeModules => "node_modules",
            Self::Git => ".git",
        }
    }

    /// Whether `name` in `folder` is one. Anything can be called "target": only
    /// the one of a Rust project is.
    pub fn of(folder: &Path, name: &OsStr) -> Option<Self> {
        let bulk = Self::ALL.into_iter().find(|bulk| name == bulk.name())?;
        let is_one = bulk != Self::Target || folder.join("Cargo.toml").is_file();
        is_one.then_some(bulk)
    }
}

/// How much of a folder is of one kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weight {
    pub bulk: Bulk,
    pub files: u64,
    pub bytes: u64,
}
