//! Fresh library scans and the legacy explicit-config adapter.
use super::{context, get_app_types, is_game_type, parse_app_manifest, parse_game_metadata};
use crate::models::Game;
use std::{collections::HashMap, fs, path::Path};

impl context::SteamContext {
    /// Read fresh registered libraries and only the selected account's metadata.
    pub fn scan(
        &self,
        selected_account: Option<&context::AccountId>,
    ) -> std::io::Result<context::SteamScan> {
        self.scan_with_config(selected_account, None)
    }

    fn scan_with_config(
        &self,
        selected_account: Option<&context::AccountId>,
        injected_config: Option<&Path>,
    ) -> std::io::Result<context::SteamScan> {
        use context::{Availability, DiscoveryIssue, InstalledGame, SteamScan};
        let mut fresh = self.refresh()?;
        let account = fresh.account(selected_account)?;
        let account_file = account.as_ref().map(|account| {
            fresh
                .installation
                .root()
                .join("userdata")
                .join(&account.user_id)
                .join("config/localconfig.vdf")
        });
        let metadata = match account_file.as_deref().or(injected_config) {
            Some(file) => match parse_game_metadata(file) {
                Ok(metadata) => metadata,
                Err(_) => {
                    fresh.issues.push(DiscoveryIssue::MetadataInvalid);
                    HashMap::new()
                }
            },
            None => HashMap::new(),
        };
        let app_types = match get_app_types(fresh.installation.root()) {
            Ok(types) => types,
            Err(_) => {
                fresh.issues.push(DiscoveryIssue::AppTypesUnavailable);
                HashMap::new()
            }
        };
        let mut games = Vec::new();
        for library in &fresh.libraries {
            match library.availability {
                Availability::Available => {}
                Availability::Missing | Availability::Denied | Availability::Unavailable => {
                    continue;
                }
            }
            let entries = match fs::read_dir(library.id.root.join("steamapps")) {
                Ok(entries) => entries,
                Err(_) => {
                    fresh.issues.push(DiscoveryIssue::LibraryScanIncomplete);
                    continue;
                }
            };
            for entry in entries {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(_) => {
                        fresh.issues.push(DiscoveryIssue::LibraryScanIncomplete);
                        continue;
                    }
                };
                let path = entry.path();
                let Some(filename) = path.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                if !filename.starts_with("appmanifest_")
                    || path.extension().is_none_or(|ext| ext != "acf")
                {
                    continue;
                }
                let mut game = match parse_app_manifest(&path) {
                    Ok(game) => game,
                    Err(_) => {
                        fresh.issues.push(DiscoveryIssue::ManifestInvalid);
                        continue;
                    }
                };
                if app_types
                    .get(&game.id)
                    .is_some_and(|kind| !is_game_type(kind))
                {
                    continue;
                }
                let install_dir = Path::new(&game.path);
                if install_dir.as_os_str().is_empty()
                    || !install_dir
                        .components()
                        .all(|part| matches!(part, std::path::Component::Normal(_)))
                {
                    fresh.issues.push(DiscoveryIssue::ManifestInvalid);
                    continue;
                }
                let full_path = library.id.root.join("steamapps/common").join(install_dir);
                game.dlss = Some(crate::dlss::detect(&full_path));
                game.path = full_path.to_string_lossy().into_owned();
                if let Some(meta) = metadata.get(&game.id) {
                    game.launch_options = meta.launch_options.clone();
                    game.playtime_minutes = meta.playtime_minutes;
                    if meta.last_played.is_some() {
                        game.last_played = meta.last_played;
                    }
                }
                if injected_config.is_some() {
                    crate::dlss::read_game_settings(&mut game, &library.id.root);
                } else if game.id == "1091500" {
                    let request = super::prefix::PrefixRequest {
                        library: &library.id,
                        app_id: &game.id,
                        account: account.as_ref(),
                    };
                    if let Ok(prefix) = fresh.prefix_context(request, &fresh.settings) {
                        crate::dlss::read_prefix_settings(&mut game, &prefix.inspection);
                    }
                }
                games.push(InstalledGame {
                    library: library.id.clone(),
                    game,
                });
            }
        }
        games.sort_by(|a, b| {
            b.game
                .last_played
                .cmp(&a.game.last_played)
                .then_with(|| a.game.name.cmp(&b.game.name))
                .then_with(|| a.game.path.cmp(&b.game.path))
        });
        Ok(SteamScan {
            context: fresh,
            account,
            games,
        })
    }
}

pub fn gather_game_info(steam_path: &Path) -> Result<Vec<Game>, Box<dyn std::error::Error>> {
    let context = context::SteamContext::open(steam_path)?;
    // Preserve explicitly supplied standalone metadata for existing core callers.
    // Production discovery calls scan(), which accepts only registered accounts.
    let injected_config = steam_path.join("localconfig.vdf");
    let scan = context.scan_with_config(
        None,
        injected_config
            .is_file()
            .then_some(injected_config.as_path()),
    )?;
    Ok(scan
        .games
        .into_iter()
        .map(|installed| installed.game)
        .collect())
}
