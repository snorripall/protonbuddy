#[path = "common/dlss.rs"]
mod common;

use protonbuddy_lib::dlss::{DlssInfo, DlssMode, DlssStatus};
use protonbuddy_lib::steam;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn write_settings(root: &Path, user: &str, json: &str) {
    let directory = root
        .join("steamapps/compatdata/1091500/pfx/drive_c/users")
        .join(user)
        .join("AppData/Local/CD Projekt Red/Cyberpunk 2077");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("UserSettings.json"), json).unwrap();
}

fn scan_settings(json: &str) -> DlssInfo {
    let root = TempDir::new().unwrap();
    let install = common::steam_game(root.path(), "1091500", "Cyberpunk 2077");
    fs::write(install.join("nvngx_dlss.dll"), common::versioned_dll(true)).unwrap();
    write_settings(root.path(), "steamuser", json);
    steam::gather_game_info(root.path()).unwrap()[0]
        .dlss
        .clone()
        .unwrap()
}

#[test]
fn reads_legacy_off_and_quality_selections() {
    // Given each saved legacy selection.
    for (value, status) in [
        ("Off", DlssStatus::Disabled),
        ("Quality", DlssStatus::Enabled),
    ] {
        let json = format!(
            r#"{{"data":[{{"group_name":"/graphics/dynamicresolution","options":[
                {{"name":"DLSS","type":"string_list","value":"{value}"}}
            ]}}]}}"#
        );

        // When the real Steam scan reads the game's prefix.
        let info = scan_settings(&json);

        // Then it reports the saved selection independently of DLL presence.
        assert_eq!(info.super_resolution, status);
        assert_eq!(
            info.mode,
            if value == "Off" {
                DlssMode::Off
            } else {
                DlssMode::Quality
            }
        );
        assert!(info.settings_source.is_some());
    }
}

#[test]
fn preserves_the_saved_quality_mode_without_inferring_a_model() {
    // Given every recognized saved upscaling quality.
    for (value, expected) in [
        ("Auto", DlssMode::Auto),
        ("Quality", DlssMode::Quality),
        ("Balanced", DlssMode::Balanced),
        ("Performance", DlssMode::Performance),
        ("Ultra Performance", DlssMode::UltraPerformance),
        ("DLAA", DlssMode::Dlaa),
    ] {
        let json = format!(
            r#"{{"data":[{{"group_name":"/graphics/presets","options":[
                {{"name":"ResolutionScaling","type":"string_list","value":"DLSS"}},
                {{"name":"DLSS","type":"string_list","value":"{value}"}}
            ]}}]}}"#
        );
        // When the actual Steam-prefix settings reader parses the file.
        let info = scan_settings(&json);
        // Then it reports the saved quality, not an assumed transformer preset.
        assert_eq!(info.mode, expected);
    }
}

#[test]
fn newer_scaling_selector_controls_retained_quality() {
    // Given a modern schema retaining DLSS Quality under each scaling selection.
    for (value, status) in [
        ("DLSS", DlssStatus::Enabled),
        ("FSR", DlssStatus::Disabled),
        ("Off", DlssStatus::Disabled),
        ("XeSS", DlssStatus::Disabled),
        ("Unrecognized", DlssStatus::Unknown),
    ] {
        let json = format!(
            r#"{{"data":[{{"group_name":"/graphics/presets","options":[
                {{"name":"ResolutionScaling","type":"string_list","value":"{value}"}},
                {{"name":"DLSS","type":"string_list","value":"Quality"}}
            ]}}]}}"#
        );

        // When saved settings are read.
        let info = scan_settings(&json);

        // Then stale quality alone cannot claim DLSS is enabled.
        assert_eq!(info.super_resolution, status);
    }
}

#[test]
fn distinguishes_dlaa_from_upscaling() {
    // Given DLSS selected in DLAA mode.
    let json = r#"{"data":[{"group_name":"/graphics/presets","options":[
        {"name":"ResolutionScaling","type":"string_list","value":"DLSS"},
        {"name":"DLSS","type":"string_list","value":"DLAA"}
    ]}]}"#;

    // When saved settings are read.
    let info = scan_settings(json);

    // Then anti-aliasing is not reported as enabled super-resolution upscaling.
    assert_eq!(info.super_resolution, DlssStatus::Dlaa);
}

#[test]
fn reads_independent_frame_generation_and_reconstruction_flags() {
    // Given independently saved flags.
    let json = r#"{"data":[{"group_name":"/graphics/presets","options":[
        {"name":"DLSSFrameGen","type":"bool","value":true},
        {"name":"DLSS_D","type":"bool","value":false}
    ]}]}"#;

    // When saved settings are read.
    let info = scan_settings(json);

    // Then each feature reports its own saved intent, not another feature's flag.
    assert_eq!(info.frame_generation, DlssStatus::Enabled);
    assert_eq!(info.ray_reconstruction, DlssStatus::Disabled);
    assert_eq!(info.super_resolution, DlssStatus::Unknown);
}

#[test]
fn resolves_indices_against_their_own_values() {
    // Given lists whose indices differ from commonly published defaults.
    let json = r#"{"data":[{"group_name":"/graphics/presets","options":[
        {"name":"ResolutionScaling","type":"string_list","index":0,"values":["DLSS","Off"]},
        {"name":"DLSS","type":"string_list","index":1,"values":["DLAA","Quality"]}
    ]}]}"#;

    // When saved settings are read.
    let info = scan_settings(json);

    // Then values, not hardcoded indices, select enabled upscaling.
    assert_eq!(info.super_resolution, DlssStatus::Enabled);
}

