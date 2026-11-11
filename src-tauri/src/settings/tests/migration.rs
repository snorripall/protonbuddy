use super::*;

#[test]
fn migration_preserves_unknown_settings_when_resaved() {
    // Given an older partial document with an unrecognized retained value.
    let tmp = tempfile::TempDir::new().unwrap();
    let path = tmp.path().join("settings.json");
    std::fs::write(&path, r#"{"dark_mode":true,"future_option":{"keep":7}}"#).unwrap();
    let loaded = load_from(&path);
    // When the current settings writer saves it.
    save_to(&path, &loaded).unwrap();
    // Then the unrecognized value survives migration.
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(json["future_option"]["keep"], 7);
}

#[test]
fn invalid_endpoint_preserves_previous_json_when_save_is_rejected() {
    // Given a valid settings file and an invalid advanced endpoint.
    let tmp = tempfile::TempDir::new().unwrap();
    let path = tmp.path().join("settings.json");
    let original = br#"{"dark_mode":true}"#;
    std::fs::write(&path, original).unwrap();
    let invalid = AppSettings {
        telemetry_endpoint: "file:///etc/passwd".to_owned(),
        ..AppSettings::default()
    };
    // When the actual settings writer handles the invalid request.
    let outcome = save_to(&path, &invalid);
    // Then it rejects the request and retains the exact old JSON.
    assert!(outcome.is_err());
    assert_eq!(std::fs::read(path).unwrap(), original);
}
