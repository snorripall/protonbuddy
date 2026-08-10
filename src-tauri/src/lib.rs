#[macro_use]
extern crate lazy_static;

pub mod config;
pub mod models;
pub mod optimization;
pub mod performance;
pub mod steam;
pub mod system;
pub mod utils;

#[cfg(feature = "tauri")]
use anyhow::Result;

#[cfg(feature = "tauri")]
// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg(feature = "tauri")]
#[tauri::command]
fn scan_games(force_refresh: bool) -> Result<Vec<models::Game>, String> {
    cli_scan_games_with_cache(force_refresh)
}

#[cfg(feature = "tauri")]
#[tauri::command]
fn optimize_game(game_id: String) -> Result<String, String> {
    cli_optimize_game(game_id)
}

#[cfg(feature = "tauri")]
#[tauri::command]
fn collect_performance_stats(game_id: String, params: String) -> Result<(), String> {
    use anyhow::Context;
    let game_id_num: u32 = game_id
        .parse()
        .context("Invalid game ID")
        .map_err(|e| e.to_string())?;
    let log_path = optimization::get_mangohud_log_path(game_id_num).map_err(|e| e.to_string())?;
    let log_content = performance::read_mangohud_log(&log_path).map_err(|e| e.to_string())?;
    let fps = performance::parse_mangohud_fps(&log_content)
        .ok_or_else(|| "Failed to parse FPS from log".to_string())?;
    let conn = performance::init_db().map_err(|e| e.to_string())?;
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    performance::insert_performance(&conn, game_id_num, timestamp, fps, &params, "")
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(feature = "tauri")]
#[tauri::command]
fn get_performance_history(game_id: String) -> Result<Vec<models::PerformanceEntry>, String> {
    let game_id_num: u32 = game_id.parse().map_err(|_| "Invalid game ID".to_string())?;
    let conn = performance::init_db().map_err(|e| e.to_string())?;
    performance::get_performance_history(&conn, game_id_num).map_err(|e| e.to_string())
}

#[cfg(feature = "tauri")]
#[tauri::command]
fn track_performance_changes(game_id: String) -> Result<Vec<String>, String> {
    let game_id_num: u32 = game_id.parse().map_err(|_| "Invalid game ID".to_string())?;
    let conn = performance::init_db().map_err(|e| e.to_string())?;
    let changes = performance::track_changes(&conn, game_id_num).map_err(|e| e.to_string())?;
    let changes_str = changes
        .into_iter()
        .map(|c| match c {
            models::Change::Regression(d) => format!("Regression: {:.2}", d),
            models::Change::Improvement(d) => format!("Improvement: {:.2}", d),
        })
        .collect();
    Ok(changes_str)
}

#[cfg(feature = "tauri")]
#[tauri::command]
fn save_game_configuration(
    game_id: String,
    toggles: models::GameConfigurationToggles,
    custom_env_vars: Vec<models::EnvVarEntry>,
    custom_wrappers: Vec<String>,
    custom_args: Vec<String>,
    launch_options: String,
) -> Result<(), String> {
    let conn = performance::init_db().map_err(|e| e.to_string())?;

    let config = models::GameConfiguration {
        game_id: game_id.clone(),
        toggles,
        custom_env_vars,
        custom_wrappers,
        custom_args,
        launch_options: launch_options.clone(),
        updated_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64,
    };

    performance::save_game_configuration(&conn, &config).map_err(|e| e.to_string())?;

    save_launch_options_to_vdf(game_id, launch_options)
}

#[cfg(feature = "tauri")]
#[tauri::command]
fn load_game_configuration(game_id: String) -> Result<Option<models::GameConfiguration>, String> {
    let conn = performance::init_db().map_err(|e| e.to_string())?;
    performance::load_game_configuration(&conn, &game_id).map_err(|e| e.to_string())
}

