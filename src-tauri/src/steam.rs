use crate::models::Game;
use new_vdf_parser::appinfo_vdf_parser::open_appinfo_vdf;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn tolerant_from_str<T: serde::de::DeserializeOwned>(s: &str) -> Result<T, keyvalues_serde::Error> {
    let s = s.trim();
    match keyvalues_serde::from_str(s) {
        Ok(t) => Ok(t),
        Err(_) => {
            // For large files, try a different approach - wrap in braces
            let wrapped = format!("{{{}\n}}", s);
            match keyvalues_serde::from_str(&wrapped) {
                Ok(t) => Ok(t),
                Err(_) => {
                    // Fall back to character-by-character trimming
                    let mut chars: Vec<char> = s.chars().collect();
                    loop {
                        if chars.is_empty() {
                            return Err(keyvalues_serde::Error::TrailingTokens);
                        }
                        chars.pop();
                        let s_trim: String = chars.iter().collect();
                        if let Ok(t) = keyvalues_serde::from_str(&s_trim) {
                            return Ok(t);
                        }
                    }
                }
            }
        }
    }
}

pub fn detect_steam_path() -> Option<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(home) = std::env::var("HOME") {
        candidates.extend(vec![
            PathBuf::from(&home).join(".steam/steam"),
            PathBuf::from(&home).join(".local/share/Steam"),
            PathBuf::from(&home).join(".var/app/com.valvesoftware.Steam/data/Steam"),
            // macOS Steam path
            PathBuf::from(&home).join("Library/Application Support/Steam"),
        ]);
    }

    candidates.push(PathBuf::from("/snap/steam/common/.steam/steam"));

    candidates
        .into_iter()
        .find(|path| path.exists() && path.join("steamapps").exists())
}

