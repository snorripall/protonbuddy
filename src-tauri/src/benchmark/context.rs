//! Copy supplied Steam observations once; never resolve historical settings.
use super::types::*;
use crate::{
    params::launch_options::{LaunchText, TokenKind},
    steam::{
        context::{InstalledGame, SteamContext},
        prefix::{GamePrefixContext, PrefixResolution, SelectedTool},
    },
};
use sha2::{Digest, Sha256};

pub struct SnapshotInput<'a> {
    pub context_id: ContextId,
    pub steam: &'a SteamContext,
    pub game: &'a InstalledGame,
    pub prefix: Option<&'a GamePrefixContext>,
    /// Time of the caller's observation, not an invented import timestamp.
    pub observed_at_unix_ms: Option<u64>,
}

/// Snapshot available declarations and manifest facts, redacting launch text/paths.
///
/// # Errors
/// Refuses a game from a foreign installation or an unserializable identity.
pub fn snapshot(input: SnapshotInput<'_>) -> Result<BenchmarkContext, super::store::StoreError> {
    use super::store::StoreError;
    if input.game.library.installation != input.steam.installation {
        return Err(StoreError::ForeignCapture);
    }
    let identity = serde_json::to_vec(&input.steam.installation)?;
    let mut declared = DeclaredSettings::default();
    if let Some(text) = &input.game.game.launch_options {
        let launch = LaunchText::parse(text);
        let mut unknown = !launch.issues().is_empty();
        if !unknown {
            for token in launch.tokens() {
                match &token.kind {
                    TokenKind::Assignment { key, value } if recognized(key, value) => {
                        declared
                            .recognized_launch_settings
                            .push((key.clone(), value.clone()));
                    }
                    TokenKind::Wrapper(name)
                        if matches!(name.as_str(), "mangohud" | "gamemoderun") =>
                    {
                        declared
                            .recognized_launch_settings
                            .push((name.clone(), "1".into()));
                    }
                    TokenKind::Command => {}
                    TokenKind::Assignment { .. }
                    | TokenKind::Wrapper(_)
                    | TokenKind::Argument(_) => {
                        unknown = true;
                    }
                }
            }
        }
        if unknown {
            declared.unknown_launch_sha256 = Some(format!("{:x}", Sha256::digest(text.as_bytes())));
            declared.unknown_launch_redacted = true;
        }
    }
    if let Some(prefix) = input.prefix {
        declared.proton_tool = match &prefix.selected_tool {
            SelectedTool::Selected { name, version, .. } => Some(DeclaredTool {
                name: name.clone(),
                version: version.clone(),
                source: "Steam compatibility mapping; runtime unobserved".into(),
            }),
            SelectedTool::Unknown(_) => None,
        };
        declared.prefixes = [
            ("inspection", &prefix.inspection),
            ("declared_runtime", &prefix.declared_runtime),
        ]
        .into_iter()
        .map(|(role, resolution)| {
            let (path_sha256, source, availability) = match resolution {
                PrefixResolution::Located(location) => (
                    Some(format!(
                        "{:x}",
                        Sha256::digest(location.path.as_os_str().as_encoded_bytes())
                    )),
                    format!("{:?}", location.source),
                    format!("{:?}", location.availability),
                ),
                PrefixResolution::Unknown(issue) => (None, "Unknown".into(), format!("{issue:?}")),
            };
            RedactedPrefix {
                role: role.into(),
                path_sha256,
                source,
                availability,
                redacted: true,
            }
        })
        .collect();
    }
    Ok(BenchmarkContext {
        schema_version: RecordVersion::V1,
        context_id: input.context_id,
        declared,
        observed: ObservedContext {
            observed_at_unix_ms: input.observed_at_unix_ms,
            source: Some(
                "Steam manifest snapshot; launch/prefix/tool are declared, runtime unobserved"
                    .into(),
            ),
            installation_id: Some(format!("{:x}", Sha256::digest(identity))),
            game_id: Some(input.game.game.id.clone()),
            build_id: input.game.game.buildid.map(|id| id.to_string()),
            ..Default::default()
        },
    })
}

pub(crate) fn recognized(key: &str, value: &str) -> bool {
    matches!(value, "0" | "1")
        && matches!(
            key,
            "PROTON_NO_ESYNC"
                | "PROTON_NO_FSYNC"
                | "PROTON_USE_WINED3D"
                | "DXVK_ASYNC"
                | "PROTON_ENABLE_NVAPI"
                | "mangohud"
                | "gamemoderun"
        )
}
