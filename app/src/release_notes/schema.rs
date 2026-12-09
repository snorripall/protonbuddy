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
    New,
    Breaking,
}

impl CategoryKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Update => "Update",
            Self::BugFix => "Bug fix",
            Self::New => "New",
            Self::Breaking => "Breaking",
        }
    }

    pub const fn markdown_heading(self) -> &'static str {
        self.label()
    }

    /// Saturated pill fill that keeps white label text readable.
    pub const fn pill_fill_rgb(self) -> u32 {
        match self {
            // Brand fill green — deeper than neon `#00ff9d` so white text contrasts.
            Self::Update => 0x00ab67,
            Self::BugFix => 0xc43d5a,
            Self::New => 0x0099ad,
            Self::Breaking => 0xb37a00,
        }
    }

    /// Brighter timeline accent (dots + connectors).
    pub const fn accent_rgb(self) -> u32 {
        match self {
            Self::Update => 0x00ff9d,
            Self::BugFix => 0xff5c7a,
            Self::New => 0x00e5ff,
            Self::Breaking => 0xffb300,
        }
    }
}