pub fn parse_library_folders(
    steam_path: &Path,
) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let vdf_path = steam_path.join("steamapps/libraryfolders.vdf");
    if !vdf_path.exists() {
        // If no libraryfolders.vdf, just return the main Steam directory
        return Ok(vec![steam_path.to_path_buf()]);
    }

    let content = fs::read_to_string(vdf_path)?;
    let mut paths = Vec::new();

    // Use regex to extract paths from the VDF file
    let path_re = regex::Regex::new(r#""path"\s*"([^"]+)""#)?;
    for cap in path_re.captures_iter(&content) {
        if let Some(path_match) = cap.get(1) {
            paths.push(PathBuf::from(path_match.as_str()));
        }
    }

    // Always include the main Steam directory (if not already present)
    // Use canonical paths to handle symlinks
    let main_path = steam_path.to_path_buf();
    let main_canonical = main_path
        .canonicalize()
        .unwrap_or_else(|_| main_path.clone());
    let paths_canonical: Vec<PathBuf> = paths
        .iter()
        .map(|p| p.canonicalize().unwrap_or_else(|_| p.clone()))
        .collect();

    if !paths_canonical.contains(&main_canonical) {
        paths.push(main_path);
    }

    Ok(paths)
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

    let appinfo_data = open_appinfo_vdf(&appinfo_path, Some(false));
    let mut app_types = HashMap::new();

    if let Some(entries) = appinfo_data.get("entries").and_then(|v| v.as_array()) {
        for entry in entries {
            if let Some(appid) = entry.get("appid").and_then(|v| v.as_u64()) {
                let appid_str = appid.to_string();

                if let Some(common) = entry.get("common").and_then(|v| v.as_object()) {
                    if let Some(app_type) = common.get("type").and_then(|v| v.as_str()) {
                        app_types.insert(appid_str, app_type.to_string());
                    }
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

pub fn parse_app_manifest(path: &Path) -> Result<Game, Box<dyn std::error::Error>> {
    let content = fs::read_to_string(path)?;

    // Extract key fields using regex since VDF parsing is failing
    // Using (?i) flag for case-insensitive matching to handle different Steam versions
    let id = regex::Regex::new(r#"(?i)"appid"\s*"([^"]*)"#)?
        .captures(&content)
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or("No appid found")?;

    let name = regex::Regex::new(r#"(?i)"name"\s*"([^"]*)"#)?
        .captures(&content)
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or("No name found")?;

    let path_str = regex::Regex::new(r#"(?i)"installdir"\s*"([^"]*)"#)?
        .captures(&content)
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str().to_string())
        .ok_or("No installdir found")?;

    // Extract optional fields
    let size_on_disk = regex::Regex::new(r#"(?i)"SizeOnDisk"\s*"(\d+)""#)?
        .captures(&content)
        .and_then(|cap| cap.get(1))
        .and_then(|m| m.as_str().parse().ok());

    let state_flags = regex::Regex::new(r#"(?i)"StateFlags"\s*"(\d+)""#)?
        .captures(&content)
        .and_then(|cap| cap.get(1))
        .and_then(|m| m.as_str().parse().ok());

    let last_updated = regex::Regex::new(r#"(?i)"LastUpdated"\s*"(\d+)""#)?
        .captures(&content)
        .and_then(|cap| cap.get(1))
        .and_then(|m| m.as_str().parse().ok());

    let last_played_acf = regex::Regex::new(r#"(?i)"LastPlayed"\s*"(\d+)""#)?
        .captures(&content)
        .and_then(|cap| cap.get(1))
        .and_then(|m| m.as_str().parse().ok());

    // Extract additional ACF fields
    let buildid = regex::Regex::new(r#"(?i)"buildid"\s*"(\d+)""#)?
        .captures(&content)
        .and_then(|cap| cap.get(1))
        .and_then(|m| m.as_str().parse().ok());

    let bytes_downloaded = regex::Regex::new(r#"(?i)"BytesDownloaded"\s*"(\d+)""#)?
        .captures(&content)
        .and_then(|cap| cap.get(1))
        .and_then(|m| m.as_str().parse().ok());

    let bytes_to_download = regex::Regex::new(r#"(?i)"BytesToDownload"\s*"(\d+)""#)?
        .captures(&content)
        .and_then(|cap| cap.get(1))
        .and_then(|m| m.as_str().parse().ok());

    Ok(Game {
        id,
        name,
        path: path_str,
        size_on_disk,
        state_flags,
        last_updated,
        launch_options: None,   // Will be filled from localconfig.vdf
        playtime_minutes: None, // Will be filled from localconfig.vdf
        last_played: last_played_acf,
        buildid,
        bytes_downloaded,
        bytes_to_download,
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
) -> Result<std::collections::HashMap<String, GameMetadata>, Box<dyn std::error::Error>> {
    let content = fs::read_to_string(config_file)?;
    let mut game_metadata = std::collections::HashMap::new();

    // Extract the Software/Valve/Steam/apps section
    if let Some(software_start) = content.find("\"Software\"") {
        if let Some(apps_start) = content[software_start..].find("\"apps\"") {
            let apps_start = software_start + apps_start;
            if let Some(apps_block_start) = content[apps_start..].find('{') {
                let apps_block_start = apps_start + apps_block_start;
                let apps_content = &content[apps_block_start..];

                // Find the matching closing brace for apps
                let mut brace_count = 0;
                let mut end_pos = None;
                for (i, c) in apps_content.chars().enumerate() {
                    match c {
                        '{' => brace_count += 1,
                        '}' => {
                            brace_count -= 1;
                            if brace_count == 0 {
                                end_pos = Some(apps_block_start + i + 1);
                                break;
                            }
                        }
                        _ => {}
                    }
                }

                if let Some(end_pos) = end_pos {
                    let apps_section = &content[apps_block_start..end_pos];

                    // Now parse individual app blocks within the apps section
                    let app_re =
                        regex::Regex::new(r#""(\d+)"\s*\{([^{}]*(?:\{[^{}]*\}[^{}]*)*)\}"#)?;
                    for cap in app_re.captures_iter(apps_section) {
                        let app_id = cap.get(1).unwrap().as_str();
                        let app_block = cap.get(2).unwrap().as_str();

                        let mut metadata = GameMetadata {
                            launch_options: None,
                            playtime_minutes: None,
                            last_played: None,
                        };

                        // Extract launch options
                        if let Some(options_cap) =
                            regex::Regex::new(r#""LaunchOptions"\s*"([^"]*)"#)?.captures(app_block)
                        {
                            metadata.launch_options =
                                Some(options_cap.get(1).unwrap().as_str().to_string());
                        }

                        // Extract playtime (convert from seconds to minutes)
                        if let Some(playtime_cap) =
                            regex::Regex::new(r#""Playtime"\s*"(\d+)""#)?.captures(app_block)
                        {
                            if let Ok(seconds) =
                                playtime_cap.get(1).unwrap().as_str().parse::<u32>()
                            {
                                metadata.playtime_minutes = Some(seconds / 60);
                            }
                        }

                        // Extract last played timestamp
                        if let Some(last_played_cap) =
                            regex::Regex::new(r#""LastPlayed"\s*"(\d+)""#)?.captures(app_block)
                        {
                            if let Ok(timestamp) =
                                last_played_cap.get(1).unwrap().as_str().parse::<i64>()
                            {
                                metadata.last_played = Some(timestamp);
                            }
                        }

                        game_metadata.insert(app_id.to_string(), metadata);
                    }
                }
            }
        }
    }

    Ok(game_metadata)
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

pub fn gather_game_info(steam_path: &Path) -> Result<Vec<Game>, Box<dyn std::error::Error>> {
    let mut games = Vec::new();

    // Get all Steam library folders (main + additional libraries)
    let library_paths = parse_library_folders(steam_path)?;

    // Collect ACF files from all library folders
    let mut acf_files: Vec<(PathBuf, PathBuf)> = Vec::new(); // (acf_path, library_path)

    for library_path in &library_paths {
        // Check for ACF files directly in the library path (fixtures)
        if let Ok(entries) = std::fs::read_dir(library_path) {
            for entry in entries.flatten() {
                if let Some(ext) = entry.path().extension() {
                    if ext == "acf" {
                        acf_files.push((entry.path(), library_path.clone()));
                    }
                }
            }
        }

        // Check steamapps subdirectory (real Steam installations)
        let steamapps_path = library_path.join("steamapps");
        if steamapps_path.exists() {
            if let Ok(entries) = std::fs::read_dir(&steamapps_path) {
                for entry in entries.flatten() {
                    if let Some(ext) = entry.path().extension() {
                        if ext == "acf" {
                            acf_files.push((entry.path(), library_path.clone()));
                        }
                    }
                }
            }
        }
    }

    // Get app types from appinfo.vdf to filter games from tools
    let app_types = get_app_types(steam_path).unwrap_or_default();

    // Parse ACF files to get basic game info
    for (acf_path, library_path) in &acf_files {
        match parse_app_manifest(acf_path) {
            Ok(mut game) => {
                // Filter by app type from appinfo.vdf
                if let Some(app_type) = app_types.get(&game.id) {
                    if !is_game_type(app_type) {
                        continue;
                    }
                }

                // Construct full path using the library where the game is installed
                let steamapps_path = library_path.join("steamapps");
                if steamapps_path.exists() {
                    let full_path = steamapps_path.join("common").join(&game.path);
                    game.path = full_path.to_string_lossy().to_string();
                }
                games.push(game);
            }
            Err(e) => eprintln!("Failed to parse ACF {}: {}", acf_path.display(), e),
        }
    }

    // Enrich games with metadata from localconfig files
    // Check both direct file (fixtures) and userdata subdirectory (real Steam)
    let mut config_files = Vec::new();

    // Check for direct localconfig.vdf (fixtures)
    let direct_config = steam_path.join("localconfig.vdf");
    if direct_config.exists() {
        config_files.push(direct_config);
    }

    // Also check userdata subdirectory (real Steam)
    let userdata_configs = find_localconfig_files(steam_path)?;
    config_files.extend(userdata_configs);

    for config_file in config_files {
        match parse_game_metadata(&config_file) {
            Ok(metadata) => {
                for game in &mut games {
                    if let Some(game_meta) = metadata.get(&game.id) {
                        game.launch_options = game_meta.launch_options.clone();
                        game.playtime_minutes = game_meta.playtime_minutes;
                        // Localconfig has more accurate last_played data
                        if game_meta.last_played.is_some() {
                            game.last_played = game_meta.last_played;
                        }
                    }
                }
            }
            Err(e) => eprintln!(
                "Failed to parse config file {}: {}",
                config_file.display(),
                e
            ),
        }
    }

    // Sort games by last_played (most recent first), then by name
    games.sort_by(|a, b| match (b.last_played, a.last_played) {
        (Some(b_time), Some(a_time)) => b_time.cmp(&a_time),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.name.cmp(&b.name),
    });

    Ok(games)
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
