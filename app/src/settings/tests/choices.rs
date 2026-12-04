use super::*;
use crate::steam::{
    context::SteamContext,
    prefix::{PrefixAvailability, PrefixLocation, PrefixRequest, PrefixResolution, PrefixSource},
};
use std::fs;

fn saved_choice() -> (TempDir, SteamContext, AppSettings) {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("steam");
    let library = temp.path().join("external-library");
    for directory in [&root, &library] {
        fs::create_dir_all(directory.join("steamapps")).unwrap();
    }
    fs::write(
        root.join("steamapps/libraryfolders.vdf"),
        format!(
            "\"libraryfolders\" {{ \"1\" {{ \"path\" \"{}\" }} }}",
            library.display()
        ),
    )
    .unwrap();
    fs::write(
        library.join("steamapps/appmanifest_42.acf"),
        r#""AppState" { "appid" "42" "name" "Example" "installdir" "Example" }"#,
    )
    .unwrap();
    let context = SteamContext::open(&root).unwrap();
    let pfx = temp.path().join("external-prefix/pfx");
    fs::create_dir_all(pfx.join("drive_c")).unwrap();
    let settings = AppSettings {
        selected_steam_root: Some(root),
        prefix_overrides: vec![PrefixOverride {
            installation: context.installation.clone(),
            library_root: library,
            app_id: "42".to_owned(),
            pfx,
        }],
        scan_on_startup: false,
        proton_prefix: "/legacy/inert".to_owned(),
        update_interval_mins: 17,
        telemetry_consent: Some(false),
        retained: BTreeMap::from([("future".to_owned(), serde_json::json!({"keep": 7}))]),
        ..AppSettings::default()
    };
    save_to(&temp.path().join("settings.json"), &settings).unwrap();
    (temp, context, settings)
}

fn inspect(context: &SteamContext, settings: &AppSettings) -> std::io::Result<PrefixResolution> {
    context
        .prefix_context(
            PrefixRequest {
                library: &context.libraries[1].id,
                app_id: "42",
                account: None,
            },
            settings,
        )
        .map(|resolved| resolved.inspection)
}

#[test]
fn unrelated_changes_persist_when_saved_external_prefix_is_missing() {
    // Given a previously valid external choice that is now offline.
    let (temp, context, mut settings) = saved_choice();
    let pfx = settings.prefix_overrides[0].pfx.clone();
    fs::rename(&pfx, pfx.with_extension("offline")).unwrap();
    settings.dark_mode = true;
    settings.telemetry_consent = Some(true);
    // When unrelated preferences are saved as a whole document.
    let result = save_to(&temp.path().join("settings.json"), &settings);
    // Then all requested and retained data persist, without restoring the prefix.
    assert_eq!(result, Ok(SaveOutcome::Saved));
    assert_eq!(
        load_checked(&temp.path().join("settings.json")).unwrap(),
        settings
    );
    assert_eq!(
        inspect(&context, &settings).unwrap(),
        PrefixResolution::Located(PrefixLocation {
            path: pfx,
            source: PrefixSource::LocalInspection,
            availability: PrefixAvailability::Missing,
        })
    );
}

#[cfg(unix)]
#[test]
fn unrelated_changes_persist_when_saved_external_prefix_is_denied() {
    use std::os::unix::fs::PermissionsExt;
    // Given a saved choice that the ordinary user can no longer traverse.
    let (temp, context, mut settings) = saved_choice();
    let pfx = settings.prefix_overrides[0].pfx.clone();
    fs::set_permissions(&pfx, fs::Permissions::from_mode(0o000)).unwrap();
    let denial = fs::read_dir(&pfx).unwrap_err().kind();
    settings.dark_mode = true;
    settings.telemetry_consent = Some(true);
    // When unrelated preferences are persisted through actual filesystem I/O.
    let result = save_to(&temp.path().join("settings.json"), &settings);
    let inspected = inspect(&context, &settings);
    fs::set_permissions(&pfx, fs::Permissions::from_mode(0o700)).unwrap();
    // Then the retained choice remains explicitly denied, not replaced.
    assert_eq!(denial, std::io::ErrorKind::PermissionDenied);
    assert_eq!(result, Ok(SaveOutcome::Saved));
    assert_eq!(
        load_checked(&temp.path().join("settings.json")).unwrap(),
        settings
    );
    assert_eq!(
        inspected.unwrap(),
        PrefixResolution::Located(PrefixLocation {
            path: pfx,
            source: PrefixSource::LocalInspection,
            availability: PrefixAvailability::Denied,
        })
    );
}

