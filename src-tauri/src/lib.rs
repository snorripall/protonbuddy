use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::env;
use std::path::PathBuf;
use std::process::Command;
#[macro_use]
extern crate lazy_static;

#[derive(serde::Serialize, serde::Deserialize)]
struct Game {
    id: String,
    name: String,
    path: String,
}

#[derive(serde::Deserialize)]
struct LibraryFolder {
    path: String,
}

#[derive(serde::Deserialize)]
struct LibraryFolders {
    #[serde(flatten)]
    folders: HashMap<String, LibraryFolder>,
}

#[derive(serde::Deserialize)]
struct AppManifest {
    appid: String,
    name: String,
    installdir: String,
}

#[derive(Debug)]
struct SystemInfo {
    has_gamemode: bool,
    has_mangohud: bool,
}

lazy_static! {
    static ref GAME_OPTIMIZATIONS: HashMap<u32, &'static str> = {
        let mut m = HashMap::new();
        // Example: Game ID 12345 needs windowed mode
        m.insert(12345, "-windowed -w 1920 -h 1080");
        // Add more based on research
        m
    };
}

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[tauri::command]
fn scan_games() -> Result<Vec<Game>, String> {
    let steam_path = detect_steam_path().ok_or("Steam path not found".to_string())?;
    let libraries = parse_library_folders(&steam_path)
        .map_err(|e| format!("Failed to parse library folders: {}", e))?;
    let mut games = Vec::new();
    for lib in libraries {
        let app_dir = lib.join("steamapps");
        let entries = std::fs::read_dir(&app_dir)
            .map_err(|e| format!("Failed to read steamapps dir: {}", e))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("Failed to read entry: {}", e))?;
            if let Some(ext) = entry.path().extension() {
                if ext == "acf" {
                    match parse_app_manifest(&entry.path()) {
                        Ok(game) => games.push(game),
                        Err(e) => {
                            eprintln!("Failed to parse ACF {}: {}", entry.path().display(), e)
                        }
                    }
                }
            }
        }
    }
    Ok(games)
}

fn detect_steam_path() -> Option<PathBuf> {
    let home = env::var("HOME").ok()?;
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

fn parse_vdf<T: DeserializeOwned>(path: &PathBuf) -> Result<T, Box<dyn std::error::Error>> {
    let data = std::fs::read_to_string(path)?;
    Ok(keyvalues_serde::from_str(&data)?)
}

fn parse_library_folders(steam_path: &PathBuf) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let vdf_path = steam_path.join("steamapps/libraryfolders.vdf");
    let folders: LibraryFolders = parse_vdf(&vdf_path)?;
    Ok(folders
        .folders
        .values()
        .map(|f| PathBuf::from(&f.path))
        .collect())
}

fn parse_app_manifest(acf_path: &PathBuf) -> Result<Game, Box<dyn std::error::Error>> {
    let manifest: AppManifest = parse_vdf(acf_path)?;
    Ok(Game {
        id: manifest.appid,
        name: manifest.name,
        path: manifest.installdir,
    })
}

fn get_system_info() -> SystemInfo {
    let has_gamemode = Command::new("which").arg("gamemoded").output().is_ok();
    let has_mangohud = Command::new("which").arg("mangohud").output().is_ok();
    SystemInfo {
        has_gamemode,
        has_mangohud,
    }
}

#[tauri::command]
fn optimize_game(game_id: String) -> Result<String, String> {
    let game_id_num: u32 = game_id.parse().map_err(|_| "Invalid game ID".to_string())?;
    let system_info = get_system_info();
    let mut params = Vec::new();

    // Game-specific optimizations
    if let Some(specific) = GAME_OPTIMIZATIONS.get(&game_id_num) {
        params.push(specific.to_string());
    }

    // General optimizations
    if system_info.has_gamemode {
        params.insert(0, "gamemoderun".to_string());
    }
    if system_info.has_mangohud {
        params.push("mangohud".to_string());
    }

    Ok(params.join(" "))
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
}

#[cfg(test)]
mod vdf_tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_parse_vdf_simple() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.vdf");
        let vdf_content = r#"
"Test"
{
    "key" "value"
}
"#;
        fs::write(&file_path, vdf_content).unwrap();

        #[derive(serde::Deserialize, Debug, PartialEq)]
        struct TestStruct {
            key: String,
        }

        let result: TestStruct = parse_vdf(&file_path).unwrap();
        assert_eq!(result.key, "value");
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![greet, scan_games, optimize_game])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
