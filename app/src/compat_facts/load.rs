//! Load the curated facts pack (bundled) or an optional on-disk override.
use super::schema::{FactPack, SCHEMA_VERSION};
use crate::logging;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tracing::{debug, warn};

const BUNDLED: &str = include_str!("../../data/compat_facts.json");

static PACK: OnceLock<FactPack> = OnceLock::new();

/// `$XDG_DATA_HOME/protonbuddy/compat_facts.json` — optional full replacement pack.
pub fn override_path() -> PathBuf {
    logging::data_dir().join("compat_facts.json")
}

/// Parse the embedded curated pack shipped with the desktop binary.
pub fn bundled_fact_pack() -> Result<FactPack, String> {
    parse_pack(BUNDLED)
}

/// Prefer the XDG override when present and valid; otherwise use the bundled pack.
pub fn load_fact_pack() -> FactPack {
    PACK.get_or_init(|| {
        let path = override_path();
        if path.is_file() {
            match std::fs::read_to_string(&path) {
                Ok(text) => match parse_pack(&text) {
                    Ok(pack) => {
                        debug!(path = %path.display(), facts = pack.facts.len(), "Loaded compat facts override");
                        return pack;
                    }
                    Err(err) => warn!(
                        path = %path.display(),
                        error = %err,
                        "Ignoring invalid compat_facts.json override; using bundled pack"
                    ),
                },
                Err(err) => warn!(
                    path = %path.display(),
                    error = %err,
                    "Failed to read compat_facts.json override; using bundled pack"
                ),
            }
        }
        bundled_fact_pack().unwrap_or_else(|err| {
            warn!(error = %err, "Bundled compat facts failed to parse; using empty pack");
            FactPack {
                schema_version: SCHEMA_VERSION,
                notes: None,
                facts: Vec::new(),
            }
        })
    })
    .clone()
}

/// Load from an explicit path (tests). Does not touch the process-wide cache.
pub fn load_fact_pack_from(path: &Path) -> Result<FactPack, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    parse_pack(&text)
}

pub fn parse_pack(text: &str) -> Result<FactPack, String> {
    let pack: FactPack = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if pack.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "unsupported compat facts schema_version {} (expected {SCHEMA_VERSION})",
            pack.schema_version
        ));
    }
    Ok(pack)
}
