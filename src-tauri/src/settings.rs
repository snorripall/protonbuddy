use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Application settings persisted as JSON in the user's data directory.
/// Mirrors the options previously stored in webview localStorage.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppSettings {
    #[serde(default)]
    pub dark_mode: bool,
    #[serde(default = "default_scan_on_startup")]
    pub scan_on_startup: bool,
    #[serde(default = "default_proton_prefix")]
    pub proton_prefix: String,
    #[serde(default = "default_update_interval_mins")]
    pub update_interval_mins: u32,
    #[serde(default)]
    pub telemetry_consent: Option<bool>,
    #[serde(default = "default_telemetry_endpoint")]
    pub telemetry_endpoint: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark_mode: false,
            scan_on_startup: true,
            proton_prefix: default_proton_prefix(),
            update_interval_mins: default_update_interval_mins(),
            telemetry_consent: None,
            telemetry_endpoint: default_telemetry_endpoint(),
        }
    }
}

impl AppSettings {
    pub fn telemetry_enabled(&self) -> bool {
        self.telemetry_consent == Some(true)
    }

    pub fn should_prompt_consent(&self) -> bool {
        self.telemetry_consent.is_none()
    }
}

fn default_scan_on_startup() -> bool {
    true
}

fn default_proton_prefix() -> String {
    "/opt/homebrew/share/steam/compatibilitytools.d/Proton-9.0/".to_string()
}

fn default_update_interval_mins() -> u32 {
    24 * 60
}

fn default_telemetry_endpoint() -> String {
    "https://telemetry.protonbuddy.app/v1".to_string()
}

/// Returns the default path for `settings.json`.
pub fn settings_path() -> PathBuf {
    dirs::data_dir()
        .map(|d| d.join("protonbuddy").join("settings.json"))
        .unwrap_or_else(|| PathBuf::from("protonbuddy_settings.json"))
}

fn ensure_parent_dir(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create settings directory: {}", e))?;
    }
    Ok(())
}

/// Load settings from `path`, returning defaults if the file is missing or unreadable.
pub fn load_from(path: &Path) -> AppSettings {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            tracing::warn!("Failed to parse settings at {}: {}, using defaults", path.display(), e);
            AppSettings::default()
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => AppSettings::default(),
        Err(e) => {
            tracing::warn!("Failed to read settings at {}: {}, using defaults", path.display(), e);
            AppSettings::default()
        }
    }
}

/// Save settings to `path`.
pub fn save_to(path: &Path, settings: &AppSettings) -> Result<(), String> {
    ensure_parent_dir(path)?;
    let text = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize settings: {}", e))?;
    std::fs::write(path, text)
        .map_err(|e| format!("Failed to write settings: {}", e))
}

/// Convenience: load from the default data-directory path.
pub fn load() -> AppSettings {
    load_from(&settings_path())
}

/// Convenience: save to the default data-directory path.
pub fn save(settings: &AppSettings) -> Result<(), String> {
    save_to(&settings_path(), settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_default_settings() {
        let defaults = AppSettings::default();
        assert!(!defaults.dark_mode);
        assert!(defaults.scan_on_startup);
        assert_eq!(defaults.proton_prefix, "/opt/homebrew/share/steam/compatibilitytools.d/Proton-9.0/");
        assert_eq!(defaults.update_interval_mins, 24 * 60);
        assert_eq!(defaults.telemetry_consent, None);
        assert_eq!(defaults.telemetry_endpoint, "https://telemetry.protonbuddy.app/v1");
        assert!(!defaults.telemetry_enabled());
        assert!(defaults.should_prompt_consent());
    }

    #[test]
    fn test_should_prompt_consent_transitions() {
        let mut settings = AppSettings::default();
        assert!(settings.should_prompt_consent());

        settings.telemetry_consent = Some(false);
        assert!(!settings.should_prompt_consent());
        assert!(!settings.telemetry_enabled());

        settings.telemetry_consent = Some(true);
        assert!(!settings.should_prompt_consent());
        assert!(settings.telemetry_enabled());
    }

    #[test]
    fn test_round_trip() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("settings.json");

        let settings = AppSettings {
            dark_mode: true,
            scan_on_startup: false,
            proton_prefix: "/custom/path".to_string(),
            update_interval_mins: 60,
            telemetry_consent: Some(true),
            telemetry_endpoint: "https://telemetry.protonbuddy.app/v1".to_string(),
        };

        save_to(&path, &settings).unwrap();
        let loaded = load_from(&path);
        assert_eq!(loaded, settings);
        assert!(loaded.telemetry_enabled());
        assert!(!loaded.should_prompt_consent());
    }

    #[test]
    fn test_telemetry_consent_false_round_trip() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("settings.json");

        let settings = AppSettings {
            dark_mode: false,
            scan_on_startup: true,
            proton_prefix: default_proton_prefix(),
            update_interval_mins: default_update_interval_mins(),
            telemetry_consent: Some(false),
            telemetry_endpoint: default_telemetry_endpoint(),
        };

        save_to(&path, &settings).unwrap();
        let loaded = load_from(&path);
        assert_eq!(loaded, settings);
        assert!(!loaded.telemetry_enabled());
        assert!(!loaded.should_prompt_consent());
    }

    #[test]
    fn test_missing_telemetry_fields_use_defaults() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("settings.json");
        std::fs::write(&path, r#"{"dark_mode":true}"#).unwrap();
        let loaded = load_from(&path);
        assert!(loaded.dark_mode);
        assert!(loaded.scan_on_startup); // default
        assert_eq!(loaded.update_interval_mins, 24 * 60); // default
        assert_eq!(loaded.telemetry_consent, None);
        assert_eq!(loaded.telemetry_endpoint, "https://telemetry.protonbuddy.app/v1");
        assert!(loaded.should_prompt_consent());
    }

    #[test]
    fn test_corrupt_file_uses_defaults_with_consent_none() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("settings.json");
        std::fs::write(&path, "{invalid json").unwrap();
        let loaded = load_from(&path);
        assert_eq!(loaded, AppSettings::default());
        assert_eq!(loaded.telemetry_consent, None);
        assert!(loaded.should_prompt_consent());
    }

    #[test]
    fn test_missing_file_uses_defaults() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("does_not_exist.json");
        let loaded = load_from(&path);
        assert_eq!(loaded, AppSettings::default());
    }

    #[test]
    fn test_corrupt_file_uses_defaults() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("settings.json");
        std::fs::write(&path, "{invalid json").unwrap();
        let loaded = load_from(&path);
        assert_eq!(loaded, AppSettings::default());
    }

    #[test]
    fn test_partial_file_uses_defaults_for_missing_fields() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("settings.json");
        std::fs::write(&path, r#"{"dark_mode":true}"#).unwrap();
        let loaded = load_from(&path);
        assert!(loaded.dark_mode);
        assert!(loaded.scan_on_startup); // default
        assert_eq!(loaded.update_interval_mins, 24 * 60); // default
    }
}
