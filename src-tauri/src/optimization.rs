use crate::params::recommendations::{
    PolicyContext, PolicyReport, Proposal, RuntimeEvidence, recommend,
};
use crate::system::get_system_info;
use anyhow::{Context, Result};
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use tracing::info;

/// Legacy path helper, retained for callers; generic advice never invokes it.
pub fn get_mangohud_log_path(game_id: u32) -> Result<PathBuf> {
    let data_dir = dirs::data_dir().context("Failed to get data directory")?;
    let logs_dir = data_dir.join("protonbuddy").join("logs");
    fs::create_dir_all(&logs_dir)
        .with_context(|| format!("Failed to create logs dir: {}", logs_dir.display()))?;
    Ok(logs_dir.join(format!("game_{}.log", game_id)))
}

/// Structured read-only result for CLI/UI consumers. Nothing is auto-selected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OptimizationResult {
    pub game_id: u32,
    pub policy: PolicyReport,
}

impl OptimizationResult {
    /// Existing human API returns suggestion fragments, not an applied launch line.
    pub fn human_options(&self) -> String {
        self.policy
            .proposals
            .iter()
            .map(Proposal::launch_fragment)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Evaluate passed observations without filesystem, network or live-host access.
pub fn optimize_game_with_context(
    game_id: u32,
    options: &str,
    context: &PolicyContext<'_>,
) -> OptimizationResult {
    OptimizationResult {
        game_id,
        policy: recommend(options, context),
    }
}

pub fn optimize_game(game_id: String) -> Result<String> {
    let game_id_num: u32 = game_id.parse().context("Invalid game ID")?;
    let system_info = get_system_info();
    let context = PolicyContext {
        system: &system_info,
        runtime: RuntimeEvidence::Unknown,
    };
    let result = optimize_game_with_context(game_id_num, "%command%", &context);
    info!(
        game_id = game_id_num,
        proposals = result.policy.proposals.len(),
        "Generated optional recommendations"
    );
    Ok(result.human_options())
}

#[cfg(test)]
mod tests;