#[cfg(feature = "tauri")]
#[tauri::command]
fn check_launch_options_conflict(
    game_id: String,
    current_steam_options: String,
) -> Result<models::LaunchOptionsConflict, String> {
    let conn = performance::init_db().map_err(|e| e.to_string())?;

    let saved_config =
        performance::load_game_configuration(&conn, &game_id).map_err(|e| e.to_string())?;

    match saved_config {
        Some(config) => {
            let saved_options = config.launch_options;
            let has_conflict = saved_options != current_steam_options;

            Ok(models::LaunchOptionsConflict {
                has_conflict,
                saved_options,
                steam_options: current_steam_options,
            })
        }
        None => Ok(models::LaunchOptionsConflict {
            has_conflict: false,
            saved_options: String::new(),
            steam_options: current_steam_options,
        }),
    }
}

#[cfg(feature = "tauri")]
#[tauri::command]
fn save_launch_options(game_id: String, launch_options: String) -> Result<(), String> {
    save_launch_options_to_vdf(game_id, launch_options)
}

fn save_launch_options_to_vdf(game_id: String, launch_options: String) -> Result<(), String> {
    use std::fs;

    let steam_path =
        steam::detect_steam_path().ok_or_else(|| "Steam installation not found".to_string())?;

    let config_files = steam::find_localconfig_files(&steam_path)
        .map_err(|e| format!("Failed to find localconfig files: {}", e))?;

    if config_files.is_empty() {
        return Err("No localconfig.vdf files found".to_string());
    }

    let config_path = &config_files[0];

    let content = fs::read_to_string(config_path)
        .map_err(|e| format!("Failed to read localconfig.vdf: {}", e))?;

    let updated_content = update_launch_options_in_vdf(&content, &game_id, &launch_options)
        .map_err(|e| format!("Failed to update launch options: {}", e))?;

    config::write_vdf(&updated_content, config_path)
        .map_err(|e| format!("Failed to write localconfig.vdf: {}", e))?;

    Ok(())
}

fn update_launch_options_in_vdf(
    content: &str,
    game_id: &str,
    launch_options: &str,
) -> Result<String, String> {
    let software_start = content
        .find("\"Software\"")
        .ok_or_else(|| "Software section not found in VDF".to_string())?;

    let valve_start = content[software_start..]
        .find("\"Valve\"")
        .ok_or_else(|| "Valve section not found in VDF".to_string())?;
    let valve_start = software_start + valve_start;

    let steam_start = content[valve_start..]
        .find("\"Steam\"")
        .ok_or_else(|| "Steam section not found in VDF".to_string())?;
    let steam_start = valve_start + steam_start;

    let apps_start = content[steam_start..]
        .find("\"apps\"")
        .ok_or_else(|| "apps section not found in VDF".to_string())?;
    let apps_start = steam_start + apps_start;

    let apps_block_start = content[apps_start..]
        .find('{')
        .ok_or_else(|| "apps block start not found".to_string())?;
    let apps_block_start = apps_start + apps_block_start;

    let apps_content = &content[apps_block_start..];
    let mut brace_count = 0;
    let mut apps_block_end = None;

    for (i, c) in apps_content.chars().enumerate() {
        match c {
            '{' => brace_count += 1,
            '}' => {
                brace_count -= 1;
                if brace_count == 0 {
                    apps_block_end = Some(apps_block_start + i + 1);
                    break;
                }
            }
            _ => {}
        }
    }

    let apps_block_end = apps_block_end.ok_or_else(|| "Could not find end of apps block")?;

    let game_pattern = format!("\"{}\"", regex::escape(game_id));
    let game_re = regex::Regex::new(&game_pattern).map_err(|e| e.to_string())?;

    let apps_section = &content[apps_block_start..apps_block_end];

    let updated_apps_section = if game_re.is_match(apps_section) {
        update_existing_game_launch_options(apps_section, game_id, launch_options)?
    } else {
        add_new_game_launch_options(apps_section, game_id, launch_options)?
    };

    let mut result = String::with_capacity(content.len());
    result.push_str(&content[..apps_block_start]);
    result.push_str(&updated_apps_section);
    result.push_str(&content[apps_block_end..]);

    Ok(result)
}

