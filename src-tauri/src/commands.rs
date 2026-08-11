use crate::models::{Game, LaunchOptionsConflict};
use crate::{config, performance, steam};
use std::path::Path;

pub fn save_launch_options_to_vdf(game_id: &str, launch_options: &str) -> Result<(), String> {
    let steam_path =
        steam::detect_steam_path().ok_or_else(|| "Steam installation not found".to_string())?;

    let config_files = steam::find_localconfig_files(&steam_path)
        .map_err(|e| format!("Failed to find localconfig files: {}", e))?;

    if config_files.is_empty() {
        return Err("No localconfig.vdf files found".to_string());
    }

    let config_path = &config_files[0];

    let content = std::fs::read_to_string(config_path)
        .map_err(|e| format!("Failed to read localconfig.vdf: {}", e))?;

    let updated_content = update_launch_options_in_vdf(&content, game_id, launch_options)
        .map_err(|e| format!("Failed to update launch options: {}", e))?;

    config::write_vdf_text(&updated_content, config_path)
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

pub fn cli_scan_games() -> Result<Vec<Game>, String> {
    cli_scan_games_with_cache(false)
}

/// Scan for games without using cache - always returns fresh data
/// Used by CLI to show current game list
pub fn cli_scan_games_fresh() -> Result<Vec<Game>, String> {
    let steam_path = steam::detect_steam_path();
    let games = if let Some(steam_path) = steam_path {
        steam::gather_game_info(&steam_path)
            .map_err(|e| format!("Failed to gather game info: {}", e))?
    } else {
        // Fall back to fixtures for development/testing
        println!("No Steam installation found, using test fixtures...");
        let fixtures_path = Path::new("tests/fixtures");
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

pub fn cli_scan_games_with_cache(force_refresh: bool) -> Result<Vec<Game>, String> {
    // Always do a fresh scan to get filtered results
    // Cache is updated in background for other components that might need it
    let _ = force_refresh;
    let steam_path = steam::detect_steam_path();
    let games = if let Some(steam_path) = steam_path {
        steam::gather_game_info(&steam_path)
            .map_err(|e| format!("Failed to gather game info: {}", e))?
    } else {
        // Fall back to fixtures for development/testing
        println!("No Steam installation found, using test fixtures...");
        let fixtures_path = Path::new("tests/fixtures");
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

pub fn cli_optimize_game(game_id: &str) -> Result<String, String> {
    crate::optimization::optimize_game(game_id.to_string()).map_err(|e| e.to_string())
}

pub fn test_macos_scan_games() -> Result<Vec<Game>, String> {
    steam::test_gather_macos_games().map_err(|e| format!("macOS test scan failed: {}", e))
}

pub fn check_launch_options_conflict(
    game_id: &str,
    steam_options: &str,
) -> Result<LaunchOptionsConflict, String> {
    let conn = performance::init_db()?;
    let saved = performance::load_game_configuration(&conn, game_id)?;

    match saved {
        Some(config) => {
            let has_conflict = config.launch_options != steam_options;
            Ok(LaunchOptionsConflict {
                has_conflict,
                saved_options: config.launch_options,
                steam_options: steam_options.to_string(),
            })
        }
        None => Ok(LaunchOptionsConflict {
            has_conflict: false,
            saved_options: String::new(),
            steam_options: steam_options.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::write_vdf_text;
    use tempfile::TempDir;

    const SAMPLE_VDF: &str = r#""UserLocalConfigStore"
{
	"Software"
	{
		"Valve"
		{
			"Steam"
			{
				"apps"
				{
					"2379780"
					{
						"LaunchOptions"	"gamemoderun %command%"
					}
				}
			}
		}
	}
}
"#;

    #[test]
    fn test_update_and_raw_write_round_trip() {
        let updated = update_launch_options_in_vdf(SAMPLE_VDF, "2379780", "DXVK_ASYNC=1 %command%")
            .expect("update should succeed");
        assert!(updated.contains("DXVK_ASYNC=1 %command%"));

        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("localconfig.vdf");
        std::fs::write(&path, SAMPLE_VDF).unwrap();

        write_vdf_text(&updated, &path).expect("raw write should succeed");

        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("DXVK_ASYNC=1 %command%"));
        let backup = std::fs::read_to_string(path.with_extension("vdf.bak")).unwrap();
        assert!(backup.contains("gamemoderun %command%"));
    }

    #[test]
    fn test_update_launch_options_adds_new_game() {
        let updated = update_launch_options_in_vdf(SAMPLE_VDF, "12345", "mangohud %command%")
            .expect("add should succeed");
        assert!(updated.contains("\"12345\""));
        assert!(updated.contains("mangohud %command%"));
        assert!(updated.contains("gamemoderun %command%"));
    }
}
