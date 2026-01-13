use protonbuddy_lib::steam::*;
use std::env;
use std::fs;
use tempfile::TempDir;

#[test]
fn test_detect_steam_path_standard() {
    let temp_home = TempDir::new().unwrap();
    let steam_path = temp_home.path().join(".local/share/Steam");
    fs::create_dir_all(steam_path.join("steamapps")).unwrap();
    env::set_var("HOME", temp_home.path());
    let result = detect_steam_path();
    assert_eq!(result, Some(steam_path));
}

#[test]
fn test_detect_steam_path_no_home() {
    env::remove_var("HOME");
    let result = detect_steam_path();
    assert_eq!(result, None);
}

#[test]
fn test_detect_steam_path_none_exist() {
    let temp_home = TempDir::new().unwrap();
    env::set_var("HOME", temp_home.path());
    let result = detect_steam_path();
    assert_eq!(result, None);
}

#[test]
fn test_detect_steam_path_partial() {
    let temp_home = TempDir::new().unwrap();
    // Create steam path but no steamapps
    let steam_path = temp_home.path().join(".steam/steam");
    fs::create_dir_all(&steam_path).unwrap();
    env::set_var("HOME", temp_home.path());
    let result = detect_steam_path();
    assert_eq!(result, None);
}

#[test]
fn test_detect_steam_path_data_directory() {
    let temp_dir = TempDir::new().unwrap();
    let data_steam_path = temp_dir.path().join("data/Steam");
    fs::create_dir_all(data_steam_path.join("steamapps")).unwrap();

    env::remove_var("HOME");

    let original_dir = env::current_dir().unwrap();
    env::set_current_dir(temp_dir.path()).unwrap();

    let result = detect_steam_path();
    assert!(result.is_some());
    let result_path = result.unwrap();
    assert_eq!(
        result_path.canonicalize().unwrap(),
        data_steam_path.canonicalize().unwrap()
    );

    env::set_current_dir(original_dir).unwrap();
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
    assert_eq!(options.get("10"), Some(&"-windowed".to_string()));
    assert_eq!(options.get("20"), Some(&"-fullscreen -w 1920 -h 1080".to_string()));
}

#[test]
fn test_parse_library_folders() {
    let temp_dir = TempDir::new().unwrap();
    let steamapps_dir = temp_dir.path().join("steamapps");
    fs::create_dir(&steamapps_dir).unwrap();
    let vdf_path = steamapps_dir.join("libraryfolders.vdf");
    let vdf_content = r#"
"libraryfolders"
{
    "0"
    {
        "path" "/path/to/steam"
    }
    "1"
    {
        "path" "/another/path"
    }
}
"#;
    fs::write(&vdf_path, vdf_content).unwrap();

    let result = parse_library_folders(&temp_dir.path().to_path_buf()).unwrap();
    assert_eq!(result.len(), 2);
    assert!(result.contains(&std::path::PathBuf::from("/path/to/steam")));
    assert!(result.contains(&std::path::PathBuf::from("/another/path")));
}

#[test]
fn test_parse_app_manifest() {
    let temp_dir = TempDir::new().unwrap();
    let acf_path = temp_dir.path().join("appmanifest_123.acf");
    let acf_content = r#"
"AppState"
{
    "appid" "123"
    "name" "Test Game"
    "installdir" "TestGame"
}
"#;
    fs::write(&acf_path, acf_content).unwrap();

    let result = parse_app_manifest(&acf_path).unwrap();
    assert_eq!(result.id, "123");
    assert_eq!(result.name, "Test Game");
    assert_eq!(result.path, "TestGame");
}