fn update_existing_game_launch_options(
    apps_section: &str,
    game_id: &str,
    launch_options: &str,
) -> Result<String, String> {
    let game_pattern = format!(r#"\"{}\"\s*\{{"#, regex::escape(game_id));
    let game_re = regex::Regex::new(&game_pattern).map_err(|e| e.to_string())?;

    let game_match = game_re
        .find(apps_section)
        .ok_or_else(|| "Game block not found")?;

    let game_block_start = game_match.end();

    let game_content = &apps_section[game_block_start..];
    let mut brace_count = 1;
    let mut game_block_end = None;

    for (i, c) in game_content.chars().enumerate() {
        match c {
            '{' => brace_count += 1,
            '}' => {
                brace_count -= 1;
                if brace_count == 0 {
                    game_block_end = Some(game_block_start + i);
                    break;
                }
            }
            _ => {}
        }
    }

    let game_block_end = game_block_end.ok_or_else(|| "Could not find end of game block")?;
    let game_block = &apps_section[game_block_start..game_block_end];

    let launch_options_pattern = r#""LaunchOptions"\s*"[^"]*""#;
    let launch_options_re = regex::Regex::new(launch_options_pattern).map_err(|e| e.to_string())?;

    let updated_game_block = if launch_options_re.is_match(game_block) {
        let new_launch_options = format!("\"LaunchOptions\"\t\"{}\"", launch_options);
        launch_options_re
            .replace(game_block, new_launch_options.as_str())
            .to_string()
    } else {
        let mut new_block = game_block.to_string();
        let insert_pos = new_block.trim_end().len();
        new_block.insert_str(
            insert_pos,
            &format!("\n\t\t\t\t\"LaunchOptions\"\t\"{}\"", launch_options),
        );
        new_block
    };

    let mut result = String::with_capacity(apps_section.len());
    result.push_str(&apps_section[..game_block_start]);
    result.push_str(&updated_game_block);
    result.push_str(&apps_section[game_block_end..]);

    Ok(result)
}

fn add_new_game_launch_options(
    apps_section: &str,
    game_id: &str,
    launch_options: &str,
) -> Result<String, String> {
    let new_game_entry = format!(
        "\n\t\t\t\"{}\"\n\t\t\t{{\n\t\t\t\t\"LaunchOptions\"\t\"{}\"\n\t\t\t}}",
        game_id, launch_options
    );

    let insert_pos = apps_section.trim_end().len() - 1;

    let mut result = String::with_capacity(apps_section.len() + new_game_entry.len());
    result.push_str(&apps_section[..insert_pos]);
    result.push_str(&new_game_entry);
    result.push_str(&apps_section[insert_pos..]);

    Ok(result)
}

#[cfg(feature = "tauri")]
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() -> Result<()> {
    use tracing::info;

    // Wayland/GDK workarounds for Linux
    // Fixes "Error 71 (Protocol error) dispatching to Wayland display"
    #[cfg(target_os = "linux")]
    {
        // Disable DMA-BUF renderer to fix WebKitGTK issues with NVIDIA and some Wayland compositors
        if std::env::var("WEBKIT_DISABLE_DMABUF_RENDERER").is_err() {
            unsafe {
                std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
            }
        }
        // Disable compositing mode for additional stability
        if std::env::var("WEBKIT_DISABLE_COMPOSITING_MODE").is_err() {
            unsafe {
                std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
            }
        }
        // NVIDIA-specific: disable explicit sync to prevent crashes
        if std::env::var("__NV_DISABLE_EXPLICIT_SYNC").is_err() {
            unsafe {
                std::env::set_var("__NV_DISABLE_EXPLICIT_SYNC", "1");
            }
        }
    }

    // Set up tracing
    let log_path = dirs::data_dir()
        .ok_or_else(|| anyhow::anyhow!("Failed to get data directory"))?
        .join("protonbuddy")
        .join("logs")
        .join("backend.log");
    std::fs::create_dir_all(log_path.parent().unwrap())?;
    let file = std::fs::File::create(log_path)?;
    tracing_subscriber::fmt().with_writer(file).init();

    info!("Starting ProtonBuddy backend");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_http::init())
        .invoke_handler(tauri::generate_handler![
            greet,
            scan_games,
            optimize_game,
            collect_performance_stats,
            get_performance_history,
            track_performance_changes,
            save_launch_options,
            save_game_configuration,
            load_game_configuration,
            check_launch_options_conflict
        ])
        .run(tauri::generate_context!())
        .map_err(|e| anyhow::anyhow!("Tauri error: {}", e))?;
    Ok(())
}

