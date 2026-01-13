#[macro_use]
extern crate lazy_static;

pub mod config;
pub mod models;
mod optimization;
mod performance;
mod steam;
mod system;
mod utils;

use anyhow::{Context, Result};
use tracing::info;

#[cfg(feature = "tauri")]
// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg(feature = "tauri")]
#[tauri::command]
fn scan_games() -> Result<Vec<models::Game>, String> {
    cli_scan_games()
}

#[cfg(feature = "tauri")]
#[tauri::command]
fn optimize_game(game_id: String) -> Result<String, String> {
    cli_optimize_game(game_id)
}

#[cfg(feature = "tauri")]
#[tauri::command]
fn collect_performance_stats(game_id: String, params: String) -> Result<(), String> {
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
        .context("Time error")
        .map_err(|e| e.to_string())?
        .as_secs() as i64;
    performance::insert_performance(&conn, game_id_num, timestamp, fps, &params, "")
        .map_err(|e| e.to_string())?;
    Ok(())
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
        .invoke_handler(tauri::generate_handler![
            greet,
            scan_games,
            optimize_game,
            collect_performance_stats,
            track_performance_changes
        ])
        .run(tauri::generate_context!())
        .map_err(|e| anyhow::anyhow!("Tauri error: {}", e))?;
    Ok(())
}

pub fn cli_scan_games() -> Result<Vec<models::Game>, String> {
    let steam_path = steam::detect_steam_path().ok_or("Steam path not found".to_string())?;
    let libraries = steam::parse_library_folders(&steam_path)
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
                    match steam::parse_app_manifest(&entry.path()) {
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

pub fn cli_optimize_game(game_id: String) -> Result<String, String> {
    optimization::optimize_game(game_id).map_err(|e| e.to_string())
}
