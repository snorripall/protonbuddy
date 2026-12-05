use super::*;
use std::{fs, io::ErrorKind};

#[test]
fn selected_root_rejects_relative_and_wrong_kind_paths_when_saved() {
    // Given roots that cannot name an available Steam installation.
    let temp = TempDir::new().unwrap();
    let file = temp.path().join("file");
    fs::write(&file, "not a directory").unwrap();
    for root in [PathBuf::from("relative"), temp.path().join("missing"), file] {
        let settings = AppSettings {
            selected_steam_root: Some(root),
            ..AppSettings::default()
        };
        // When validation runs before writing.
        let result = save_to(&temp.path().join("settings.json"), &settings);
        // Then invalid selection is typed, not persisted as write authority.
        assert_eq!(result, Err(SettingsError::InvalidSelectedRoot));
    }
}

#[test]
fn malformed_advanced_endpoints_are_rejected_when_saved() {
    // Given malformed URLs, credentials, controls and nonlocal plaintext.
    let temp = TempDir::new().unwrap();
    for endpoint in [
        "https://",
        "https://bad host/v1",
        "https://user:secret@example.com",
        "http://example.com/v1",
        "https://example.com:0/v1",
        "https://example.com:70000/v1",
        "https://example.com\\evil",
        "https://example.com/v1\n",
        "https://example.com/?token=secret",
        "https://[example.com]/v1",
        "https://[127.0.0.1]/v1",
    ] {
        let settings = AppSettings {
            telemetry_endpoint: endpoint.to_owned(),
            ..AppSettings::default()
        };
        // When the advanced setting crosses the persistence boundary.
        let result = save_to(&temp.path().join("settings.json"), &settings);
        // Then no malformed endpoint becomes effective.
        assert_eq!(result, Err(SettingsError::InvalidEndpoint), "{endpoint:?}");

        let settings = AppSettings {
            api_endpoint: endpoint.to_owned(),
            ..AppSettings::default()
        };
        let result = save_to(&temp.path().join("settings-api.json"), &settings);
        assert_eq!(result, Err(SettingsError::InvalidEndpoint), "api {endpoint:?}");
    }
}

#[test]
fn skipped_update_version_rejects_empty_leading_v_and_path_like_labels() {
    let temp = TempDir::new().unwrap();
    for version in [
        "",
        "v0.1.2",
        "V0.1.2",
        "0.1.2\n",
        "0.1 2",
        "../0.1.2",
        "0.1.2/evil",
        "0.1.2\\evil",
        "user@0.1.2",
    ] {
        let settings = AppSettings {
            skipped_update_version: Some(version.to_owned()),
            ..AppSettings::default()
        };
        let result = save_to(&temp.path().join("settings.json"), &settings);
        assert_eq!(
            result,
            Err(SettingsError::InvalidSkippedUpdateVersion),
            "{version:?}"
        );
    }
}

#[test]
fn skipped_update_version_accepts_semver_like_labels() {
    let temp = TempDir::new().unwrap();
    for version in ["0.1.2", "0.1.0-alpha.1", "1.0.0+build.7", "0.1.0_rc1"] {
        let path = temp.path().join("settings.json");
        let settings = AppSettings {
            skipped_update_version: Some(version.to_owned()),
            check_for_updates: true,
            ..AppSettings::default()
        };
        assert_eq!(save_to(&path, &settings).unwrap(), SaveOutcome::Saved);
        assert_eq!(load_checked(&path).unwrap(), settings);
    }
}

#[test]
fn valid_advanced_endpoints_roundtrip_when_explicitly_saved() {
    // Given HTTPS and owned-loopback endpoints, without contacting them.
    let temp = TempDir::new().unwrap();
    for endpoint in [
        "https://example.com/v1",
        "http://127.0.0.1:1234/v1",
        "http://[::1]:1234/v1",
    ] {
        let path = temp.path().join("settings.json");
        let settings = AppSettings {
            telemetry_endpoint: endpoint.to_owned(),
            ..AppSettings::default()
        };
        // When settings are persisted atomically.
        let result = save_to(&path, &settings).unwrap();
        // Then the saved endpoint matches exactly.
        assert_eq!(result, SaveOutcome::Saved);
        assert_eq!(load_checked(&path).unwrap(), settings);
    }
}

#[cfg(unix)]
#[test]
fn staging_denial_preserves_old_json_when_atomic_save_fails() {
    use std::os::unix::fs::PermissionsExt;
    // Given a readable old file in an unwritable parent.
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("settings.json");
    let original = br#"{"dark_mode":true,"proton_prefix":"/legacy/tool"}"#;
    fs::write(&path, original).unwrap();
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o500)).unwrap();
    // When staging attempts real native I/O under the ordinary user.
    let result = save_to(&path, &AppSettings::default());
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700)).unwrap();
    // Then failure is truthful and every previous byte remains valid.
    assert_eq!(
        result,
        Err(SettingsError::Io {
            kind: format!("{:?}", ErrorKind::PermissionDenied)
        })
    );
    assert_eq!(fs::read(&path).unwrap(), original);
    let previous: AppSettings = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert!(previous.dark_mode);
}

#[test]
fn malformed_document_is_retained_when_checked_load_fails() {
    // Given malformed old JSON.
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("settings.json");
    fs::write(&path, "{invalid").unwrap();
    // When the save-authority reader loads it.
    let result = load_checked(&path);
    // Then it reports the problem rather than supplying writable defaults.
    assert_eq!(result, Err(SettingsError::MalformedJson));
    assert_eq!(fs::read(&path).unwrap(), b"{invalid");
}

#[test]
fn relative_settings_path_is_rejected_when_save_requests_cwd_authority() {
    // Given a relative path; no CWD file is opened.
    let path = std::path::Path::new("task4-relative-settings.json");
    // When the writer receives it.
    let result = save_to(path, &AppSettings::default());
    // Then it refuses that authority before I/O.
    assert_eq!(result, Err(SettingsError::InvalidPath));
}
