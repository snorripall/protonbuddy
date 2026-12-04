pub mod gpu;
pub mod presentation;
mod settings;
pub mod swap;
mod types;

pub use types::{DlssFeature, DlssInfo, DlssLibrary, DlssMode, DlssScanStatus, DlssStatus};

use std::path::Path;

/// Inspect installed DLSS DLLs without executing them or changing game files.
/// Symbolic links are not followed outside the canonical installation root.
pub fn detect(install_dir: &Path) -> DlssInfo {
    crate::upscaling::inspect::scan_dlss(install_dir)
}

pub fn read_game_settings(game: &mut crate::models::Game, library_dir: &Path) {
    let prefix = crate::steam::prefix::declared_prefix(
        library_dir,
        &game.id,
        game.launch_options.as_deref(),
    );
    read_prefix_settings(game, &prefix);
}

pub(crate) fn read_prefix_settings(
    game: &mut crate::models::Game,
    prefix: &crate::steam::prefix::PrefixResolution,
) {
    if game.id != "1091500" {
        return;
    }
    if let Some(location) = prefix.available()
        && let Some(info) = &mut game.dlss
    {
        settings::read_cyberpunk(&location.path, info);
        if info.settings_source.is_some() {
            let source = match location.source {
                crate::steam::prefix::PrefixSource::LocalInspection => "local inspection override",
                crate::steam::prefix::PrefixSource::SteamCompatData => "Steam-declared compatdata",
                crate::steam::prefix::PrefixSource::LibraryDefault => "library default prefix",
            };
            info.settings_source = Some(format!(
                "Cyberpunk 2077 saved settings ({source}; not runtime evidence)"
            ));
        }
    }
}
