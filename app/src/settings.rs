use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

mod persistence;
mod validation;
pub(crate) use persistence::absolute_path as persistence_path_valid;
pub use persistence::{
    SaveOutcome, SettingsError, load, load_checked, load_from, save, save_to, settings_path,
};
pub use validation::validate;

/// A local inspection choice, never a request to change Steam's runtime.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PrefixOverride {
    pub installation: crate::steam::context::InstallationId,
    pub library_root: PathBuf,
    pub app_id: String,
    pub pfx: PathBuf,
}

/// Application settings persisted as JSON in the user's data directory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppSettings {
    #[serde(default)]
    pub dark_mode: bool,
    #[serde(default = "default_scan_on_startup")]
    pub scan_on_startup: bool,
    #[serde(default = "default_proton_prefix")]
    pub proton_prefix: String,
    /// Interval for Steam library / game-data refresh polling — not app auto-update.
    #[serde(default = "default_update_interval_mins")]
    pub update_interval_mins: u32,
    /// When false, the app skips GitHub Releases update checks at startup.
    #[serde(default = "default_check_for_updates")]
    pub check_for_updates: bool,
    /// Semver (without leading `v`) the user chose to skip until a newer release appears.
    #[serde(default)]
    pub skipped_update_version: Option<String>,
    #[serde(default)]
    pub telemetry_consent: Option<bool>,
    /// Separate opt-in for crash/bug report uploads (not launch-option telemetry).
    #[serde(default)]
    pub crash_report_consent: Option<bool>,
    /// Crash dump identities (`name:mtime:len`) the user already dismissed or sent.
    /// The launch consent dialog only prompts for dumps not listed here.
    #[serde(default)]
    pub handled_crash_dumps: Vec<String>,
    /// v2-capable API base (no `/v1` suffix). Used for enrollment, reports, and
    /// authenticated ingest.
    #[serde(default = "default_api_endpoint")]
    pub api_endpoint: String,
    /// Legacy field retained for older installs; new builds prefer `api_endpoint`.
    /// Defaults to the same v2 host (no `/v1` path).
    #[serde(default = "default_telemetry_endpoint")]
    pub telemetry_endpoint: String,
    #[serde(default)]
    pub selected_steam_root: Option<PathBuf>,
    #[serde(default)]
    pub prefix_overrides: Vec<PrefixOverride>,
    /// Optional Battle.net Proton compatdata root (contains `pfx/`).
    #[serde(default)]
    pub battlenet_compat_data: Option<PathBuf>,
    // Retained, opaque compatibility data. It never participates in behavior.
    #[serde(flatten)]
    pub retained: BTreeMap<String, serde_json::Value>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark_mode: false,
            scan_on_startup: true,
            proton_prefix: default_proton_prefix(),
            update_interval_mins: default_update_interval_mins(),
            check_for_updates: default_check_for_updates(),
            skipped_update_version: None,
            telemetry_consent: None,
            crash_report_consent: None,
            handled_crash_dumps: Vec::new(),
            api_endpoint: default_api_endpoint(),
            telemetry_endpoint: default_telemetry_endpoint(),
            selected_steam_root: None,
            prefix_overrides: Vec::new(),
            battlenet_compat_data: None,
            retained: BTreeMap::new(),
        }
    }
}

impl AppSettings {
    /// Cap retained handled-dump ids so settings.json cannot grow without bound.
    const HANDLED_CRASH_DUMP_LIMIT: usize = 64;

    pub fn telemetry_enabled(&self) -> bool {
        self.telemetry_consent == Some(true)
    }

    pub fn should_prompt_consent(&self) -> bool {
        self.telemetry_consent.is_none()
    }

    pub fn crash_report_enabled(&self) -> bool {
        self.crash_report_consent == Some(true)
    }

    pub fn should_prompt_crash_consent(&self) -> bool {
        self.crash_report_consent.is_none()
    }

    pub fn has_handled_crash_dump(&self, id: &str) -> bool {
        self.handled_crash_dumps.iter().any(|h| h == id)
    }

    /// Record that the user dismissed or sent this dump so the launch dialog
    /// will not ask again until a new dump appears.
    pub fn mark_crash_dump_handled(&mut self, id: String) {
        if self.has_handled_crash_dump(&id) {
            return;
        }
        self.handled_crash_dumps.push(id);
        if self.handled_crash_dumps.len() > Self::HANDLED_CRASH_DUMP_LIMIT {
            let excess = self.handled_crash_dumps.len() - Self::HANDLED_CRASH_DUMP_LIMIT;
            self.handled_crash_dumps.drain(0..excess);
        }
    }

    /// Trimmed v2 API base URL used for enrollment and authenticated writes.
    pub fn api_base(&self) -> &str {
        let api = self.api_endpoint.trim().trim_end_matches('/');
        if !api.is_empty() {
            return api;
        }
        self.telemetry_endpoint.trim().trim_end_matches('/')
    }
}

fn default_scan_on_startup() -> bool {
    true
}

fn default_proton_prefix() -> String {
    // Empty: resolve Proton at runtime from Steam libraries / compatibilitytools.d.
    String::new()
}

fn default_update_interval_mins() -> u32 {
    24 * 60
}

fn default_check_for_updates() -> bool {
    true
}

fn default_api_endpoint() -> String {
    "https://api.protonbuddy.app".to_string()
}

fn default_telemetry_endpoint() -> String {
    // Migrated off the historical `/v1` default; same host family as api_endpoint.
    "https://api.protonbuddy.app".to_string()
}

#[cfg(test)]
mod tests;
