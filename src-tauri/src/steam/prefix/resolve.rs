use super::*;
use crate::{
    params::launch_options::{LaunchText, TokenKind},
    settings::AppSettings,
    steam::{context::SteamContext, parse_app_manifest, parse_game_metadata},
};
use std::{fs, io, path::Path};

impl SteamContext {
    /// Refresh installation, library, account, launch text and tool metadata on every call.
    pub fn prefix_context(
        &self,
        request: PrefixRequest<'_>,
        settings: &AppSettings,
    ) -> io::Result<GamePrefixContext> {
        let fresh = self.refresh()?;
        if let Some(root) = &settings.selected_steam_root
            && super::super::context::InstallationId::read(root)? != fresh.installation
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Selected Steam root differs",
            ));
        }
        if request.library.installation != fresh.installation
            || !fresh
                .libraries
                .iter()
                .any(|library| &library.id == request.library)
            || request.app_id.parse::<std::num::NonZeroU32>().is_err()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Game context changed",
            ));
        }
        let manifest = request
            .library
            .root
            .join(format!("steamapps/appmanifest_{}.acf", request.app_id));
        let game = parse_app_manifest(&manifest)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Game manifest unavailable"))?;
        if game.id != request.app_id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Game identity changed",
            ));
        }
        let account = fresh.account(request.account)?;
        let runtime = match account {
            None if fresh.accounts.len() > 1 => {
                PrefixResolution::Unknown(PrefixIssue::AccountSelectionRequired)
            }
            Some(account) => {
                let path = fresh
                    .installation
                    .root()
                    .join("userdata")
                    .join(account.user_id)
                    .join("config/localconfig.vdf");
                match parse_game_metadata(&path) {
                    Ok(metadata) => declared_prefix(
                        &request.library.root,
                        request.app_id,
                        metadata
                            .get(request.app_id)
                            .and_then(|game| game.launch_options.as_deref()),
                    ),
                    Err(_) => PrefixResolution::Unknown(PrefixIssue::AccountMetadataUnavailable),
                }
            }
            None => declared_prefix(&request.library.root, request.app_id, None),
        };
        let overrides: Vec<_> = settings
            .prefix_overrides
            .iter()
            .filter(|entry| {
                entry.installation == fresh.installation
                    && entry.library_root == request.library.root
                    && entry.app_id == request.app_id
            })
            .collect();
        let inspection = match overrides.as_slice() {
            [] => runtime.clone(),
            [entry] => locate(&entry.pfx, PrefixSource::LocalInspection),
            _ => PrefixResolution::Unknown(PrefixIssue::ConflictingOverrides),
        };
        let conflict = match (&inspection, &runtime) {
            (PrefixResolution::Located(local), PrefixResolution::Located(runtime)) => {
                local.path != runtime.path
            }
            (PrefixResolution::Located(_), PrefixResolution::Unknown(_))
            | (PrefixResolution::Unknown(_), PrefixResolution::Located(_))
            | (PrefixResolution::Unknown(_), PrefixResolution::Unknown(_)) => false,
        };
        Ok(GamePrefixContext {
            inspection,
            declared_runtime: runtime,
            inspection_only_override: !overrides.is_empty(),
            local_runtime_conflict: conflict,
            selected_tool: tools::selected_tool(&fresh, request.app_id),
            runtime_observed: false,
        })
    }
}

pub(crate) fn declared_prefix(
    library: &Path,
    app_id: &str,
    launch: Option<&str>,
) -> PrefixResolution {
    let text = LaunchText::parse(launch.unwrap_or_default());
    let assignments: Vec<_> = text
        .tokens()
        .iter()
        .filter_map(|token| match &token.kind {
            TokenKind::Assignment { key, value } if key == "STEAM_COMPAT_DATA_PATH" => Some(value),
            TokenKind::Assignment { .. }
            | TokenKind::Wrapper(_)
            | TokenKind::Command
            | TokenKind::Argument(_) => None,
        })
        .collect();
    if assignments.len() > 1 {
        return PrefixResolution::Unknown(PrefixIssue::AmbiguousAssignment);
    }
    if launch.is_some_and(|text| !text.trim().is_empty()) && !text.issues().is_empty() {
        return PrefixResolution::Unknown(PrefixIssue::UnsupportedLaunch);
    }
    match assignments.as_slice() {
        [root] => {
            let root = Path::new(root);
            if !crate::settings::persistence_path_valid(root) {
                return PrefixResolution::Located(PrefixLocation {
                    path: root.to_path_buf(),
                    source: PrefixSource::SteamCompatData,
                    availability: PrefixAvailability::InvalidPath,
                });
            }
            locate(&root.join("pfx"), PrefixSource::SteamCompatData)
        }
        [] => locate(
            &library.join(format!("steamapps/compatdata/{app_id}/pfx")),
            PrefixSource::LibraryDefault,
        ),
        _ => PrefixResolution::Unknown(PrefixIssue::AmbiguousAssignment),
    }
}

fn locate(path: &Path, source: PrefixSource) -> PrefixResolution {
    let availability = if !crate::settings::persistence_path_valid(path) {
        PrefixAvailability::InvalidPath
    } else {
        match fs::read_dir(path).and_then(|_| fs::read_dir(path.join("drive_c"))) {
            Ok(_) => PrefixAvailability::Available,
            Err(error) => match error.kind() {
                io::ErrorKind::NotFound => PrefixAvailability::Missing,
                io::ErrorKind::PermissionDenied => PrefixAvailability::Denied,
                io::ErrorKind::NotADirectory => PrefixAvailability::WrongKind,
                _ => PrefixAvailability::Unavailable,
            },
        }
    };
    PrefixResolution::Located(PrefixLocation {
        path: path.canonicalize().unwrap_or_else(|_| path.to_path_buf()),
        source,
        availability,
    })
}
