use super::*;
use tempfile::TempDir;

#[test]
fn test_default_settings() {
    let defaults = AppSettings::default();
    assert!(!defaults.dark_mode);
    assert!(defaults.scan_on_startup);
    assert_eq!(
        defaults.proton_prefix,
        "/opt/homebrew/share/steam/compatibilitytools.d/Proton-9.0/"
    );
    assert_eq!(defaults.update_interval_mins, 24 * 60);
    assert_eq!(defaults.telemetry_consent, None);
    assert_eq!(
        defaults.telemetry_endpoint,
        "https://telemetry.protonbuddy.app/v1"
    );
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
        ..AppSettings::default()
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
        ..AppSettings::default()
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
    assert_eq!(
        loaded.telemetry_endpoint,
        "https://telemetry.protonbuddy.app/v1"
    );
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

mod choices;
mod migration;
mod validation;
