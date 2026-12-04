//! Non-Steam game providers (Battle.net first). Steam stays in `crate::steam`.

pub mod battlenet;

use crate::models::Game;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const BATTLENET: &str = "battlenet";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ExternalGame {
    pub id: String,
    pub provider: String,
    pub name: String,
    pub install_path: PathBuf,
    pub exe_path: PathBuf,
    pub uid: String,
    /// Steam non-Steam shortcut appid that owns the shared Proton prefix, when known.
    pub prefix_steam_app_id: Option<String>,
    pub compat_data: PathBuf,
}

impl ExternalGame {
    pub fn into_game(self) -> Game {
        Game {
            id: self.id,
            name: self.name,
            path: self.install_path.to_string_lossy().into_owned(),
            size_on_disk: None,
            state_flags: None,
            last_updated: None,
            launch_options: None,
            playtime_minutes: None,
            last_played: None,
            buildid: None,
            bytes_downloaded: None,
            bytes_to_download: None,
            dlss: None,
            provider: self.provider,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LaunchPlan {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
    pub exe: PathBuf,
    pub display_name: String,
    pub log_hint: Option<PathBuf>,
}

impl LaunchPlan {
    pub fn command_line(&self) -> String {
        let mut parts = Vec::with_capacity(1 + self.args.len());
        parts.push(shell_quote(&self.program.to_string_lossy()));
        for arg in &self.args {
            parts.push(shell_quote(arg));
        }
        parts.join(" ")
    }
}

fn shell_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".to_string();
    }
    if value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._-:@+=,".contains(c))
    {
        return value.to_string();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// Discover games from every registered non-Steam provider.
pub fn discover_external_games() -> Vec<ExternalGame> {
    let override_compat = crate::settings::load().battlenet_compat_data;
    battlenet::discover(override_compat.as_deref())
}

pub fn plan_launch(game_id: &str) -> Result<LaunchPlan, String> {
    let (provider, uid) = game_id
        .split_once(':')
        .ok_or_else(|| format!("Not a provider game id: {game_id}"))?;
    match provider {
        BATTLENET => battlenet::plan_launch(uid),
        other => Err(format!("Unknown provider: {other}")),
    }
}

pub fn launch(game_id: &str, dry_run: bool) -> Result<LaunchPlan, String> {
    let plan = plan_launch(game_id)?;
    if dry_run {
        return Ok(plan);
    }
    battlenet::execute_launch(&plan)?;
    Ok(plan)
}

/// Spawn a provider launch without waiting (UI path).
pub fn spawn(game_id: &str) -> Result<LaunchPlan, String> {
    let plan = plan_launch(game_id)?;
    battlenet::launch::spawn_launch(&plan)?;
    Ok(plan)
}
