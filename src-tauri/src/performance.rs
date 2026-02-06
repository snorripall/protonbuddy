use crate::models::{Change, Game, PerformanceEntry};
use anyhow::{Context, Result};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

pub fn get_db_path() -> Result<PathBuf> {
    let data_dir = dirs::data_dir().context("Failed to get data directory")?;
    Ok(data_dir.join("protonbuddy").join("protonbuddy.db"))
}

pub fn init_db() -> Result<Connection, String> {
    let path = get_db_path().map_err(|e| format!("Failed to get DB path: {}", e))?;
    let conn =
        rusqlite::Connection::open(&path).map_err(|e| format!("Failed to open DB: {}", e))?;

    // Create performances table
    conn.execute(
        "CREATE TABLE IF NOT EXISTS performances (
            game_id INTEGER,
            timestamp INTEGER,
            fps_avg REAL,
            params TEXT,
            notes TEXT
        )",
        [],
    )
    .map_err(|e| format!("Failed to create performances table: {}", e))?;

    // Create games cache table with is_installed flag
    conn.execute(
        "CREATE TABLE IF NOT EXISTS games_cache (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            path TEXT NOT NULL,
            size_on_disk INTEGER,
            playtime_minutes INTEGER,
            last_played INTEGER,
            launch_options TEXT,
            state_flags INTEGER,
            buildid INTEGER,
            bytes_downloaded INTEGER,
            bytes_to_download INTEGER,
            is_installed INTEGER NOT NULL DEFAULT 1,
            cached_at INTEGER NOT NULL
        )",
        [],
    )
    .map_err(|e| format!("Failed to create games_cache table: {}", e))?;

    // Migration: Add is_installed column if it doesn't exist (for existing databases)
    let column_exists: i32 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('games_cache') WHERE name='is_installed'",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    if column_exists == 0 {
        conn.execute(
            "ALTER TABLE games_cache ADD COLUMN is_installed INTEGER NOT NULL DEFAULT 1",
            [],
        )
        .map_err(|e| format!("Failed to add is_installed column: {}", e))?;
    }

    Ok(conn)
}

// Cache validity duration in seconds (5 minutes)
const CACHE_VALIDITY_SECONDS: i64 = 300;

pub fn get_cached_games(conn: &Connection) -> Result<Vec<Game>, String> {
    get_cached_games_filtered(conn, true)
}

pub fn get_cached_games_filtered(
    conn: &Connection,
    installed_only: bool,
) -> Result<Vec<Game>, String> {
    let sql = if installed_only {
        "SELECT id, name, path, size_on_disk, playtime_minutes, last_played,
                launch_options, state_flags, buildid, bytes_downloaded, bytes_to_download
         FROM games_cache WHERE is_installed = 1"
    } else {
        "SELECT id, name, path, size_on_disk, playtime_minutes, last_played,
                launch_options, state_flags, buildid, bytes_downloaded, bytes_to_download
         FROM games_cache"
    };

    let mut stmt = conn
        .prepare(sql)
        .map_err(|e| format!("Prepare failed: {}", e))?;

    let rows = stmt
        .query_map([], |row| {
            Ok(Game {
                id: row.get(0)?,
                name: row.get(1)?,
                path: row.get(2)?,
                size_on_disk: row.get(3)?,
                playtime_minutes: row.get(4)?,
                last_played: row.get(5)?,
                launch_options: row.get(6)?,
                state_flags: row.get(7)?,
                last_updated: None,
                buildid: row.get(8)?,
                bytes_downloaded: row.get(9)?,
                bytes_to_download: row.get(10)?,
            })
        })
        .map_err(|e| format!("Query failed: {}", e))?;

    let mut games = Vec::new();
    for row in rows {
        games.push(row.map_err(|e| format!("Row error: {}", e))?);
    }
    Ok(games)
}

pub fn save_games_cache(conn: &Connection, games: &[Game]) -> Result<(), String> {
    let cached_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    // Get list of currently installed game IDs
    let installed_ids: std::collections::HashSet<String> =
        games.iter().map(|g| g.id.clone()).collect();

    // Mark all games as uninstalled first
    conn.execute("UPDATE games_cache SET is_installed = 0", [])
        .map_err(|e| format!("Failed to mark games as uninstalled: {}", e))?;

    // Update or insert currently installed games
    for game in games {
        conn.execute(
            "INSERT INTO games_cache 
             (id, name, path, size_on_disk, playtime_minutes, last_played, 
              launch_options, state_flags, buildid, bytes_downloaded, bytes_to_download, is_installed, cached_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?)
             ON CONFLICT(id) DO UPDATE SET
             name = excluded.name,
             path = excluded.path,
             size_on_disk = excluded.size_on_disk,
             playtime_minutes = excluded.playtime_minutes,
             last_played = excluded.last_played,
             state_flags = excluded.state_flags,
             buildid = excluded.buildid,
             bytes_downloaded = excluded.bytes_downloaded,
             bytes_to_download = excluded.bytes_to_download,
             is_installed = 1,
             cached_at = excluded.cached_at",
            rusqlite::params![
                game.id,
                game.name,
                game.path,
                game.size_on_disk,
                game.playtime_minutes,
                game.last_played,
                game.launch_options,
                game.state_flags,
                game.buildid,
                game.bytes_downloaded,
                game.bytes_to_download,
                cached_at
            ],
        )
        .map_err(|e| format!("Insert/Update failed for game {}: {}", game.id, e))?;
    }
    Ok(())
}

