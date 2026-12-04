use crate::models::{
    Change, EnvVarEntry, Game, GameConfiguration, GameConfigurationToggles, PerformanceEntry,
};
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
            dlss_json TEXT,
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

    let dlss_column_exists: i32 = conn
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('games_cache') WHERE name='dlss_json'",
            [],
            |row| row.get(0),
        )
        .map_err(|e| format!("Failed to inspect DLSS cache column: {e}"))?;
    if dlss_column_exists == 0 {
        conn.execute("ALTER TABLE games_cache ADD COLUMN dlss_json TEXT", [])
            .map_err(|e| format!("Failed to add DLSS cache column: {e}"))?;
    }

    // Create game_configurations table for structured config persistence
    conn.execute(
        "CREATE TABLE IF NOT EXISTS game_configurations (
            game_id TEXT PRIMARY KEY,
            toggles_json TEXT NOT NULL,
            custom_env_vars_json TEXT NOT NULL,
            custom_wrappers_json TEXT NOT NULL,
            custom_args_json TEXT NOT NULL,
            launch_options TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        )",
        [],
    )
    .map_err(|e| format!("Failed to create game_configurations table: {}", e))?;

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
                launch_options, state_flags, buildid, bytes_downloaded, bytes_to_download, dlss_json
         FROM games_cache WHERE is_installed = 1"
    } else {
        "SELECT id, name, path, size_on_disk, playtime_minutes, last_played,
                launch_options, state_flags, buildid, bytes_downloaded, bytes_to_download, dlss_json
         FROM games_cache"
    };

    let mut stmt = conn
        .prepare(sql)
        .map_err(|e| format!("Prepare failed: {}", e))?;

    let rows = stmt
        .query_map([], |row| {
            let id: String = row.get(0)?;
            let provider = if let Some((provider, _)) = id.split_once(':') {
                provider.to_string()
            } else {
                "steam".to_string()
            };
            Ok(Game {
                id,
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
                dlss: row
                    .get::<_, Option<String>>(11)?
                    .map(|json| {
                        serde_json::from_str(&json).map_err(|error| {
                            rusqlite::Error::FromSqlConversionFailure(
                                11,
                                rusqlite::types::Type::Text,
                                Box::new(error),
                            )
                        })
                    })
                    .transpose()?,
                provider,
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
              launch_options, state_flags, buildid, bytes_downloaded, bytes_to_download, dlss_json, is_installed, cached_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?)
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
             dlss_json = excluded.dlss_json,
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
                game.dlss
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()
                    .map_err(|e| format!("Failed to serialize DLSS cache: {e}"))?,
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

pub fn save_game_configuration(
    conn: &Connection,
    config: &GameConfiguration,
) -> Result<(), String> {
    let toggles_json = serde_json::to_string(&config.toggles)
        .map_err(|e| format!("Failed to serialize toggles: {}", e))?;
    let env_vars_json = serde_json::to_string(&config.custom_env_vars)
        .map_err(|e| format!("Failed to serialize env vars: {}", e))?;
    let wrappers_json = serde_json::to_string(&config.custom_wrappers)
        .map_err(|e| format!("Failed to serialize wrappers: {}", e))?;
    let args_json = serde_json::to_string(&config.custom_args)
        .map_err(|e| format!("Failed to serialize args: {}", e))?;

    conn.execute(
        "INSERT INTO game_configurations 
         (game_id, toggles_json, custom_env_vars_json, custom_wrappers_json, custom_args_json, launch_options, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(game_id) DO UPDATE SET
         toggles_json = excluded.toggles_json,
         custom_env_vars_json = excluded.custom_env_vars_json,
         custom_wrappers_json = excluded.custom_wrappers_json,
         custom_args_json = excluded.custom_args_json,
         launch_options = excluded.launch_options,
         updated_at = excluded.updated_at",
        rusqlite::params![
            config.game_id,
            toggles_json,
            env_vars_json,
            wrappers_json,
            args_json,
            config.launch_options,
            config.updated_at
        ],
    )
    .map_err(|e| format!("Failed to save game configuration: {}", e))?;

    Ok(())
}

pub fn load_game_configuration(
    conn: &Connection,
    game_id: &str,
) -> Result<Option<GameConfiguration>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT game_id, toggles_json, custom_env_vars_json, custom_wrappers_json, 
                    custom_args_json, launch_options, updated_at 
             FROM game_configurations WHERE game_id = ?",
        )
        .map_err(|e| format!("Prepare failed: {}", e))?;

    let result = stmt
        .query_row([game_id], |row| {
            let toggles_json: String = row.get(1)?;
            let env_vars_json: String = row.get(2)?;
            let wrappers_json: String = row.get(3)?;
            let args_json: String = row.get(4)?;

            let toggles: GameConfigurationToggles =
                serde_json::from_str(&toggles_json).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        1,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    )
                })?;
            let custom_env_vars: Vec<EnvVarEntry> =
                serde_json::from_str(&env_vars_json).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        2,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    )
                })?;
            let custom_wrappers: Vec<String> =
                serde_json::from_str(&wrappers_json).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        3,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    )
                })?;
            let custom_args: Vec<String> = serde_json::from_str(&args_json).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    4,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?;

            Ok(GameConfiguration {
                game_id: row.get(0)?,
                toggles,
                custom_env_vars,
                custom_wrappers,
                custom_args,
                launch_options: row.get(5)?,
                updated_at: row.get(6)?,
            })
        })
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            _ => Err(e),
        })
        .map_err(|e| format!("Query failed: {}", e))?;

    Ok(result)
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

    #[test]
    fn test_save_and_load_game_configuration() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute(
            "CREATE TABLE game_configurations (
                game_id TEXT PRIMARY KEY,
                toggles_json TEXT NOT NULL,
                custom_env_vars_json TEXT NOT NULL,
                custom_wrappers_json TEXT NOT NULL,
                custom_args_json TEXT NOT NULL,
                launch_options TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            )",
            [],
        )
        .unwrap();

        let config = GameConfiguration {
            game_id: "12345".to_string(),
            toggles: GameConfigurationToggles {
                game_mode: true,
                async_compute: false,
                disable_esync: true,
                force_vulkan: false,
                force_opengl: false,
                nvidia_api: true,
            },
            custom_env_vars: vec![EnvVarEntry {
                key: "CUSTOM_VAR".to_string(),
                value: "test".to_string(),
            }],
            custom_wrappers: vec!["mangohud".to_string()],
            custom_args: vec!["--fullscreen".to_string()],
            launch_options: "CUSTOM_VAR=test mangohud gamemoderun %command% --fullscreen"
                .to_string(),
            updated_at: 1234567890,
        };

        save_game_configuration(&conn, &config).unwrap();

        let loaded = load_game_configuration(&conn, "12345").unwrap();
        assert!(loaded.is_some());
        let loaded = loaded.unwrap();
        assert_eq!(loaded.game_id, "12345");
        assert!(loaded.toggles.game_mode);
        assert!(loaded.toggles.disable_esync);
        assert!(!loaded.toggles.async_compute);
        assert_eq!(loaded.custom_env_vars.len(), 1);
        assert_eq!(loaded.custom_env_vars[0].key, "CUSTOM_VAR");
        assert_eq!(loaded.custom_wrappers[0], "mangohud");
        assert_eq!(loaded.custom_args[0], "--fullscreen");
    }

    #[test]
    fn test_load_nonexistent_configuration() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();

        conn.execute(
            "CREATE TABLE game_configurations (
                game_id TEXT PRIMARY KEY,
                toggles_json TEXT NOT NULL,
                custom_env_vars_json TEXT NOT NULL,
                custom_wrappers_json TEXT NOT NULL,
                custom_args_json TEXT NOT NULL,
                launch_options TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            )",
            [],
        )
        .unwrap();

        let loaded = load_game_configuration(&conn, "99999").unwrap();
        assert!(loaded.is_none());
    }
}
