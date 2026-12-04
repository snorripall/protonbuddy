use crate::models::Game;
use new_vdf_parser::appinfo_vdf_parser::open_appinfo_vdf;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub mod context;
mod discovery;
pub mod prefix;
mod scan;

pub use scan::gather_game_info;

pub fn detect_steam_path() -> Option<PathBuf> {
    match context::SteamContext::current() {
        Ok(Some(context)) => Some(context.installation.root().to_path_buf()),
        Ok(None) | Err(_) => None,
    }
}

pub fn parse_library_folders(
    steam_path: &Path,
) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    Ok(context::library_paths(steam_path)?)
}

/// Reads appinfo.vdf and returns a map of app IDs to their types
/// App types: "game", "dlc", "tool", "software", "video", etc.
pub fn get_app_types(
    steam_path: &Path,
) -> Result<HashMap<String, String>, Box<dyn std::error::Error>> {
    let appinfo_path = steam_path.join("appcache/appinfo.vdf");
    if !appinfo_path.exists() {
        return Ok(HashMap::new());
    }

    // `new_vdf_parser::open_appinfo_vdf` panics on unknown magic / corrupt sections.
    // Catch that so a Steam format bump cannot abort the whole library scan.
    let appinfo_path_buf = appinfo_path.to_path_buf();
    let appinfo_data = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        open_appinfo_vdf(&appinfo_path_buf, Some(false))
    })) {
        Ok(data) => data,
        Err(_) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Failed to parse Steam appinfo.vdf",
            )
            .into());
        }
    };
    let mut app_types = HashMap::new();

    if let Some(entries) = appinfo_data.get("entries").and_then(|v| v.as_array()) {
        for entry in entries {
            if let Some(appid) = entry.get("appid").and_then(|v| v.as_u64()) {
                let appid_str = appid.to_string();

                if let Some(common) = entry.get("common").and_then(|v| v.as_object())
                    && let Some(app_type) = common.get("type").and_then(|v| v.as_str())
                {
                    app_types.insert(appid_str, app_type.to_string());
                }
            }
        }
    }

    Ok(app_types)
}

/// Checks if an app type represents a game
/// Valid game types: "game", "demo", "beta"
/// Non-game types: "tool", "dlc", "software", "video", "hardware"
pub fn is_game_type(app_type: &str) -> bool {
    matches!(app_type.to_lowercase().as_str(), "game" | "demo" | "beta")
}

/// Exact titles that clutter a games library even when Steam marks them as `game`.
fn is_library_denylist_title(name: &str) -> bool {
    matches!(
        name.trim().to_lowercase().as_str(),
        "godot engine"
            | "blender"
            | "steamworks example"
            | "spacewar"
            | "steam controller configurator"
    )
}

/// Prefix heuristics for Steam tooling / runtimes when `appinfo.vdf` has no type.
/// Not applied when Steam explicitly types the app as a game/demo/beta.
pub fn looks_like_steam_tool(name: &str) -> bool {
    let name = name.trim().to_lowercase();
    if name.is_empty() {
        return false;
    }
    if is_library_denylist_title(&name) {
        return true;
    }
    const PREFIXES: &[&str] = &[
        "proton ",
        "proton-",
        "steam linux runtime",
        "steamworks common redistributables",
        "steam runtime",
        "steamvr",
    ];
    PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

/// Whether an installed Steam app should appear in the Games library.
///
/// Trust `appinfo.vdf` types when present (so a real game titled like "Proton …"
/// is kept). When types are missing, fall back to name heuristics for tooling.
/// A small exact denylist still hides known clutter even if typed as `game`.
pub fn include_in_games_library(name: &str, app_type: Option<&str>) -> bool {
    if is_library_denylist_title(name) {
        return false;
    }
    match app_type {
        Some(kind) => is_game_type(kind),
        None => !looks_like_steam_tool(name),
    }
}

pub fn parse_app_manifest(path: &Path) -> Result<Game, Box<dyn std::error::Error>> {
    #[derive(serde::Deserialize)]
    struct Manifest {
        appid: String,
        name: String,
        installdir: String,
        #[serde(rename = "SizeOnDisk")]
        size_on_disk: Option<u64>,
        #[serde(rename = "StateFlags")]
        state_flags: Option<u32>,
        #[serde(rename = "LastUpdated")]
        last_updated: Option<i64>,
        #[serde(rename = "LastPlayed")]
        last_played: Option<i64>,
        buildid: Option<u32>,
        #[serde(rename = "BytesDownloaded")]
        bytes_downloaded: Option<u64>,
        #[serde(rename = "BytesToDownload")]
        bytes_to_download: Option<u64>,
    }
    let manifest: Manifest = keyvalues_serde::from_str(&fs::read_to_string(path)?)?;
    if manifest.appid.parse::<u32>().is_err() {
        return Err(
            std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid Steam app ID").into(),
        );
    }
    Ok(Game {
        id: manifest.appid,
        name: manifest.name,
        path: manifest.installdir,
        size_on_disk: manifest.size_on_disk,
        state_flags: manifest.state_flags,
        last_updated: manifest.last_updated,
        launch_options: None,
        playtime_minutes: None,
        last_played: manifest.last_played,
        buildid: manifest.buildid,
        bytes_downloaded: manifest.bytes_downloaded,
        bytes_to_download: manifest.bytes_to_download,
        dlss: None,
        provider: "steam".to_string(),
    })
}

pub fn find_localconfig_files(
    steam_path: &Path,
) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let userdata_path = steam_path.join("userdata");
    let mut config_files = Vec::new();

    if !userdata_path.exists() {
        return Ok(config_files);
    }

    for entry in fs::read_dir(&userdata_path)? {
        let entry = entry?;
        let user_dir = entry.path();
        if user_dir.is_dir() {
            let config_file = user_dir.join("config/localconfig.vdf");
            if config_file.exists() {
                config_files.push(config_file);
            }
        }
    }

    Ok(config_files)
}

