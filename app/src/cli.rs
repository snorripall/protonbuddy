use anyhow::Context;
use clap::{Parser, Subcommand};
use protonbuddy_lib::models::Game;
use serde_json::Value;
use serde_yaml;
use std::ffi::OsString;
use std::path::Path;

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(clap::ValueEnum, Clone)]
enum OutputFormat {
    Table,
    Json,
    Yaml,
}

#[derive(Subcommand)]
enum Commands {
    Scan {
        #[arg(value_enum, short = 'f', long = "format", default_value = "table")]
        format: OutputFormat,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        yaml: bool,
        #[arg(long)]
        test_macos: bool,
        #[arg(long, help = "Force refresh the cache and scan Steam again")]
        force_refresh: bool,
    },
    ParseVdf {
        path: String,
    },
    WriteVdf {
        game_id: String,
        params: String,
        path: String,
    },
    Optimize {
        game_id: String,
    },
    /// Launch a game by id (`steam appid` or `battlenet:uid`).
    Launch {
        game_id: String,
        #[arg(long, help = "Print the host launch plan without starting the game")]
        dry_run: bool,
    },
    ListLaunchOptions,
    /// Install `~/.local/bin/protonbuddy` so Steam can use `protonbuddy %command%`.
    InstallWrapper,
    /// Expand a stored (or provided) recipe around a Steam command and exec it.
    Wrap {
        #[arg(long, help = "Print the expanded argv/env without exec")]
        dry_run: bool,
        #[arg(
            long,
            help = "Override the stored recipe for this invocation (testing)"
        )]
        recipe: Option<String>,
        #[arg(
            required = true,
            num_args = 1..,
            allow_hyphen_values = true,
            trailing_var_arg = true,
            help = "Steam command argv after %command% expansion"
        )]
        command: Vec<OsString>,
    },
    LogTest,
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let keep = max.saturating_sub(3);
    let mut end = 0;
    for (i, (byte_idx, _)) in s.char_indices().enumerate() {
        if i == keep {
            end = byte_idx;
            break;
        }
        end = s.len();
    }
    format!("{}...", &s[..end])
}

fn human_size(size: Option<u64>) -> String {
    match size {
        Some(s) => format!("{:.1} GB", s as f64 / 1e9),
        None => "N/A".to_string(),
    }
}

fn human_playtime(minutes: Option<u32>) -> String {
    match minutes {
        Some(m) => format!("{}h", m as f64 / 60.0),
        None => "N/A".to_string(),
    }
}

fn print_game_table(games: &[Game]) {
    if games.is_empty() {
        println!("No games found.");
        return;
    }
    println!(
        "{:<16} {:<10} {:<32} {:<32} {:>10} {:>10} {:<24} DLSS",
        "ID", "Provider", "Name", "Path", "Size", "Playtime", "Launch Options"
    );
    println!(
        "{:-<16} {:-<10} {:-<32} {:-<32} {:-<10} {:-<10} {:-<24}",
        "", "", "", "", "", "", ""
    );
    for game in games {
        let name = truncate(&game.name, 32);
        let path = truncate(&game.path, 32);
        let opts = game.launch_options.as_deref().unwrap_or("N/A").to_string();
        let opts_trunc = truncate(&opts, 24);
        println!(
            "{:<16} {:<10} {:<32} {:<32} {:>10} {:>10} {:<24} {}",
            truncate(&game.id, 16),
            truncate(game.provider_id(), 10),
            name,
            path,
            human_size(game.size_on_disk),
            human_playtime(game.playtime_minutes),
            opts_trunc,
            game.dlss
                .as_ref()
                .map(|info| info.summary())
                .unwrap_or_else(|| "DLSS: not scanned".to_string())
        );
    }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<OsString> = std::env::args_os().collect();
    if protonbuddy_lib::launch_wrapper::should_act_as_steam_wrapper(&args) {
        protonbuddy_lib::logging::init();
        if let Err(err) = protonbuddy_lib::launch_wrapper::run_as_wrapper(&args[1..]) {
            eprintln!("protonbuddy launch wrapper: {err}");
            std::process::exit(1);
        }
        std::process::exit(1);
    }

    protonbuddy_lib::logging::init();
    let cli = Cli::parse();
    run_cli(cli)
}