// Stub run function for non-tauri builds (CLI only)
#[cfg(not(feature = "tauri"))]
pub fn run() -> anyhow::Result<()> {
    // This should not be called in CLI mode - the CLI has its own main function
    Err(anyhow::anyhow!(
        "run() is not available in CLI mode. Use the CLI binary instead."
    ))
}

pub fn cli_scan_games() -> Result<Vec<models::Game>, String> {
    cli_scan_games_with_cache(false)
}

/// Scan for games without using cache - always returns fresh data
/// Used by CLI to show current game list
pub fn cli_scan_games_fresh() -> Result<Vec<models::Game>, String> {
    let steam_path = steam::detect_steam_path();
    let games = if let Some(steam_path) = steam_path {
        steam::gather_game_info(&steam_path)
            .map_err(|e| format!("Failed to gather game info: {}", e))?
    } else {
        // Fall back to fixtures for development/testing
        println!("No Steam installation found, using test fixtures...");
        let fixtures_path = std::path::Path::new("tests/fixtures");
        if fixtures_path.exists() {
            steam::gather_game_info(fixtures_path)
                .map_err(|e| format!("Failed to gather game info from fixtures: {}", e))?
        } else {
            return Err("Steam path not found and no test fixtures available".to_string());
        }
    };

    // Update cache in background for GUI
    let games_for_cache = games.clone();
    std::thread::spawn(move || {
        if let Ok(conn) = performance::init_db() {
            if let Err(e) = performance::save_games_cache(&conn, &games_for_cache) {
                eprintln!("Warning: Failed to save games cache: {}", e);
            }
        }
    });

    Ok(games)
}

pub fn cli_scan_games_with_cache(force_refresh: bool) -> Result<Vec<models::Game>, String> {
    // Always do a fresh scan to get filtered results
    // Cache is updated in background for other components that might need it
    let steam_path = steam::detect_steam_path();
    let games = if let Some(steam_path) = steam_path {
        steam::gather_game_info(&steam_path)
            .map_err(|e| format!("Failed to gather game info: {}", e))?
    } else {
        // Fall back to fixtures for development/testing
        println!("No Steam installation found, using test fixtures...");
        let fixtures_path = std::path::Path::new("tests/fixtures");
        if fixtures_path.exists() {
            steam::gather_game_info(fixtures_path)
                .map_err(|e| format!("Failed to gather game info from fixtures: {}", e))?
        } else {
            return Err("Steam path not found and no test fixtures available".to_string());
        }
    };

    // Update cache in background for other operations
    let games_for_cache = games.clone();
    std::thread::spawn(move || {
        if let Ok(conn) = performance::init_db() {
            if let Err(e) = performance::save_games_cache(&conn, &games_for_cache) {
                eprintln!("Warning: Failed to save games cache: {}", e);
            }
        }
    });

    Ok(games)
}

fn update_games_cache() -> Result<(), String> {
    let conn = performance::init_db().map_err(|e| e.to_string())?;

    // Scan for games
    let steam_path = steam::detect_steam_path();
    let games = if let Some(steam_path) = steam_path {
        steam::gather_game_info(&steam_path).map_err(|e| e.to_string())?
    } else {
        return Err("Steam path not found".to_string());
    };

    // Save to cache
    performance::save_games_cache(&conn, &games).map_err(|e| e.to_string())?;
    eprintln!("Cache updated with {} games", games.len());

    Ok(())
}

pub fn cli_optimize_game(game_id: String) -> Result<String, String> {
    optimization::optimize_game(game_id).map_err(|e| e.to_string())
}

pub fn test_macos_scan_games() -> Result<Vec<models::Game>, String> {
    steam::test_gather_macos_games().map_err(|e| format!("macOS test scan failed: {}", e))
}
