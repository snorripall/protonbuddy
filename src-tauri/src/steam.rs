use crate::models::Game;
use keyvalues_serde;
use serde_json;
use std::fs;
use std::path::{Path, PathBuf};

pub fn detect_steam_path() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let candidates = vec![
        PathBuf::from(&home).join(".steam/steam"),
        PathBuf::from(&home).join(".local/share/Steam"),
        PathBuf::from(&home).join(".var/app/com.valvesoftware.Steam/data/Steam"),
        PathBuf::from("/snap/steam/common/.steam/steam"),
    ];
    candidates
        .into_iter()
        .find(|path| path.exists() && path.join("steamapps").exists())
}

pub fn parse_app_manifest(path: &Path) -> Result<Game, Box<dyn std::error::Error>> {
    let content = fs::read_to_string(path)?;
    let vdf: serde_json::Value = keyvalues_serde::from_str(&content)?;
    let app_state = vdf.get("AppState").ok_or("No AppState")?;
    let id = app_state
        .get("appid")
        .ok_or("No appid")?
        .as_str()
        .ok_or("appid not string")?
        .to_string();
    let name = app_state
        .get("name")
        .ok_or("No name")?
        .as_str()
        .ok_or("name not string")?
        .to_string();
    let path_str = app_state
        .get("installdir")
        .ok_or("No installdir")?
        .as_str()
        .ok_or("installdir not string")?
        .to_string();
    Ok(Game {
        id,
        name,
        path: path_str,
    })
}

pub fn parse_library_folders(
    steam_path: &PathBuf,
) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let vdf_path = steam_path.join("steamapps/libraryfolders.vdf");
    let content = fs::read_to_string(vdf_path)?;
    let vdf: serde_json::Value = keyvalues_serde::from_str(&content)?;
    let libraryfolders = vdf.get("libraryfolders").ok_or("No libraryfolders")?;
    let mut paths = Vec::new();
    if let Some(obj) = libraryfolders.as_object() {
        for (_key, value) in obj {
            if let Some(path_str) = value.get("path").and_then(|p| p.as_str()) {
                paths.push(PathBuf::from(path_str));
            }
        }
    }
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(result.contains(&PathBuf::from("/path/to/steam")));
        assert!(result.contains(&PathBuf::from("/another/path")));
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
}
