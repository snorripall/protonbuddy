//! Shared scan command entry points.
use crate::{models::Game, performance, steam};

pub fn cli_scan_games() -> Result<Vec<Game>, String> {
    cli_scan_games_with_cache(false)
}

/// Scan for games without using cache - always returns fresh data
/// Used by CLI to show current game list
pub fn cli_scan_games_fresh() -> Result<Vec<Game>, String> {
    let games = match steam::context::SteamContext::current().map_err(|e| e.to_string())? {
        Some(context) => context
            .scan(None)
            .map_err(|e| format!("Failed to gather game info: {e}"))?
            .games
            .into_iter()
            .map(|installed| installed.game)
            .collect(),
        None => Vec::new(),
    };

    // Update cache in background for GUI
    let games_for_cache = games.clone();
    std::thread::spawn(move || {
        if let Ok(conn) = performance::init_db()
            && let Err(e) = performance::save_games_cache(&conn, &games_for_cache)
        {
            eprintln!("Warning: Failed to save games cache: {}", e);
        }
    });

    Ok(games)
}

pub fn cli_scan_games_with_cache(force_refresh: bool) -> Result<Vec<Game>, String> {
    // Always do a fresh scan to get filtered results
    // Cache is updated in background for other components that might need it
    let _ = force_refresh;
    let games = match steam::context::SteamContext::current().map_err(|e| e.to_string())? {
        Some(context) => context
            .scan(None)
            .map_err(|e| format!("Failed to gather game info: {e}"))?
            .games
            .into_iter()
            .map(|installed| installed.game)
            .collect(),
        None => Vec::new(),
    };

    // Update cache in background for other operations
    let games_for_cache = games.clone();
    std::thread::spawn(move || {
        if let Ok(conn) = performance::init_db()
            && let Err(e) = performance::save_games_cache(&conn, &games_for_cache)
        {
            eprintln!("Warning: Failed to save games cache: {}", e);
        }
    });

    Ok(games)
}

pub fn test_macos_scan_games() -> Result<Vec<Game>, String> {
    steam::test_gather_macos_games().map_err(|e| format!("macOS test scan failed: {}", e))
}
