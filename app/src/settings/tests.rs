use super::*;
use tempfile::TempDir;

#[test]
fn test_default_settings() {
    let defaults = AppSettings::default();
    assert!(!defaults.dark_mode);
    assert!(defaults.scan_on_startup);
    assert_eq!(defaults.proton_prefix, "");
    assert_eq!(defaults.update_interval_mins, 24 * 60);
    assert!(defaults.check_for_updates);
    assert_eq!(defaults.skipped_update_version, None);
    assert_eq!(defaults.telemetry_consent, None);
    assert_eq!(defaults.crash_report_consent, None);
    assert_eq!(defaults.api_endpoint, "https://api.protonbuddy.app");
    assert_eq!(defaults.telemetry_endpoint, "https://api.protonbuddy.app");
    assert!(!defaults.telemetry_enabled());
    assert!(!defaults.crash_report_enabled());
    assert!(defaults.should_prompt_consent());
    assert!(defaults.should_prompt_crash_consent());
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
fn test_crash_consent_transitions() {
    let mut settings = AppSettings::default();
    assert!(settings.should_prompt_crash_consent());
    settings.crash_report_consent = Some(false);
    assert!(!settings.should_prompt_crash_consent());
    assert!(!settings.crash_report_enabled());
    settings.crash_report_consent = Some(true);
    assert!(settings.crash_report_enabled());
}

#[test]
fn test_handled_crash_dumps_persist_and_dedupe() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("settings.json");

    let mut settings = AppSettings::default();
    assert!(settings.handled_crash_dumps.is_empty());
    settings.mark_crash_dump_handled("crash-1.txt:1:10".into());
    settings.mark_crash_dump_handled("crash-1.txt:1:10".into());
    settings.mark_crash_dump_handled("crash-2.txt:2:20".into());
    assert_eq!(
        settings.handled_crash_dumps,
        vec![
            "crash-1.txt:1:10".to_string(),
            "crash-2.txt:2:20".to_string()
        ]
    );
    assert!(settings.has_handled_crash_dump("crash-1.txt:1:10"));
    assert!(!settings.has_handled_crash_dump("crash-3.txt:3:30"));

    save_to(&path, &settings).unwrap();
    let loaded = load_from(&path);
    assert_eq!(loaded.handled_crash_dumps, settings.handled_crash_dumps);
}

#[test]
fn test_handled_crash_dumps_cap() {
    let mut settings = AppSettings::default();
    for i in 0..(AppSettings::HANDLED_CRASH_DUMP_LIMIT + 5) {
        settings.mark_crash_dump_handled(format!("crash-{i}.txt:{i}:{i}"));
    }
    assert_eq!(
        settings.handled_crash_dumps.len(),
        AppSettings::HANDLED_CRASH_DUMP_LIMIT
    );
    assert!(!settings.has_handled_crash_dump("crash-0.txt:0:0"));
    let newest = AppSettings::HANDLED_CRASH_DUMP_LIMIT + 4;
    assert!(settings.has_handled_crash_dump(&format!(
        "crash-{newest}.txt:{newest}:{newest}"
    )));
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
        check_for_updates: false,
        skipped_update_version: Some("0.2.0-alpha.1".to_string()),
        telemetry_consent: Some(true),
        crash_report_consent: Some(true),
        api_endpoint: "https://api.protonbuddy.app".to_string(),
        telemetry_endpoint: "https://api.protonbuddy.app".to_string(),
        ..AppSettings::default()
    };

    save_to(&path, &settings).unwrap();
    let loaded = load_from(&path);
    assert_eq!(loaded, settings);
    assert!(!loaded.check_for_updates);
    assert_eq!(
        loaded.skipped_update_version.as_deref(),
        Some("0.2.0-alpha.1")
    );
    assert!(loaded.telemetry_enabled());
    assert!(loaded.crash_report_enabled());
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
        crash_report_consent: Some(false),
        api_endpoint: default_api_endpoint(),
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
    assert!(loaded.check_for_updates); // default true (not false via bare serde default)
    assert_eq!(loaded.skipped_update_version, None);
    assert_eq!(loaded.telemetry_consent, None);
    assert_eq!(loaded.crash_report_consent, None);
    assert_eq!(loaded.api_endpoint, "https://api.protonbuddy.app");
    assert_eq!(loaded.telemetry_endpoint, "https://api.protonbuddy.app");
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
    assert!(loaded.check_for_updates);
    assert_eq!(loaded.skipped_update_version, None);
}

#[test]
fn test_update_skip_fields_round_trip_and_independence() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("settings.json");

    // Given app-update prefs that must not touch library refresh interval.
    let settings = AppSettings {
        update_interval_mins: 90,
        check_for_updates: false,
        skipped_update_version: Some("1.0.0".to_string()),
        ..AppSettings::default()
    };
    save_to(&path, &settings).unwrap();
    let loaded = load_from(&path);
    assert_eq!(loaded.update_interval_mins, 90);
    assert!(!loaded.check_for_updates);
    assert_eq!(loaded.skipped_update_version.as_deref(), Some("1.0.0"));

    // Clearing the skip must leave the toggle and interval alone.
    let cleared = AppSettings {
        skipped_update_version: None,
        ..loaded
    };
    save_to(&path, &cleared).unwrap();
    let reloaded = load_from(&path);
    assert_eq!(reloaded.update_interval_mins, 90);
    assert!(!reloaded.check_for_updates);
    assert_eq!(reloaded.skipped_update_version, None);
}

mod choices;
mod migration;
mod validation;
