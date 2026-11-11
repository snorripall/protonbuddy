use gpui::{Context, Subscription, Task};
use protonbuddy_lib::models::{Change, Game, GameConfiguration, PerformanceEntry};
use protonbuddy_lib::steam::context::{Library, SteamContext};
use protonbuddy_lib::{cli_scan_games_with_cache, performance, system};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum LoadState {
    Idle,
    Loading,
    Loaded(Vec<Game>),
    Error(String),
}

#[derive(Debug, Clone)]
pub enum LibraryLoadState {
    Loading,
    Missing,
    Loaded {
        root: PathBuf,
        libraries: Vec<Library>,
    },
    Error,
}

/// Entity holding the list of installed games.
pub struct GamesStore {
    pub state: LoadState,
    pub libraries: LibraryLoadState,
    pub scanning: bool,
    pub scan_error: Option<String>,
    scan_pending: bool,
    _subscriptions: Vec<Subscription>,
}

fn sort_games_by_name(games: &mut [Game]) {
    games.sort_by_cached_key(|game| (game.name.to_lowercase(), game.id.clone()));
}

impl GamesStore {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            state: LoadState::Idle,
            libraries: LibraryLoadState::Loading,
            scanning: false,
            scan_error: None,
            scan_pending: false,
            _subscriptions: Vec::new(),
        }
    }

    /// Show cached games first, then refresh discovery automatically in the background.
    pub fn load(&mut self, cx: &mut Context<Self>) -> Task<()> {
        if self.scanning {
            self.scan_pending = true;
            return Task::ready(());
        }
        let preview_cache = !matches!(self.state, LoadState::Loaded(_));
        self.scanning = true;
        self.scan_error = None;
        if preview_cache {
            self.state = LoadState::Loading;
        }
        cx.notify();
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            if preview_cache {
                let cached = cx
                    .background_executor()
                    .spawn(async {
                        performance::init_db().and_then(|conn| performance::get_cached_games(&conn))
                    })
                    .await;
                // Cache is a preview only; a missing or outdated cache never prevents discovery.
                if let Ok(mut games) = cached
                    && !games.is_empty()
                {
                    sort_games_by_name(&mut games);
                    if this
                        .update(cx, |store, cx| {
                            store.state = LoadState::Loaded(games);
                            cx.notify();
                        })
                        .is_err()
                    {
                        return;
                    }
                }
            }
            let result = cx
                .background_executor()
                .spawn(async move { (SteamContext::current(), cli_scan_games_with_cache(true)) })
                .await;

            if let Err(error) = this.update(cx, |store, cx| {
                store.scanning = false;
                store.libraries = match result.0 {
                    Ok(Some(context)) => LibraryLoadState::Loaded {
                        root: context.installation.root().to_path_buf(),
                        libraries: context.libraries,
                    },
                    Ok(None) => LibraryLoadState::Missing,
                    Err(_) => LibraryLoadState::Error,
                };
                match result.1 {
                    Ok(mut games) => {
                        sort_games_by_name(&mut games);
                        store.state = LoadState::Loaded(games);
                    }
                    Err(error) => {
                        store.scan_error = Some(error.clone());
                        if !matches!(store.state, LoadState::Loaded(_)) {
                            store.state = LoadState::Error(error);
                        }
                    }
                }
                if store.scan_pending {
                    store.scan_pending = false;
                    store.load(cx).detach();
                }
                cx.notify();
            }) {
                tracing::debug!(%error, "Games view closed during automatic discovery");
            }
        })
    }

    pub fn games(&self) -> Option<&[Game]> {
        match &self.state {
            LoadState::Loaded(g) => Some(g),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SystemInfoSnapshot {
    pub has_gamemode: bool,
    pub has_mangohud: bool,
}

/// Entity wrapping system-info queries.
pub struct SystemInfoStore {
    pub info: SystemInfoSnapshot,
}

impl SystemInfoStore {
    pub fn new() -> Self {
        let info = system::get_system_info();
        Self {
            info: SystemInfoSnapshot {
                has_gamemode: info.has_gamemode,
                has_mangohud: info.has_mangohud,
            },
        }
    }
}

/// Entity wrapping per-game performance data.
pub struct PerformanceStore;

impl PerformanceStore {
    pub fn history(game_id: u32) -> Result<Vec<PerformanceEntry>, String> {
        let conn = performance::init_db()?;
        performance::get_performance_history(&conn, game_id)
    }

    pub fn track_changes(game_id: u32) -> Result<Vec<Change>, String> {
        let conn = performance::init_db()?;
        performance::track_changes(&conn, game_id)
    }

    pub fn save_config(config: &GameConfiguration) -> Result<(), String> {
        let conn = performance::init_db()?;
        performance::save_game_configuration(&conn, config)
    }

    pub fn load_config(game_id: &str) -> Result<Option<GameConfiguration>, String> {
        let conn = performance::init_db()?;
        performance::load_game_configuration(&conn, game_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_titles_sort_ascending_without_case_affecting_order() {
        // Given discovery order unrelated to title order, including case variants.
        let game = |id: &str, name: &str| -> Game {
            serde_json::from_value(serde_json::json!({
                "id": id, "name": name, "path": "/fixture"
            }))
            .unwrap()
        };
        let mut games = vec![
            game("4", "Zulu"),
            game("2", "borderlands"),
            game("3", "alpha"),
            game("1", "Alpha"),
        ];
        // When cached or freshly scanned games enter the library.
        sort_games_by_name(&mut games);
        // Then names ascend case-insensitively, with stable ID ordering for ties.
        assert_eq!(
            games
                .iter()
                .map(|game| game.id.as_str())
                .collect::<Vec<_>>(),
            ["1", "3", "2", "4"],
        );
    }
}
