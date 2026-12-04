use protonbuddy_lib::steam::context::SteamContext;
use protonbuddy_lib::steam::*;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

// TempDir owns every test resource beneath the caller's exported TMPDIR.
fn root(path: &Path) -> PathBuf {
    fs::create_dir_all(path.join("steamapps/common")).unwrap();
    path.to_path_buf()
}

#[test]
fn test_detect_steam_path_standard() {
    // Given an isolated home with a standard Steam installation.
    let home = TempDir::new().unwrap();
    let steam = root(&home.path().join(".local/share/Steam"));
    // When discovery receives that home explicitly.
    let found = SteamContext::discover(std::slice::from_ref(&steam), None)
        .unwrap()
        .unwrap();
    // Then it selects the real installation.
    assert_eq!(found.installation.root(), steam);
}

#[test]
fn test_detect_steam_path_no_home() {
    // Given no candidate roots, without mutating process-global HOME.
    // When discovery runs.
    let result = SteamContext::discover(&[], None).unwrap();
    // Then there is no installation.
    assert!(result.is_none());
}

#[test]
fn test_detect_steam_path_none_exist() {
    // Given an isolated home with no Steam.
    let home = TempDir::new().unwrap();
    // When its missing root is discovered.
    let result = SteamContext::discover(&[home.path().join(".steam/steam")], None).unwrap();
    // Then no installation is invented.
    assert!(result.is_none());
}

#[test]
fn test_detect_steam_path_partial() {
    // Given a Steam directory without steamapps.
    let home = TempDir::new().unwrap();
    let steam = home.path().join(".steam/steam");
    fs::create_dir_all(&steam).unwrap();
    // When the explicit candidate is inspected.
    let result = SteamContext::discover(&[steam], None).unwrap();
    // Then the incomplete installation is not selected.
    assert!(result.is_none());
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
    let result = parse_launch_options(fixture_path);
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
    let result = parse_library_folders(steam_path).unwrap();
    // Should include the fixture path itself since libraryfolders.vdf exists
    assert!(result.contains(&steam_path.to_path_buf()));
}

#[test]
fn test_parse_app_manifest() {
    let acf_path = std::path::Path::new("tests/fixtures/appmanifest_2379780.acf");
    let result = parse_app_manifest(acf_path).unwrap();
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
    // Given explicitly injected sanitized fixtures in a real Steam layout.
    let temp = TempDir::new().unwrap();
    let steam = root(temp.path());
    let config = steam.join("userdata/12345/config");
    fs::create_dir_all(&config).unwrap();
    fs::copy(
        "tests/fixtures/appmanifest_2379780.acf",
        steam.join("steamapps/appmanifest_2379780.acf"),
    )
    .unwrap();
    fs::copy(
        "tests/fixtures/localconfig.vdf",
        config.join("localconfig.vdf"),
    )
    .unwrap();
    // When the compatibility scan runs.
    let games = gather_game_info(&steam).unwrap();
    // Then manifest and that account's metadata are enriched as before.
    let game = games.iter().find(|g| g.id == "2379780").unwrap();
    assert_eq!(game.name, "Balatro");
    assert_eq!(game.size_on_disk, Some(85164047));
    assert_eq!(game.state_flags, Some(4));
    assert_eq!(
        game.launch_options.as_deref(),
        Some("mangohud gameperformance %COMMAND% -vulkan")
    );
    assert_eq!(game.playtime_minutes, Some(60));
}

#[cfg(target_os = "macos")]
#[test]
fn test_macos_support() {
    assert!(is_macos());
    let paths = macos_steam_candidate_paths();
    assert!(!paths.is_empty());

    let _games = test_gather_macos_games().expect("Should run on macOS");
}

#[test]
fn library_filter_hides_proton_runtimes_and_godot_by_name() {
    assert!(looks_like_steam_tool("Proton 11.0"));
    assert!(looks_like_steam_tool("Steam Linux Runtime 3.0 (sniper)"));
    assert!(looks_like_steam_tool("Godot Engine"));
    assert!(!looks_like_steam_tool("Balatro"));
    assert!(!include_in_games_library("Proton 11.0", Some("tool")));
    assert!(!include_in_games_library("Proton 11.0", None));
    assert!(!include_in_games_library("Godot Engine", Some("game")));
    assert!(include_in_games_library("Balatro", Some("game")));
    assert!(include_in_games_library("Balatro", None));
    assert!(!include_in_games_library("Balatro", Some("tool")));
    // Trust Steam when it types a similarly named title as a real game.
    assert!(include_in_games_library("Proton Ball", Some("game")));
}

#[test]
fn scan_excludes_proton_runtime_even_without_appinfo_types() {
    // Given manifests for a real game plus Proton/runtime tooling and no appinfo.vdf.
    let temp = TempDir::new().unwrap();
    let steam = root(temp.path());
    fs::write(
        steam.join("steamapps/appmanifest_2379780.acf"),
        r#""AppState" { "appid" "2379780" "name" "Balatro" "installdir" "Balatro" }"#,
    )
    .unwrap();
    fs::write(
        steam.join("steamapps/appmanifest_2805730.acf"),
        r#""AppState" { "appid" "2805730" "name" "Proton 11.0" "installdir" "Proton 11.0" }"#,
    )
    .unwrap();
    fs::write(
        steam.join("steamapps/appmanifest_1628350.acf"),
        r#""AppState" { "appid" "1628350" "name" "Steam Linux Runtime 3.0 (sniper)" "installdir" "SteamLinuxRuntime_sniper" }"#,
    )
    .unwrap();
    fs::write(
        steam.join("steamapps/appmanifest_404790.acf"),
        r#""AppState" { "appid" "404790" "name" "Godot Engine" "installdir" "Godot" }"#,
    )
    .unwrap();
    // When the library is scanned without app type metadata.
    let games = gather_game_info(&steam).unwrap();
    // Then only the playable game remains.
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].name, "Balatro");
}

#[test]
fn rejects_truncated_manifests_instead_of_extracting_regex_fields() {
    // Given a truncated manifest whose required quoted fields still exist.
    let temp = TempDir::new().unwrap();
    let file = temp.path().join("bad.acf");
    fs::write(
        &file,
        r#""AppState" { "appid" "42" "name" "Partial" "installdir" "Partial""#,
    )
    .unwrap();
    // When it is parsed.
    let result = parse_app_manifest(&file);
    // Then incomplete structure is not reported as a valid installation.
    assert!(result.is_err());
}

#[test]
fn cli_no_steam_is_one_empty_document_in_both_scan_paths() {
    // Given a private child HOME/XDG with no Steam, including existing fixtures in cwd.
    let temp = TempDir::new().unwrap();
    let data = temp.path().join("data");
    fs::create_dir_all(data.join("protonbuddy")).unwrap();
    for flags in [
        vec!["scan", "--json"],
        vec!["scan", "--json", "--force-refresh"],
    ] {
        // When the actual CLI invokes either production scan path.
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_protonbuddy-cli"))
            .args(flags)
            .env("HOME", temp.path())
            .env("XDG_DATA_HOME", &data)
            .env("XDG_CONFIG_HOME", temp.path().join("config"))
            .env("XDG_CACHE_HOME", temp.path().join("cache"))
            .output()
            .unwrap();
        // Then exactly one JSON document parses and contains no synthetic games.
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let games: Vec<protonbuddy_lib::models::Game> =
            serde_json::from_slice(&output.stdout).unwrap();
        assert!(games.is_empty());
    }
}