#[derive(Debug)]
pub struct GameMetadata {
    pub launch_options: Option<String>,
    pub playtime_minutes: Option<u32>,
    pub last_played: Option<i64>,
}

pub fn parse_game_metadata(
    config_file: &Path,
) -> Result<HashMap<String, GameMetadata>, Box<dyn std::error::Error>> {
    #[derive(Default, serde::Deserialize)]
    struct Config {
        #[serde(rename = "Software", alias = "software", default)]
        software: Software,
    }
    #[derive(Default, serde::Deserialize)]
    struct Software {
        #[serde(rename = "Valve", alias = "valve", default)]
        valve: Valve,
    }
    #[derive(Default, serde::Deserialize)]
    struct Valve {
        #[serde(rename = "Steam", alias = "steam", default)]
        steam: Steam,
    }
    #[derive(Default, serde::Deserialize)]
    struct Steam {
        #[serde(default)]
        apps: HashMap<String, App>,
    }
    #[derive(serde::Deserialize)]
    struct App {
        #[serde(rename = "LaunchOptions")]
        launch_options: Option<String>,
        #[serde(rename = "Playtime")]
        playtime: Option<u32>,
        #[serde(rename = "LastPlayed")]
        last_played: Option<i64>,
    }
    let config: Config = keyvalues_serde::from_str(&fs::read_to_string(config_file)?)?;
    Ok(config
        .software
        .valve
        .steam
        .apps
        .into_iter()
        .map(|(id, app)| {
            (
                id,
                GameMetadata {
                    launch_options: app.launch_options,
                    playtime_minutes: app.playtime.map(|seconds| seconds / 60),
                    last_played: app.last_played,
                },
            )
        })
        .collect())
}

// Keep the old function for backward compatibility
pub fn parse_launch_options(
    config_file: &Path,
) -> Result<std::collections::HashMap<String, String>, Box<dyn std::error::Error>> {
    let metadata = parse_game_metadata(config_file)?;
    Ok(metadata
        .into_iter()
        .filter_map(|(id, meta)| meta.launch_options.map(|opts| (id, opts)))
        .collect())
}

pub fn is_macos() -> bool {
    cfg!(target_os = "macos")
}

pub fn macos_steam_candidate_paths() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(home).join("Library/Application Support/Steam"));
    }

    candidates
}

/// TESTING ONLY: For cross-platform testing on macOS.
/// Do NOT use in production. Scans candidate macOS Steam paths
/// and aggregates games using gather_game_info.
/// Logs warnings for invalid paths.
pub fn test_gather_macos_games() -> Result<Vec<Game>, Box<dyn std::error::Error>> {
    if !is_macos() {
        return Err("macOS-only function".into());
    }

    let mut all_games: Vec<Game> = vec![];

    let candidates = macos_steam_candidate_paths();

    for candidate in candidates {
        if candidate.exists() && candidate.join("steamapps").exists() {
            match gather_game_info(&candidate) {
                Ok(games) => all_games.extend(games),
                Err(e) => eprintln!("Failed to gather from {}: {}", candidate.display(), e),
            }
        } else {
            eprintln!("Invalid macOS Steam candidate: {}", candidate.display());
        }
    }

    // Dedup by id
    let unique: HashMap<String, Game> = all_games.into_iter().map(|g| (g.id.clone(), g)).collect();
    let mut unique_games: Vec<Game> = unique.into_values().collect();
    unique_games.sort_by_key(|g| g.id.clone());

    Ok(unique_games)
}
