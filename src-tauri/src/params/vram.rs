//! Reported VRAM limits stored in the existing custom environment variables.

use crate::models::EnvVarEntry;

const CONFIG_ENV: &str = "DXVK_CONFIG";
const LIMIT_KEY: &str = "dxgi.maxDeviceMemory";

/// Clamp an existing override when physical GPU capacity is known.
pub fn cap_reported_limit_mb(env_vars: &mut Vec<EnvVarEntry>, max_mb: Option<u32>) {
    if let (Some(limit), Some(max)) = (reported_limit_mb(env_vars), max_mb)
        && limit > max
    {
        set_reported_limit_mb(env_vars, Some(max));
    }
}

/// Reads the effective last assignment; a missing, invalid, or zero limit is Off.
pub fn reported_limit_mb(env_vars: &[EnvVarEntry]) -> Option<u32> {
    let entry = env_vars.iter().rfind(|entry| entry.key == CONFIG_ENV)?;
    let config = shell_value(&entry.value);
    let value = config
        .split(';')
        .filter_map(|setting| setting.split_once('='))
        .filter(|(key, _)| key.trim() == LIMIT_KEY)
        .map(|(_, value)| value.trim().trim_matches('"'))
        .next_back()?;
    match value.parse() {
        Ok(0) | Err(_) => None,
        Ok(limit) => Some(limit),
    }
}

/// Updates only the reported VRAM key in the effective `DXVK_CONFIG`.
///
/// `None` and zero remove the key. Superseded environment assignments are
/// discarded, and the remaining value is quoted for shell-safe composition.
pub fn set_reported_limit_mb(env_vars: &mut Vec<EnvVarEntry>, limit_mb: Option<u32>) {
    let last = env_vars.iter().rposition(|entry| entry.key == CONFIG_ENV);
    let config = last
        .map(|index| shell_value(&env_vars[index].value))
        .unwrap_or_default();
    let mut settings: Vec<&str> = config
        .split(';')
        .map(str::trim)
        .filter(|setting| !setting.is_empty())
        .filter(
            |setting| !matches!(setting.split_once('='), Some((key, _)) if key.trim() == LIMIT_KEY),
        )
        .collect();
    let limit_setting = limit_mb
        .filter(|limit| *limit != 0)
        .map(|limit| format!("{LIMIT_KEY} = {limit}"));
    if let Some(setting) = &limit_setting {
        settings.push(setting);
    }
    let value = (!settings.is_empty()).then(|| shell_quote(&settings.join("; ")));

    match (last, value) {
        (Some(last), Some(value)) => {
            env_vars[last].value = value;
            for index in (0..last).rev() {
                if env_vars[index].key == CONFIG_ENV {
                    env_vars.remove(index);
                }
            }
        }
        (Some(_), None) => env_vars.retain(|entry| entry.key != CONFIG_ENV),
        (None, Some(value)) => env_vars.push(EnvVarEntry {
            key: CONFIG_ENV.to_string(),
            value,
        }),
        (None, None) => {}
    }
}

// Decode shell quoting without evaluating expansions or running a shell.
fn shell_value(raw: &str) -> String {
    let mut value = String::new();
    let mut quote = None;
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        match (quote, ch) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (None, '\'' | '"') => quote = Some(ch),
            (Some('\''), _) => value.push(ch),
            (None | Some('"'), '\\') => match chars.peek().copied() {
                Some('\n') => {
                    chars.next();
                }
                Some(next) if quote.is_none() || matches!(next, '$' | '`' | '"' | '\\') => {
                    value.push(next);
                    chars.next();
                }
                _ => value.push(ch),
            },
            _ => value.push(ch),
        }
    }
    value
}

