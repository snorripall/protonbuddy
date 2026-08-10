use protonbuddy_lib::steam::*;
use std::env;
use std::fs;
use tempfile::TempDir;

#[test]
fn test_detect_steam_path_standard() {
    let temp_home = TempDir::new().unwrap();
    let steam_path = temp_home.path().join(".local/share/Steam");
    fs::create_dir_all(steam_path.join("steamapps")).unwrap();
    unsafe {
        env::set_var("HOME", temp_home.path());
    }
    let result = detect_steam_path();
    assert_eq!(result, Some(steam_path));
}

#[test]
fn test_detect_steam_path_no_home() {
    unsafe {
        env::remove_var("HOME");
    }
    let result = detect_steam_path();
    assert_eq!(result, None);
}

#[test]
fn test_detect_steam_path_none_exist() {
    let temp_home = TempDir::new().unwrap();
    unsafe {
        env::set_var("HOME", temp_home.path());
    }
    let result = detect_steam_path();
    assert_eq!(result, None);
}

#[test]
fn test_detect_steam_path_partial() {
    let temp_home = TempDir::new().unwrap();
    // Create steam path but no steamapps
    let steam_path = temp_home.path().join(".steam/steam");
    fs::create_dir_all(&steam_path).unwrap();
    unsafe {
        env::set_var("HOME", temp_home.path());
    }
    let result = detect_steam_path();
    assert_eq!(result, None);
}

#[test]
fn test_find_localconfig_files() {
    let temp_dir = TempDir::new().unwrap();
    let steam_path = temp_dir.path();
    let userdata_path = steam_path.join("userdata");
    let user_dir = userdata_path.join("12345");
    let config_dir = user_dir.join("config");
    fs::create_dir_all(&config_dir).unwrap();

    let localconfig_path = config_dir.join("localconfig.vdf");
    fs::write(&localconfig_path, r#""UserLocalConfigStore"{}"#).unwrap();

    let result = find_localconfig_files(steam_path).unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0], localconfig_path);
}

#[test]
fn test_parse_launch_options() {
    let fixture_path = std::path::Path::new("tests/fixtures/localconfig.vdf");
    let result = parse_launch_options(&fixture_path);
    assert!(result.is_ok());
    let options = result.unwrap();
    assert_eq!(
        options.get("2379780"),
        Some(&"mangohud gameperformance %COMMAND% -vulkan".to_string())
    );
}

#[test]
fn test_parse_library_folders() {
    let steam_path = std::path::Path::new("tests/fixtures");
    let result = parse_library_folders(&steam_path).unwrap();
    // Should include the fixture path itself since libraryfolders.vdf exists
    assert!(result.contains(&steam_path.to_path_buf()));
}

#[test]
fn test_parse_app_manifest() {
    let acf_path = std::path::Path::new("tests/fixtures/appmanifest_2379780.acf");
    let result = parse_app_manifest(&acf_path).unwrap();
    assert_eq!(result.id, "2379780");
    assert_eq!(result.name, "Balatro");
    assert_eq!(result.path, "Balatro");
    assert_eq!(result.size_on_disk, Some(85164047));
    assert_eq!(result.state_flags, Some(4));
    assert_eq!(result.buildid, Some(17459173));
    assert_eq!(result.bytes_downloaded, Some(65415008));
    assert_eq!(result.bytes_to_download, Some(65415008));
}

#[test]
fn test_gather_game_info_unified() {
    let steam_path = std::path::Path::new("tests/fixtures");
    let result = gather_game_info(&steam_path).unwrap();

    // Should find the ACF file and enrich with VDF data
    assert!(!result.is_empty());
    let game = result.iter().find(|g| g.id == "2379780").unwrap();

    // ACF data
    assert_eq!(game.name, "Balatro");
    assert_eq!(game.size_on_disk, Some(85164047));
    assert_eq!(game.state_flags, Some(4));

    // VDF enrichment (from localconfig.vdf)
    assert_eq!(
        game.launch_options,
        Some("mangohud gameperformance %COMMAND% -vulkan".to_string())
    );
    assert!(game.playtime_minutes.is_some());
}

#[cfg(target_os = "macos")]
#[test]
fn test_macos_support() {
    assert!(is_macos());
    let paths = macos_steam_candidate_paths();
    assert!(!paths.is_empty());

    let _games = test_gather_macos_games().expect("Should run on macOS");
}
