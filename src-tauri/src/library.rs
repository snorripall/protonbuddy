//! Merge Steam library titles with non-Steam provider games.

use crate::models::Game;
use crate::providers;
use crate::steam;

/// Full library: Steam games first (existing order), then provider games sorted by name.
pub fn scan_all_games() -> Result<Vec<Game>, String> {
    let mut games = match steam::context::SteamContext::current().map_err(|e| e.to_string())? {
        Some(context) => context
            .scan(None)
            .map_err(|e| format!("Failed to gather game info: {e}"))?
            .games
            .into_iter()
            .map(|installed| installed.game)
            .collect(),
        None => Vec::new(),
    };

    let mut external = providers::discover_external_games()
        .into_iter()
        .map(|game| game.into_game())
        .collect::<Vec<_>>();
    external.sort_by_cached_key(|game| (game.name.to_lowercase(), game.id.clone()));
    games.extend(external);
    Ok(games)
}