fn run_cli(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Commands::Scan {
            format,
            json,
            yaml,
            test_macos,
            force_refresh,
        } => {
            // CLI always does a fresh scan to show current data (unless explicitly using cache)
            let games = if force_refresh {
                protonbuddy_lib::cli_scan_games_with_cache(true).map_err(|e| anyhow::anyhow!(e))?
            } else {
                protonbuddy_lib::cli_scan_games_fresh().map_err(|e| anyhow::anyhow!(e))?
            };
            let fmt = if json {
                OutputFormat::Json
            } else if yaml {
                OutputFormat::Yaml
            } else {
                format
            };
            match fmt {
                OutputFormat::Table => print_game_table(&games),
                OutputFormat::Json => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&games).map_err(|e| anyhow::anyhow!(e))?
                    );
                }
                OutputFormat::Yaml => {
                    println!(
                        "{}",
                        serde_yaml::to_string(&games).map_err(|e| anyhow::anyhow!(e))?
                    );
                }
            }
            if test_macos {
                println!("\n=== macOS Test Scan (TESTING ONLY) ===");
                match protonbuddy_lib::test_macos_scan_games() {
                    Ok(macos_games) => match fmt {
                        OutputFormat::Table => print_game_table(&macos_games),
                        OutputFormat::Json => {
                            println!(
                                "{}",
                                serde_json::to_string_pretty(&macos_games)
                                    .map_err(|e| anyhow::anyhow!(e))?
                            );
                        }
                        OutputFormat::Yaml => {
                            println!(
                                "{}",
                                serde_yaml::to_string(&macos_games)
                                    .map_err(|e| anyhow::anyhow!(e))?
                            );
                        }
                    },
                    Err(e) => {
                        println!("macOS test scan failed: {}", e);
                    }
                }
            }
        }
        Commands::ParseVdf { path } => {
            let parsed: Value = protonbuddy_lib::config::parse_vdf(&std::path::Path::new(&path))?;
            println!("{:?}", parsed);
        }
        Commands::WriteVdf {
            game_id,
            params,
            path,
        } => {
            let game_id_num: u32 = game_id.parse().context("Invalid game ID")?;
            let mut config: protonbuddy_lib::models::Config =
                protonbuddy_lib::config::parse_vdf(&Path::new(&path))?;
            config
                .games
                .entry(game_id_num)
                .or_insert_with(|| protonbuddy_lib::models::GameConfig {
                    launch_options: String::new(),
                })
                .launch_options = params.clone();
            protonbuddy_lib::config::write_vdf(&config, &Path::new(&path))?;
            println!(
                "Updated launch options for game {}: {}",
                game_id_num, params
            );
        }
        Commands::Optimize { game_id } => {
            let result =
                protonbuddy_lib::cli_optimize_game(&game_id).map_err(|e| anyhow::anyhow!(e))?;
            println!("{}", result);
        }
        Commands::Launch { game_id, dry_run } => {
            if game_id.contains(':') {
                let plan = protonbuddy_lib::providers::launch(&game_id, dry_run)
                    .map_err(|e| anyhow::anyhow!(e))?;
                if dry_run {
                    println!("cwd: {}", plan.cwd.display());
                    println!("exe: {}", plan.exe.display());
                    for (key, value) in &plan.env {
                        println!("{key}={value}");
                    }
                    println!("{}", plan.command_line());
                } else {
                    println!("Launched {}", plan.display_name);
                }
            } else {
                anyhow::bail!(
                    "Steam titles launch via the Steam client (steam://rungameid/{game_id}). Use a provider id such as battlenet:wowf for host Proton launch."
                );
            }
        }
        Commands::ListLaunchOptions => {
            let steam_path = protonbuddy_lib::steam::detect_steam_path();

            let config_files = if let Some(steam_path) = steam_path {
                protonbuddy_lib::steam::find_localconfig_files(&steam_path)
                    .map_err(|e| anyhow::anyhow!("Failed to find config files: {}", e))?
            } else {
                // Fall back to fixtures
                println!("No Steam installation found, using test fixtures...");
                let fixtures_path = std::path::Path::new("tests/fixtures");
                if fixtures_path.join("localconfig.vdf").exists() {
                    vec![fixtures_path.join("localconfig.vdf")]
                } else {
                    Vec::new()
                }
            };

            let mut all_options = std::collections::HashMap::new();
            for config_file in config_files {
                match protonbuddy_lib::steam::parse_game_metadata(&config_file) {
                    Ok(metadata) => {
                        for (app_id, meta) in metadata {
                            if let Some(options) = meta.launch_options {
                                all_options.insert(app_id, options);
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("Failed to parse {}: {}", config_file.display(), e);
                    }
                }
            }

            if all_options.is_empty() {
                println!("No launch options found.");
            } else {
                println!("Launch options:");
                for (app_id, options) in all_options {
                    println!("  {}: {}", app_id, options);
                }
            }
        }
        Commands::InstallWrapper => {
            let shim = protonbuddy_lib::install_user_shim().map_err(|e| anyhow::anyhow!(e))?;
            println!("Installed Steam launch wrapper shim at {}", shim.display());
            println!(
                "Steam Launch Options should be: {}",
                protonbuddy_lib::STEAM_WRAPPER_LAUNCH_OPTIONS
            );
            if protonbuddy_lib::launch_wrapper::protonbuddy_resolvable_on_path() {
                println!("`protonbuddy` is resolvable on PATH.");
            } else {
                println!(
                    "Warning: `protonbuddy` is not on PATH yet. Add {} to PATH so Steam can find it.",
                    shim.parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "~/.local/bin".into())
                );
            }
        }
        Commands::Wrap {
            dry_run,
            recipe,
            command,
        } => {
            let recipe_text = match recipe {
                Some(text) => text,
                None => {
                    let app_id = std::env::var("SteamAppId")
                        .ok()
                        .filter(|id| !id.is_empty() && id != "0")
                        .or_else(|| {
                            std::env::var("SteamGameId")
                                .ok()
                                .filter(|id| !id.is_empty() && id != "0")
                        });
                    match app_id {
                        Some(id) => protonbuddy_lib::launch_wrapper::load_stored_recipe(&id)
                            .map_err(|e| anyhow::anyhow!(e))?
                            .unwrap_or_else(|| "%command%".to_string()),
                        None => "%command%".to_string(),
                    }
                }
            };
            let expanded = protonbuddy_lib::launch_wrapper::expand_recipe(&recipe_text, &command)
                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
            if dry_run {
                for (key, value) in &expanded.env {
                    println!("{key}={value}");
                }
                print!("{}", Path::new(&expanded.program).display());
                for arg in &expanded.args {
                    print!(" {}", Path::new(arg).display());
                }
                println!();
            } else {
                use std::os::unix::process::CommandExt;
                let mut cmd = std::process::Command::new(&expanded.program);
                cmd.args(&expanded.args);
                for (key, value) in &expanded.env {
                    cmd.env(key, value);
                }
                let err = cmd.exec();
                anyhow::bail!(
                    "failed to exec {}: {err}",
                    Path::new(&expanded.program).display()
                );
            }
        }
        Commands::LogTest => {
            tracing::error!("Simulated error from CLI for logging test");
            println!(
                "Log test completed: Error logged to stderr and {}",
                protonbuddy_lib::logging::app_log_path().display()
            );
        }
    }
    Ok(())
}
