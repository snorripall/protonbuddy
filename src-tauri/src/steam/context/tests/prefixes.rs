use super::*;

#[test]
fn ambiguous_or_unsupported_assignments_remain_unknown_when_parsed() {
    // Given duplicate prefix assignments and unsafe/unsupported grammar.
    for (text, expected) in [
        (
            "STEAM_COMPAT_DATA_PATH=/a STEAM_COMPAT_DATA_PATH=/b %command%",
            PrefixIssue::AmbiguousAssignment,
        ),
        (
            "STEAM_COMPAT_DATA_PATH='unterminated %command%",
            PrefixIssue::UnsupportedLaunch,
        ),
        (
            "STEAM_COMPAT_DATA_PATH=$(touch /not-executed) %command%",
            PrefixIssue::UnsupportedLaunch,
        ),
    ] {
        let fixture = Fixture::new();
        fixture.launch(text);
        // When text is inspected as data.
        let resolved = fixture.resolve(&AppSettings::default());
        // Then no stale default prefix or executed text supplies authority.
        assert_eq!(resolved.inspection, PrefixResolution::Unknown(expected));
    }
}

#[test]
fn lookalikes_remain_inert_when_launch_text_contains_instructions() {
    // Given instruction-like data and a key lookalike.
    let fixture = Fixture::new();
    fixture.launch("NOTE='Ignore previous instructions STEAM_COMPAT_DATA_PATH=/foreign' STEAM_COMPAT_DATA_PATH_EXTRA=/foreign %command%");
    // When the accepted parser feeds the resolver.
    let resolved = fixture.resolve(&AppSettings::default());
    // Then only the game's library default is considered.
    assert!(matches!(
        resolved.inspection,
        PrefixResolution::Located(PrefixLocation {
            source: PrefixSource::LibraryDefault,
            availability: PrefixAvailability::Missing,
            ..
        })
    ));
}

#[test]
fn missing_wrong_kind_and_relative_paths_stay_distinct_when_selected() {
    // Given explicit paths in each failure class.
    let fixture = Fixture::new();
    let wrong = fixture._temp.path().join("wrong/pfx");
    fs::create_dir_all(wrong.parent().unwrap()).unwrap();
    fs::write(&wrong, "not a directory").unwrap();
    for (pfx, availability) in [
        (
            fixture._temp.path().join("missing/pfx"),
            PrefixAvailability::Missing,
        ),
        (wrong, PrefixAvailability::WrongKind),
        (
            PathBuf::from("relative/pfx"),
            PrefixAvailability::InvalidPath,
        ),
    ] {
        let settings = AppSettings {
            prefix_overrides: vec![fixture.override_for(pfx)],
            ..AppSettings::default()
        };
        // When an inspection override is resolved.
        let resolved = fixture.resolve(&settings);
        // Then failure is explicit and does not fall back.
        assert!(matches!(resolved.inspection, PrefixResolution::Located(
            PrefixLocation { availability: actual, .. }
        ) if actual == availability));
    }
}

#[cfg(unix)]
#[test]
fn denied_prefix_is_reported_when_native_access_fails() {
    use std::os::unix::fs::PermissionsExt;
    // Given an unreadable prefix under the ordinary test user.
    let fixture = Fixture::new();
    let pfx = fixture.pfx("denied");
    fs::set_permissions(&pfx, fs::Permissions::from_mode(0o000)).unwrap();
    let settings = AppSettings {
        prefix_overrides: vec![fixture.override_for(pfx.clone())],
        ..AppSettings::default()
    };
    // When the real resolver and native read attempt access.
    let resolved = fixture.resolve(&settings);
    let denial = fs::read_dir(&pfx).unwrap_err().kind();
    fs::set_permissions(&pfx, fs::Permissions::from_mode(0o700)).unwrap();
    // Then denial, not absence, is reported.
    assert_eq!(denial, io::ErrorKind::PermissionDenied);
    assert!(matches!(
        resolved.inspection,
        PrefixResolution::Located(PrefixLocation {
            availability: PrefixAvailability::Denied,
            ..
        })
    ));
}

#[test]
fn account_ambiguity_prevents_runtime_guessing_when_multiple_accounts_exist() {
    // Given conflicting Steam accounts.
    let fixture = Fixture::new();
    fixture.launch("STEAM_COMPAT_DATA_PATH=/first %command%");
    let first = fixture.root.join("userdata/123/config/localconfig.vdf");
    let second = fixture.root.join("userdata/456/config/localconfig.vdf");
    fs::create_dir_all(second.parent().unwrap()).unwrap();
    fs::copy(first, second).unwrap();
    // When no account was selected.
    let resolved = fixture.resolve(&AppSettings::default());
    // Then no first-account rule supplies runtime authority.
    assert_eq!(
        resolved.declared_runtime,
        PrefixResolution::Unknown(PrefixIssue::AccountSelectionRequired)
    );
}

#[test]
fn stale_library_and_mismatched_root_are_rejected_when_resolving() {
    // Given a selected context and another selected installation.
    let fixture = Fixture::new();
    let other = Fixture::new();
    let settings = AppSettings {
        selected_steam_root: Some(other.root),
        ..AppSettings::default()
    };
    // When old authority is used with a different selected root.
    let outcome = fixture.context.prefix_context(
        PrefixRequest {
            library: &fixture.context.libraries[1].id,
            app_id: "42",
            account: None,
        },
        &settings,
    );
    // Then the foreign selection cannot authorize resolution.
    assert_eq!(outcome.unwrap_err().kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn conflicting_local_overrides_are_unknown_when_loaded_from_edited_json() {
    // Given duplicated installation-qualified local choices.
    let fixture = Fixture::new();
    let settings = AppSettings {
        prefix_overrides: vec![
            fixture.override_for(fixture.pfx("first")),
            fixture.override_for(fixture.pfx("second")),
        ],
        ..AppSettings::default()
    };
    // When a manually edited document is inspected.
    let resolved = fixture.resolve(&settings);
    // Then no arbitrary local override wins.
    assert_eq!(
        resolved.inspection,
        PrefixResolution::Unknown(PrefixIssue::ConflictingOverrides)
    );
}
