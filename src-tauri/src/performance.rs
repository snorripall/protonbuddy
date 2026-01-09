use crate::models::{Change, PerformanceEntry};
use anyhow::{Context, Result};
use dirs;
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
    .map_err(|e| format!("Failed to create table: {}", e))?;
    Ok(conn)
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
