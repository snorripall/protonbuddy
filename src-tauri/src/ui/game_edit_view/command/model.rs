use super::*;
use protonbuddy_lib::models::{EnvVarEntry, GameConfigurationToggles};

/// Recover only standalone literal tokens, not lookalikes inside quoted values.
pub(in crate::ui::game_edit_view) fn parse_options(
    options: &str,
) -> (
    GameConfigurationToggles,
    Vec<EnvVarEntry>,
    Vec<String>,
    Vec<String>,
) {
    let parsed = LaunchText::parse(options);
    let has_target = parsed
        .tokens()
        .iter()
        .any(|token| matches!(token.kind, TokenKind::Command));
    let mut toggles = GameConfigurationToggles::default();
    let mut env = Vec::new();
    let mut wrappers = Vec::new();
    let mut args = Vec::new();
    for token in parsed.tokens() {
        let raw = &options[token.span.clone()];
        match &token.kind {
            TokenKind::Assignment { key, .. } => match raw {
                "DXVK_ASYNC=1" => toggles.async_compute = true,
                "PROTON_NO_ESYNC=1" => toggles.disable_esync = true,
                "PROTON_USE_WINED3D=0" => toggles.force_vulkan = true,
                "PROTON_USE_WINED3D=1" => toggles.force_opengl = true,
                "PROTON_ENABLE_NVAPI=1" => toggles.nvidia_api = true,
                _ => {
                    if has_target {
                        env.push(EnvVarEntry {
                            key: key.clone(),
                            value: raw[key.len() + 1..].into(),
                        });
                    }
                }
            },
            TokenKind::Wrapper(_) => {
                if raw == "gamemoderun" {
                    toggles.game_mode = true;
                } else if has_target {
                    wrappers.push(raw.into());
                }
            }
            TokenKind::Command => {}
            TokenKind::Argument(_) => args.push(raw.into()),
        }
    }
    (toggles, env, wrappers, args)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quoted_lookalikes_and_wrapper_parameters_remain_literal_custom_content() {
        // Given preset lookalikes in a value and an equals-bearing wrapper parameter.
        let text = "QA_NOTE='gamemoderun DXVK_ASYNC=1' qa-wrapper --limit=60 %command% -novid";
        // When loading the exact source into the bottom-panel model.
        let (toggles, env, wrappers, args) = parse_options(text);
        // Then only the real token categories are recovered; no booster is invented.
        assert!(!toggles.game_mode);
        assert!(!toggles.async_compute);
        assert_eq!(env.len(), 1);
        assert_eq!(env[0].value, "'gamemoderun DXVK_ASYNC=1'");
        assert_eq!(wrappers, ["qa-wrapper", "--limit=60"]);
        assert_eq!(args, ["-novid"]);
    }
}
