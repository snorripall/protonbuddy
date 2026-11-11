use super::*;

#[test]
fn explicit_selection_is_effective_when_multiple_installations_exist() {
    // Given two candidates and a persisted selection of the second.
    let first = Fixture::new();
    let second = Fixture::new();
    let settings = AppSettings {
        selected_steam_root: Some(second.root.clone()),
        ..AppSettings::default()
    };
    // When the actual discovery settings consumer runs.
    let found = SteamContext::discover_with_settings(&[first.root, second.root.clone()], &settings)
        .unwrap()
        .unwrap();
    // Then the selected installation alone owns the scan.
    assert_eq!(found.installation, second.context.installation);
}

#[test]
fn scan_reads_local_inspection_settings_when_override_is_configured() {
    // Given Cyberpunk in an external library and saved settings only in the local override.
    let fixture = Fixture::new();
    fs::write(
        fixture.library.join("steamapps/appmanifest_1091500.acf"),
        r#""AppState" { "appid" "1091500" "name" "Cyberpunk" "installdir" "Cyberpunk" }"#,
    )
    .unwrap();
    let pfx = fixture.pfx("inspection");
    let json = pfx.join("drive_c/users/steamuser/AppData/Local/CD Projekt Red/Cyberpunk 2077");
    fs::create_dir_all(&json).unwrap();
    fs::write(
        json.join("UserSettings.json"),
        r#"{"data":[{"group_name":"/graphics/dynamicresolution",
        "options":[{"name":"DLSS","type":"string_list","value":"Quality"}]}]}"#,
    )
    .unwrap();
    let mut entry = fixture.override_for(pfx);
    entry.app_id = "1091500".to_owned();
    let settings = AppSettings {
        selected_steam_root: Some(fixture.root.clone()),
        scan_on_startup: false,
        update_interval_mins: 0,
        prefix_overrides: vec![entry],
        ..AppSettings::default()
    };
    let context = SteamContext::discover_with_settings(&[], &settings)
        .unwrap()
        .unwrap();
    // When the actual scanner runs regardless of retired settings.
    let scan = context.scan(None).unwrap();
    // Then inspection uses the effective override, not the global legacy prefix.
    let info = scan
        .games
        .iter()
        .find(|game| game.game.id == "1091500")
        .unwrap()
        .game
        .dlss
        .as_ref()
        .unwrap();
    assert_eq!(info.mode, crate::dlss::DlssMode::Quality);
    assert!(info.settings_source.is_some());
}