#[test]
fn rejects_conflicting_or_unrecognized_settings() {
    // Given malformed, incomplete, conflicting, and unrelated schemas.
    for json in [
        "invalid JSON",
        r#"{"data":[]}"#,
        r#"{"data":[{"group_name":"/graphics/presets","options":[
            {"name":"DLSS","type":"string_list","value":"Quality"}
        ]}]}"#,
        r#"{"data":[{"group_name":"/graphics/presets","options":[
            {"name":"ResolutionScaling","type":"string_list","value":"DLSS","index":0,"values":["FSR"]},
            {"name":"DLSS","type":"string_list","value":"Quality"}
        ]}]}"#,
        r#"{"data":[{"group_name":"/unrelated","options":[
            {"name":"DLSS","type":"string_list","value":"Quality"}
        ]}]}"#,
        r#"{"data":[{"group_name":"/graphics/dynamicresolution","options":[
            {"name":"DLSS","type":"string_list","value":"Quality"},
            {"name":"DLSS","type":"string_list","value":"Off"}
        ]}]}"#,
    ] {
        // When saved settings are read.
        let info = scan_settings(json);

        // Then uncertainty remains explicit instead of defaulting to on or off.
        assert_eq!(info.super_resolution, DlssStatus::Unknown);
    }
}

#[test]
fn conflicting_prefix_users_remain_unknown() {
    // Given two Windows users with disagreeing saved selections.
    let root = TempDir::new().unwrap();
    common::steam_game(root.path(), "1091500", "Cyberpunk 2077");
    for (user, value) in [("steamuser", "Off"), ("other", "Quality")] {
        write_settings(
            root.path(),
            user,
            &format!(
                r#"{{"data":[{{"group_name":"/graphics/dynamicresolution","options":[
                {{"name":"DLSS","type":"string_list","value":"{value}"}}
            ]}}]}}"#
            ),
        );
    }

    // When the game is scanned.
    let games = steam::gather_game_info(root.path()).unwrap();

    // Then no arbitrary user's selection is presented as authoritative.
    assert_eq!(
        games[0].dlss.as_ref().unwrap().super_resolution,
        DlssStatus::Unknown
    );
}

#[test]
fn different_enabled_qualities_do_not_select_an_arbitrary_mode() {
    // Given two users agreeing that DLSS is enabled but selecting different qualities.
    let root = TempDir::new().unwrap();
    common::steam_game(root.path(), "1091500", "Cyberpunk 2077");
    for (user, value) in [("steamuser", "Quality"), ("other", "Performance")] {
        write_settings(
            root.path(),
            user,
            &format!(
                r#"{{"data":[{{"group_name":"/graphics/dynamicresolution","options":[
                {{"name":"DLSS","type":"string_list","value":"{value}"}}
            ]}}]}}"#,
            ),
        );
    }
    // When all prefix users are read by the real game scanner.
    let games = steam::gather_game_info(root.path()).unwrap();
    let info = games[0].dlss.as_ref().unwrap();
    // Then enabled status survives, but a conflicting quality remains unknown.
    assert_eq!(
        (info.super_resolution, info.mode),
        (DlssStatus::Enabled, DlssMode::Unknown)
    );
}

#[test]
fn reads_settings_from_an_additional_library() {
    // Given Cyberpunk installed outside the main Steam library.
    let root = TempDir::new().unwrap();
    let other = TempDir::new().unwrap();
    fs::create_dir(root.path().join("steamapps")).unwrap();
    fs::write(
        root.path().join("steamapps/libraryfolders.vdf"),
        format!(
            "\"libraryfolders\" {{ \"1\" {{ \"path\" \"{}\" }} }}",
            other.path().display()
        ),
    )
    .unwrap();
    common::steam_game(other.path(), "1091500", "Cyberpunk 2077");
    write_settings(
        other.path(),
        "steamuser",
        r#"{"data":[
        {"group_name":"/graphics/dynamicresolution","options":[
            {"name":"DLSS","type":"string_list","value":"Quality"}
        ]}
    ]}"#,
    );

    // When all Steam libraries are scanned.
    let games = steam::gather_game_info(root.path()).unwrap();

    // Then settings come from the game's library, not the main library's prefix.
    assert_eq!(
        games[0].dlss.as_ref().unwrap().super_resolution,
        DlssStatus::Enabled
    );
}

#[test]
fn custom_prefix_launch_options_do_not_use_stale_default_settings() {
    // Given enabled settings in the default prefix and an explicit prefix override.
    let root = TempDir::new().unwrap();
    common::steam_game(root.path(), "1091500", "Cyberpunk 2077");
    write_settings(
        root.path(),
        "steamuser",
        r#"{"data":[
        {"group_name":"/graphics/dynamicresolution","options":[
            {"name":"DLSS","type":"string_list","value":"Quality"}
        ]}
    ]}"#,
    );
    fs::write(
        root.path().join("localconfig.vdf"),
        r#""UserLocalConfigStore" {
        "Software" { "Valve" { "Steam" { "apps" { "1091500" {
            "LaunchOptions" "STEAM_COMPAT_DATA_PATH=/custom/prefix %command%"
        } } } } }
    }"#,
    )
    .unwrap();

    // When the game is scanned.
    let games = steam::gather_game_info(root.path()).unwrap();

    // Then an unrelated default prefix cannot claim activation.
    assert_eq!(
        games[0].dlss.as_ref().unwrap().super_resolution,
        DlssStatus::Unknown
    );
}
