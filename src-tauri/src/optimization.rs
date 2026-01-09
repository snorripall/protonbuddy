use crate::system::get_system_info;
use crate::utils::GAME_OPTIMIZATIONS;
use anyhow::{Context, Result};
use dirs;
use std::fs;
use std::path::PathBuf;
use tracing::info;

pub fn get_mangohud_log_path(game_id: u32) -> Result<PathBuf> {
    let data_dir = dirs::data_dir().context("Failed to get data directory")?;
    let logs_dir = data_dir.join("protonbuddy").join("logs");
    fs::create_dir_all(&logs_dir)
        .with_context(|| format!("Failed to create logs dir: {}", logs_dir.display()))?;
    Ok(logs_dir.join(format!("game_{}.log", game_id)))
}

pub fn optimize_game(game_id: String) -> Result<String> {
    let game_id_num: u32 = game_id.parse().context("Invalid game ID")?;
    info!("Optimizing game {}", game_id_num);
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
        let log_path = get_mangohud_log_path(game_id_num)?;
        params.push(format!(
            "env MANGOHUD_LOG_FILE={} mangohud",
            log_path.display()
        ));
    }

    info!(
        "Generated params for game {}: {}",
        game_id_num,
        params.join(" ")
    );
    Ok(params.join(" "))
}
