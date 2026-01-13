use clap::{Parser, Subcommand};
use serde_json::Value;
use std::path::Path;
use anyhow::Context;

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Scan,
    ParseVdf { path: String },
    WriteVdf { game_id: String, params: String, path: String },
    Optimize { game_id: String },
    LogTest,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    run_cli(cli)
}

fn run_cli(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Commands::Scan => {
            let games = protonbuddy_lib::cli_scan_games().map_err(|e| anyhow::anyhow!(e))?;
            println!("{:?}", games);
        }
        Commands::ParseVdf { path } => {
            let parsed: Value = protonbuddy_lib::config::parse_vdf(&std::path::Path::new(&path))?;
            println!("{:?}", parsed);
        }
        Commands::WriteVdf { game_id, params, path } => {
            let game_id_num: u32 = game_id.parse().context("Invalid game ID")?;
            let mut config: protonbuddy_lib::models::Config = protonbuddy_lib::config::parse_vdf(&Path::new(&path))?;
            config.games.entry(game_id_num).or_insert_with(|| protonbuddy_lib::models::GameConfig { launch_options: String::new() }).launch_options = params.clone();
            protonbuddy_lib::config::write_vdf(&config, &Path::new(&path))?;
            println!("Updated launch options for game {}: {}", game_id_num, params);
        }
        Commands::Optimize { game_id } => {
            let result = protonbuddy_lib::cli_optimize_game(game_id).map_err(|e| anyhow::anyhow!(e))?;
            println!("{}", result);
        }
        Commands::LogTest => {
            // Initialize tracing for CLI
            tracing_subscriber::fmt().init();
            tracing::error!("Simulated error from CLI for logging test");
            println!("Log test completed: Error logged");
        }
    }
    Ok(())
}