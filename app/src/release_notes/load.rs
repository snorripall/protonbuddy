use super::schema::{ReleaseCatalog, SCHEMA_VERSION};
use crate::logging;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tracing::{debug, warn};

const BUNDLED: &str = include_str!("../../data/release_notes.json");

static CATALOG: OnceLock<ReleaseCatalog> = OnceLock::new();

/// `$XDG_DATA_HOME/protonbuddy/release_notes.json` — optional full replacement.
pub fn override_path() -> PathBuf {
    logging::data_dir().join("release_notes.json")
}

/// Parse the embedded catalog shipped with the desktop binary.
pub fn bundled_catalog() -> Result<ReleaseCatalog, String> {
    parse_catalog(BUNDLED)
}

/// Prefer the XDG override when present and valid; otherwise use the bundled pack.
pub fn load_catalog() -> ReleaseCatalog {
    CATALOG
        .get_or_init(|| {
            let path = override_path();
            if path.is_file() {
                match std::fs::read_to_string(&path) {
                    Ok(text) => match parse_catalog(&text) {
                        Ok(catalog) => {
                            debug!(
                                path = %path.display(),
                                releases = catalog.releases.len(),
                                "Loaded release notes override"
                            );
                            return catalog;
                        }
                        Err(err) => warn!(
                            path = %path.display(),
                            error = %err,
                            "Ignoring invalid release_notes.json override; using bundled catalog"
                        ),
                    },
                    Err(err) => warn!(
                        path = %path.display(),
                        error = %err,
                        "Failed to read release_notes.json override; using bundled catalog"
                    ),
                }
            }
            bundled_catalog().unwrap_or_else(|err| {
                warn!(error = %err, "Bundled release notes failed to parse; using empty catalog");
                ReleaseCatalog {
                    schema_version: SCHEMA_VERSION,
                    feedback_url: None,
                    feedback_label: None,
                    releases: Vec::new(),
                }
            })
        })
        .clone()
}

/// Load from an explicit path (tests). Does not touch the process-wide cache.
pub fn load_catalog_from(path: &Path) -> Result<ReleaseCatalog, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    parse_catalog(&text)
}

pub fn parse_catalog(text: &str) -> Result<ReleaseCatalog, String> {
    let catalog: ReleaseCatalog = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if catalog.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "unsupported release notes schema_version {} (expected {SCHEMA_VERSION})",
            catalog.schema_version
        ));
    }
    for release in &catalog.releases {
        validate_date(&release.date)?;
        if release.version.trim().is_empty() {
            return Err("release version must not be empty".into());
        }
        for category in &release.categories {
            if category.items.iter().any(|item| item.trim().is_empty()) {
                return Err(format!(
                    "release {} has an empty note item",
                    release.version
                ));
            }
        }
    }
    Ok(catalog)
}

fn validate_date(date: &str) -> Result<(), String> {
    let parts: Vec<_> = date.split('-').collect();
    if parts.len() != 3 {
        return Err(format!(
            "invalid release date `{date}` (expected YYYY-MM-DD)"
        ));
    }
    let year: u32 = parts[0]
        .parse()
        .map_err(|_| format!("invalid release date `{date}`"))?;
    let month: u32 = parts[1]
        .parse()
        .map_err(|_| format!("invalid release date `{date}`"))?;
    let day: u32 = parts[2]
        .parse()
        .map_err(|_| format!("invalid release date `{date}`"))?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 2020 {
        return Err(format!("invalid release date `{date}`"));
    }
    Ok(())
}