fn shell_quote(value: &str) -> String {
    let mut quoted = String::from("\"");
    for ch in value.chars() {
        if matches!(ch, '\\' | '"' | '$' | '`') {
            quoted.push('\\');
        }
        quoted.push(ch);
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(key: &str, value: &str) -> EnvVarEntry {
        EnvVarEntry {
            key: key.to_string(),
            value: value.to_string(),
        }
    }

    #[test]
    fn caps_oversized_override_without_losing_other_settings() {
        // Given an override larger than the installed GPU.
        let mut env_vars = vec![env(
            CONFIG_ENV,
            "\"dxgi.maxFrameLatency = 1; dxgi.maxDeviceMemory = 32768\"",
        )];
        // When applying the detected 10 GiB ceiling.
        cap_reported_limit_mb(&mut env_vars, Some(10240));
        // Then the override is capped and unrelated settings survive.
        assert_eq!(reported_limit_mb(&env_vars), Some(10240));
        assert_eq!(
            env_vars[0].value,
            "\"dxgi.maxFrameLatency = 1; dxgi.maxDeviceMemory = 10240\""
        );
    }

    #[test]
    fn preserves_valid_or_unknown_capacity_overrides() {
        // Given valid overrides, Off, or an unavailable capacity query.
        for (value, max) in [
            ("dxgi.maxDeviceMemory = 8192", Some(10240)),
            ("dxgi.maxDeviceMemory = 10240", Some(10240)),
            ("dxgi.maxDeviceMemory = 0", Some(10240)),
            ("dxgi.maxDeviceMemory = 32768", None),
        ] {
            let mut env_vars = vec![env(CONFIG_ENV, value)];
            // When checking the ceiling.
            cap_reported_limit_mb(&mut env_vars, max);
            // Then no valid or unverifiable setting is rewritten.
            assert_eq!(env_vars[0].value, value);
        }
    }

    #[test]
    fn reported_limit_is_off_when_missing_zero_or_invalid() {
        // Given
        let cases = [
            vec![],
            vec![env("OTHER", "dxgi.maxDeviceMemory = 9216")],
            vec![env(CONFIG_ENV, "dxgi.maxFrameLatency = 1")],
            vec![env(CONFIG_ENV, "\"dxgi.maxDeviceMemory = 0\"")],
            vec![env(CONFIG_ENV, "dxgi.maxDeviceMemory = -1")],
            vec![env(CONFIG_ENV, "dxgi.maxDeviceMemory = invalid")],
            vec![env(CONFIG_ENV, "dxgi.maxDeviceMemory = 4294967296")],
        ];

        for env_vars in cases {
            // When
            let limit = reported_limit_mb(&env_vars);

            // Then
            assert_eq!(limit, None, "{env_vars:?}");
        }
    }

    #[test]
    fn reported_limit_reads_shell_quote_and_escape_forms() {
        // Given
        let cases = [
            "dxgi.maxDeviceMemory=9216",
            "\"dxgi.maxDeviceMemory = 9216\"",
            "'dxgi.maxDeviceMemory = 9216'",
            r#"dxgi.maxDeviceMemory\ =\ 9216"#,
            r#""dxgi."maxDeviceMemory' = 9216'"#,
            r#"'dxgi.maxDeviceMemory = "9216"'"#,
            "dxgi.maxDeviceMemory = 4096; dxgi.maxDeviceMemory = 9216",
        ];

        for value in cases {
            let env_vars = vec![env(CONFIG_ENV, value)];

            // When
            let limit = reported_limit_mb(&env_vars);

            // Then
            assert_eq!(limit, Some(9216), "{value}");
        }
    }

    #[test]
    fn updates_existing_limit_without_losing_other_settings() {
        // Given
        let cases = [
            "dxgi.maxFrameLatency = 1; dxgi.maxDeviceMemory = 4096; d3d9.maxDeviceMemory = 2048",
            "\"dxgi.maxFrameLatency = 1; dxgi.maxDeviceMemory = 4096; d3d9.maxDeviceMemory = 2048\"",
            "'dxgi.maxFrameLatency = 1; dxgi.maxDeviceMemory = 4096; d3d9.maxDeviceMemory = 2048'",
        ];

        for value in cases {
            let mut env_vars = vec![
                env("BEFORE", "'keep this'"),
                env(CONFIG_ENV, value),
                env("AFTER", r#"keep\ this"#),
            ];

            // When
            set_reported_limit_mb(&mut env_vars, Some(9216));

            // Then
            assert_eq!(reported_limit_mb(&env_vars), Some(9216));
            assert_eq!(env_vars.len(), 3);
            assert_eq!(env_vars[0].key, "BEFORE");
            assert_eq!(env_vars[0].value, "'keep this'");
            assert_eq!(
                env_vars[1].value,
                "\"dxgi.maxFrameLatency = 1; d3d9.maxDeviceMemory = 2048; dxgi.maxDeviceMemory = 9216\""
            );
            assert_eq!(env_vars[2].key, "AFTER");
            assert_eq!(env_vars[2].value, r#"keep\ this"#);
        }
    }

    #[test]
    fn adds_shell_quoted_limit_when_no_config_exists() {
        // Given
        let mut env_vars = vec![env("OTHER", "1")];

        // When
        set_reported_limit_mb(&mut env_vars, Some(9216));

        // Then
        assert_eq!(env_vars.len(), 2);
        assert_eq!(env_vars[1].key, CONFIG_ENV);
        assert_eq!(env_vars[1].value, "\"dxgi.maxDeviceMemory = 9216\"");
        assert_eq!(reported_limit_mb(&env_vars), Some(9216));
    }

    #[test]
    fn removes_only_limit_when_other_config_is_present() {
        // Given
        let mut env_vars = vec![env(
            CONFIG_ENV,
            "'dxgi.maxDeviceMemory = 4096; dxgi.maxFrameLatency = 1; dxgi.maxDeviceMemory = 8192; d3d9.maxDeviceMemory = 2048'",
        )];

        // When
        set_reported_limit_mb(&mut env_vars, None);

        // Then
        assert_eq!(reported_limit_mb(&env_vars), None);
        assert_eq!(env_vars.len(), 1);
        assert_eq!(
            env_vars[0].value,
            "\"dxgi.maxFrameLatency = 1; d3d9.maxDeviceMemory = 2048\""
        );
    }

    #[test]
    fn removes_empty_config_when_limit_is_disabled() {
        // Given
        for limit in [None, Some(0)] {
            let mut env_vars = vec![
                env(CONFIG_ENV, "\"dxgi.maxDeviceMemory = 4096\""),
                env("OTHER", "1"),
            ];

            // When
            set_reported_limit_mb(&mut env_vars, limit);

            // Then
            assert_eq!(env_vars.len(), 1);
            assert_eq!(env_vars[0].key, "OTHER");
            assert_eq!(env_vars[0].value, "1");
        }
    }

    #[test]
    fn disabling_default_does_not_add_config() {
        // Given
        let mut env_vars = vec![env("OTHER", "1")];

        // When
        set_reported_limit_mb(&mut env_vars, None);

        // Then
        assert_eq!(env_vars.len(), 1);
        assert_eq!(env_vars[0].key, "OTHER");
        assert_eq!(env_vars[0].value, "1");
    }

    #[test]
    fn reads_only_the_last_environment_assignment() {
        // Given
        for (last, expected) in [
            ("dxgi.maxDeviceMemory = 9216", Some(9216)),
            ("dxgi.maxDeviceMemory = 0", None),
            ("dxgi.maxDeviceMemory = invalid", None),
            ("dxgi.maxFrameLatency = 1", None),
        ] {
            let env_vars = vec![
                env(CONFIG_ENV, "dxgi.maxDeviceMemory = 4096"),
                env(CONFIG_ENV, last),
            ];

            // When
            let limit = reported_limit_mb(&env_vars);

            // Then
            assert_eq!(limit, expected);
        }
    }

    #[test]
    fn deduplicates_config_using_only_effective_settings() {
        // Given
        let mut env_vars = vec![
            env(CONFIG_ENV, "'dxgi.maxDeviceMemory = 4096; obsolete = True'"),
            env("OTHER", "1"),
            env(CONFIG_ENV, "'dxgi.maxFrameLatency = 1'"),
            env("AFTER", "2"),
        ];

        // When
        set_reported_limit_mb(&mut env_vars, Some(9216));

        // Then
        assert_eq!(env_vars.len(), 3);
        assert_eq!(env_vars[0].key, "OTHER");
        assert_eq!(env_vars[1].key, CONFIG_ENV);
        assert_eq!(
            env_vars[1].value,
            "\"dxgi.maxFrameLatency = 1; dxgi.maxDeviceMemory = 9216\""
        );
        assert_eq!(env_vars[2].key, "AFTER");
    }

    #[test]
    fn disabling_does_not_restore_superseded_assignments() {
        // Given
        let mut env_vars = vec![
            env(CONFIG_ENV, "dxgi.maxDeviceMemory = 4096; obsolete = True"),
            env(CONFIG_ENV, "dxgi.maxDeviceMemory = 8192"),
        ];

        // When
        set_reported_limit_mb(&mut env_vars, None);

        // Then
        assert!(env_vars.is_empty());
    }

    #[test]
    fn quotes_preserved_settings_without_shell_expansion() {
        // Given
        let mut env_vars = vec![env(
            CONFIG_ENV,
            r#"'dxgi.custom = "O'\''Reilly $HOME `id` C:\games"; dxgi.maxDeviceMemory = 4096'"#,
        )];

        // When
        set_reported_limit_mb(&mut env_vars, Some(9216));

        // Then
        assert_eq!(
            env_vars[0].value,
            r#""dxgi.custom = \"O'Reilly \$HOME \`id\` C:\\games\"; dxgi.maxDeviceMemory = 9216""#
        );
        assert_eq!(reported_limit_mb(&env_vars), Some(9216));
    }

    #[test]
    fn decodes_double_quote_escapes_without_losing_literal_backslashes() {
        // Given
        let mut env_vars = vec![env(
            CONFIG_ENV,
            r#""dxgi.custom = \"C:\games \$HOME \`id\`\"; dxgi.maxDeviceMemory = 4096""#,
        )];

        // When
        set_reported_limit_mb(&mut env_vars, Some(9216));

        // Then
        assert_eq!(
            env_vars[0].value,
            r#""dxgi.custom = \"C:\\games \$HOME \`id\`\"; dxgi.maxDeviceMemory = 9216""#
        );
    }
}