pub fn is_cache_valid(conn: &Connection) -> Result<bool, String> {
    let cached_at: Option<i64> = conn
        .query_row("SELECT MAX(cached_at) FROM games_cache", [], |row| {
            row.get(0)
        })
        .map_err(|e| format!("Query failed: {}", e))?;

    match cached_at {
        Some(timestamp) => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64;
            Ok((now - timestamp) < CACHE_VALIDITY_SECONDS)
        }
        None => Ok(false),
    }
}

pub fn clear_games_cache(conn: &Connection) -> Result<(), String> {
    conn.execute("DELETE FROM games_cache", [])
        .map_err(|e| format!("Failed to clear cache: {}", e))?;
    Ok(())
}

pub fn insert_performance(
    conn: &Connection,
    game_id: u32,
    timestamp: i64,
    fps_avg: f64,
    params: &str,
    notes: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO performances (game_id, timestamp, fps_avg, params, notes) VALUES (?, ?, ?, ?, ?)",
        rusqlite::params![game_id, timestamp, fps_avg, params, notes],
    ).map_err(|e| format!("Insert failed: {}", e))?;
    Ok(())
}

pub fn get_performance_history(
    conn: &Connection,
    game_id: u32,
) -> Result<Vec<PerformanceEntry>, String> {
    let mut stmt = conn.prepare("SELECT game_id, timestamp, fps_avg, params, notes FROM performances WHERE game_id = ? ORDER BY timestamp")
        .map_err(|e| format!("Prepare failed: {}", e))?;
    let rows = stmt
        .query_map([game_id], |row| {
            Ok(PerformanceEntry {
                game_id: row.get(0)?,
                timestamp: row.get(1)?,
                fps_avg: row.get(2)?,
                params: row.get(3)?,
                notes: row.get(4)?,
            })
        })
        .map_err(|e| format!("Query failed: {}", e))?;
    let mut history = Vec::new();
    for row in rows {
        history.push(row.map_err(|e| format!("Row error: {}", e))?);
    }
    Ok(history)
}

pub fn track_changes(conn: &Connection, game_id: u32) -> Result<Vec<Change>, String> {
    let history = get_performance_history(conn, game_id)?;
    let mut changes = Vec::new();
    for i in 1..history.len() {
        let delta = history[i].fps_avg - history[i - 1].fps_avg;
        if delta < -5.0 {
            changes.push(Change::Regression(delta));
        } else if delta > 5.0 {
            changes.push(Change::Improvement(delta));
        }
    }
    Ok(changes)
}

pub fn read_mangohud_log(log_path: &Path) -> Result<String> {
    std::fs::read_to_string(log_path)
        .with_context(|| format!("Failed to read MangoHUD log: {}", log_path.display()))
}

pub fn parse_mangohud_fps(log_content: &str) -> Option<f64> {
    for line in log_content.lines() {
        if line.contains("fps") {
            // Simple parse, assuming format like "fps: 60.5"
            if let Some(fps_str) = line.split("fps:").nth(1) {
                if let Ok(fps) = fps_str.trim().parse::<f64>() {
                    return Some(fps);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_parse_mangohud_fps() {
        let log_content = "some line\nfps: 60.5\nother line";
        let fps = parse_mangohud_fps(log_content);
        assert_eq!(fps, Some(60.5));
    }

    #[test]
    fn test_parse_mangohud_fps_no_fps() {
        let log_content = "no fps here\nother data";
        let fps = parse_mangohud_fps(log_content);
        assert_eq!(fps, None);
    }

    #[test]
    fn test_read_mangohud_log() {
        let temp_dir = TempDir::new().unwrap();
        let log_path = temp_dir.path().join("test.log");
        fs::write(&log_path, "fps: 45.0").unwrap();
        let content = read_mangohud_log(&log_path).unwrap();
        assert_eq!(content, "fps: 45.0");
    }
}
