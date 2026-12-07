use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

/// Root catalog bundled with the app (and optionally overridden on disk).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseCatalog {
    pub schema_version: u32,
    #[serde(default)]
    pub feedback_url: Option<String>,
    #[serde(default)]
    pub feedback_label: Option<String>,
    pub releases: Vec<ReleaseEntry>,
}

/// One published version and its categorized notes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseEntry {
    pub version: String,
    /// ISO date `YYYY-MM-DD` (UTC calendar day of the GitHub release).
    pub date: String,
    #[serde(default)]
    pub categories: Vec<NoteCategory>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NoteCategory {
    pub kind: CategoryKind,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CategoryKind {
    Update,
    BugFix,
}

impl CategoryKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Update => "Update",
            Self::BugFix => "Bug fix",
        }
    }

    pub const fn markdown_heading(self) -> &'static str {
        self.label()
    }
}
