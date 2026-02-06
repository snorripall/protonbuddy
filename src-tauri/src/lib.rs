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
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() -> Result<()> {
    use tracing::info;

    // Wayland/GDK workarounds for Linux
    // Fixes "Error 71 (Protocol error) dispatching to Wayland display"
    #[cfg(target_os = "linux")]
    {
        // Disable DMA-BUF renderer to fix WebKitGTK issues with NVIDIA and some Wayland compositors
        if std::env::var("WEBKIT_DISABLE_DMABUF_RENDERER").is_err() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
        // Disable compositing mode for additional stability
        if std::env::var("WEBKIT_DISABLE_COMPOSITING_MODE").is_err() {
            std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
        }
        // NVIDIA-specific: disable explicit sync to prevent crashes
        if std::env::var("__NV_DISABLE_EXPLICIT_SYNC").is_err() {
            std::env::set_var("__NV_DISABLE_EXPLICIT_SYNC", "1");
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
            track_performance_changes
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
