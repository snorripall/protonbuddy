use gpui::{Context, Subscription, Task};
use protonbuddy_lib::models::{Change, Game, GameConfiguration, PerformanceEntry};
use protonbuddy_lib::{cli_scan_games_with_cache, performance, system};

#[derive(Debug, Clone)]
pub enum LoadState {
    Idle,
    Loading,
    Loaded(Vec<Game>),
    Error(String),
}

/// Entity holding the list of installed games.
pub struct GamesStore {
    pub state: LoadState,
    _subscriptions: Vec<Subscription>,
}

impl GamesStore {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            state: LoadState::Idle,
            _subscriptions: Vec::new(),
        }
    }

    /// Start an async scan on the background executor.
    pub fn load(&mut self, force_refresh: bool, cx: &mut Context<Self>) -> Task<()> {
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { cli_scan_games_with_cache(force_refresh) })
                .await;

            this.update(cx, |store, cx| {
                match result {
                    Ok(games) => store.state = LoadState::Loaded(games),
                    Err(e) => store.state = LoadState::Error(e),
                }
                cx.notify();
            })
            .ok();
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