#[test]
fn unrelated_changes_persist_when_saved_installation_is_unavailable() {
    // Given a saved installation whose directory is no longer mounted.
    let (temp, context, mut settings) = saved_choice();
    let root = settings.selected_steam_root.as_ref().unwrap();
    fs::rename(root, root.with_extension("offline")).unwrap();
    settings.dark_mode = true;
    settings.telemetry_consent = Some(true);
    // When unrelated preferences are saved.
    let result = save_to(&temp.path().join("settings.json"), &settings);
    // Then the choice persists as data but cannot confer fresh lookup authority.
    assert_eq!(result, Ok(SaveOutcome::Saved));
    assert_eq!(
        load_checked(&temp.path().join("settings.json")).unwrap(),
        settings
    );
    assert!(inspect(&context, &settings).is_err());
}

#[test]
fn unrelated_changes_preserve_choice_when_installation_identity_changes() {
    // Given an old saved identity and a different installation at the same path.
    let (temp, context, mut settings) = saved_choice();
    let root = settings.selected_steam_root.as_ref().unwrap();
    fs::rename(root, root.with_extension("previous")).unwrap();
    fs::create_dir_all(root.join("steamapps")).unwrap();
    assert_ne!(
        SteamContext::open(root).unwrap().installation,
        context.installation
    );
    settings.dark_mode = true;
    // When an unrelated preference is saved.
    let result = save_to(&temp.path().join("settings.json"), &settings);
    // Then the old installation choice is not rewritten into fresh authority.
    assert_eq!(result, Ok(SaveOutcome::Saved));
    assert_eq!(
        load_checked(&temp.path().join("settings.json")).unwrap(),
        settings
    );
    assert!(inspect(&context, &settings).is_err());
}

#[test]
fn new_and_changed_invalid_prefixes_reject_the_whole_document() {
    // Given either no prior override or a valid saved override.
    for existing in [false, true] {
        let (temp, _, original) = saved_choice();
        let path = temp.path().join("settings.json");
        if !existing {
            save_to(&path, &AppSettings::default()).unwrap();
        }
        let before = fs::read(&path).unwrap();
        let file = temp.path().join("file");
        fs::write(&file, "not a prefix").unwrap();
        for invalid in [PathBuf::from("relative"), temp.path().join("missing"), file] {
            let mut changed = original.clone();
            changed.dark_mode = true;
            changed.telemetry_consent = Some(true);
            changed.prefix_overrides[0].pfx = invalid;
            // When a new or changed invalid selection accompanies valid edits.
            let result = save_to(&path, &changed);
            // Then none of the document is published.
            assert_eq!(result, Err(SettingsError::InvalidOverride));
            assert_eq!(fs::read(&path).unwrap(), before);
        }
    }
}

#[test]
fn changed_invalid_installations_reject_the_whole_document() {
    // Given valid saved installation/prefix choices.
    let (temp, _, original) = saved_choice();
    let path = temp.path().join("settings.json");
    let before = fs::read(&path).unwrap();
    let file = temp.path().join("file");
    fs::write(&file, "not an installation").unwrap();
    for invalid in [PathBuf::from("relative"), temp.path().join("missing"), file] {
        let mut changed = original.clone();
        changed.selected_steam_root = Some(invalid);
        changed.dark_mode = true;
        // When the installation selection changes to an invalid path.
        let result = save_to(&path, &changed);
        // Then the valid unrelated edit is not partially published.
        assert_eq!(result, Err(SettingsError::InvalidSelectedRoot));
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}

#[test]
fn unchanged_relative_choices_are_not_grandfathered_from_edited_json() {
    // Given a hand-edited document, not a validated saved selection.
    let (temp, _, mut settings) = saved_choice();
    let path = temp.path().join("settings.json");
    settings.prefix_overrides[0].pfx = PathBuf::from("relative");
    let before = serde_json::to_vec(&settings).unwrap();
    fs::write(&path, &before).unwrap();
    settings.dark_mode = true;
    // When the unchanged malformed choice accompanies an unrelated edit.
    let result = save_to(&path, &settings);
    // Then structural path validation still refuses the whole document.
    assert_eq!(result, Err(SettingsError::InvalidOverride));
    assert_eq!(fs::read(&path).unwrap(), before);
}
