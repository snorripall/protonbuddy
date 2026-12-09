#[macro_use]
extern crate lazy_static;

pub mod benchmark;
#[cfg(feature = "telemetry")]
pub mod bugreport;
pub mod commands;
pub mod compat_facts;
pub mod config;
pub mod dlss;
pub mod fingerprint;
pub mod fsr;
pub mod hardware;
#[cfg(feature = "telemetry")]
pub mod identity;
pub mod launch_wrapper;
pub mod library;
pub mod logging;
pub mod models;
pub mod optimization;
pub mod params;
pub mod performance;
pub mod providers;
pub mod release_notes;
pub mod settings;
pub mod steam;
pub mod system;
#[cfg(feature = "telemetry")]
pub mod telemetry;
#[cfg(feature = "auto-update")]
pub mod update;
pub mod upscaling;
pub mod utils;

pub use commands::{
    check_launch_options_conflict, cli_optimize_game, cli_scan_games, cli_scan_games_fresh,
    cli_scan_games_with_cache, publish_launch_options_to_steam, save_launch_options_to_vdf,
    test_macos_scan_games,
};
pub use launch_wrapper::{
    STEAM_WRAPPER_LAUNCH_OPTIONS, editor_recipe_from_steam_options, install_user_shim,
    is_wrapper_launch_options, strip_self_wrappers_from_recipe,
};
