use crate::system::get_system_info;
use crate::utils::GAME_OPTIMIZATIONS;
use anyhow::{Context, Result};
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
    let base =
        crate::params::suggest_optimal_params(game_id_num, &system_info, &system_info.distro);

    let mut params = Vec::with_capacity(base.len() + 1);
    let mut needs_mangohud_wrapper = false;

    // The whitelist expresses MangoHUD as separate wrapper + env-var entries,
    // but the CLI output shape preserves the prior combined wrapper form with a
    // real computed log path.
    for p in base {
        if p == "mangohud" || p.starts_with("MANGOHUD_LOG_FILE=") {
            needs_mangohud_wrapper = true;
        } else {
            params.push(p);
        }
    }

    // Game-specific optimizations are applied on top of the base suggestion set.
    if let Some(specific) = GAME_OPTIMIZATIONS.get(&game_id_num) {
        params.push(specific.to_string());
    }

    if needs_mangohud_wrapper {
        let log_path = get_mangohud_log_path(game_id_num)?;
        params.push(format!("env MANGOHUD_LOG_FILE={} mangohud", log_path.display()));
    }

    info!(
        "Generated params for game {}: {}",
        game_id_num,
        params.join(" ")
    );
    Ok(params.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_optimize_game_12345() {
        // Live-host baseline after rewiring optimize_game to the params engine
        // while preserving the real computed MangoHUD log path shape.
        let out = optimize_game("12345".to_string()).unwrap();
        let log_path = get_mangohud_log_path(12345).unwrap();

        // Base env vars in whitelist order, then game-specific entry, then the
        // combined MangoHUD wrapper with a real absolute log path.
        assert!(
            out.starts_with("DXVK_ASYNC=1 PROTON_NO_ESYNC=1 PROTON_USE_WINED3D=0 PROTON_USE_WINED3D=1 PROTON_ENABLE_NVAPI=1 PROTON_FORCE_LARGE_ADDRESS_AWARE=1 __GL_SHADER_DISK_CACHE=1 "),
            "unexpected ordering or missing base params: {}",
            out
        );
        assert!(
            out.contains("-windowed -w 1920 -h 1080"),
            "missing game-specific optimization: {}",
            out
        );
        assert!(
            out.contains(&format!("env MANGOHUD_LOG_FILE={} mangohud", log_path.display())),
            "missing real MangoHUD wrapper: {}",
            out
        );
        assert!(
            !out.contains("MANGOHUD_LOG_FILE=path"),
            "placeholder value leaked into output: {}",
            out
        );
        // The log path is inside the user's data directory, so it is absolute.
        assert!(log_path.is_absolute(), "log path should be absolute");
    }

    #[test]
    fn optimize_game_without_game_specific_entry() {
        // 620 is not in GAME_OPTIMIZATIONS, so only base suggestions remain.
        let out = optimize_game("620".to_string()).unwrap();
        let log_path = get_mangohud_log_path(620).unwrap();

        assert!(!out.contains("-windowed"));
        assert!(out.contains("mangohud"));
        assert!(out.contains("PROTON_ENABLE_NVAPI=1"));
        assert!(!out.contains("RADV_PERFTEST"));
        assert!(
            out.contains(&format!("env MANGOHUD_LOG_FILE={} mangohud", log_path.display())),
            "missing real MangoHUD wrapper: {}",
            out
        );
        assert!(
            !out.contains("MANGOHUD_LOG_FILE=path"),
            "placeholder value leaked into output: {}",
            out
        );
    }
}
