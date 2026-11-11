//! Literal, immutable command snapshots. Never evaluates or executes launch text.
use protonbuddy_lib::params::launch_options::{LaunchError, LaunchText, LaunchToken, TokenKind};

mod model;
mod source;
pub(super) use model::parse_options;
pub(super) use source::{insert, reconcile, replace_row};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OverrideKind {
    Env,
    Wrapper,
    Argument,
}
impl OverrideKind {
    pub const ALL: [Self; 3] = [Self::Env, Self::Wrapper, Self::Argument];
    pub const fn label(self) -> &'static str {
        match self {
            Self::Env => "ENV VAR",
            Self::Wrapper => "WRAPPER",
            Self::Argument => "LAUNCH ARG",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RowId {
    pub kind: OverrideKind,
    pub index: usize,
}
#[derive(Debug, Clone)]
pub(super) struct CommandSnapshot {
    text: String,
    tokens: Vec<LaunchToken>,
    issues: Vec<LaunchError>,
}
impl CommandSnapshot {
    pub fn new(text: String) -> Self {
        let parsed = LaunchText::parse(&text);
        let tokens = parsed.tokens().to_vec();
        let issues = parsed.issues().to_vec();
        Self {
            text,
            tokens,
            issues,
        }
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn tokens(&self) -> &[LaunchToken] {
        &self.tokens
    }
    pub fn feedback(&self) -> String {
        if !self.issues.is_empty() {
            return format!(
                "Static check blocked: {}",
                self.issues
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        let mut counts = [0usize; 3];
        for token in &self.tokens {
            match token.kind {
                TokenKind::Assignment { .. } => counts[0] += 1,
                TokenKind::Wrapper(_) => counts[1] += 1,
                TokenKind::Command => {}
                TokenKind::Argument(_) => counts[2] += 1,
            }
        }
        format!(
            "Static syntax valid: {} env, {} wrappers, one %command% target, {} args. Nothing executed; runtime support is not tested.",
            counts[0], counts[1], counts[2]
        )
    }
    pub fn editable(&self) -> bool {
        self.issues.is_empty()
    }
}
fn kind(token: &TokenKind) -> Option<OverrideKind> {
    match token {
        TokenKind::Assignment { .. } => Some(OverrideKind::Env),
        TokenKind::Wrapper(_) => Some(OverrideKind::Wrapper),
        TokenKind::Command => None,
        TokenKind::Argument(_) => Some(OverrideKind::Argument),
    }
}

/// Each field is a single literal word; quotes and escapes remain byte-for-byte.
pub(super) fn draft(kind: OverrideKind, key: &str, value: &str) -> Result<String, String> {
    let key = key.trim_matches([' ', '\t']);
    let value = value.trim_matches([' ', '\t']);
    if key.is_empty() {
        return Err("Enter a key, wrapper command, or launch argument.".into());
    }
    let one_word = |raw: &str| -> Result<(), String> {
        let probe = format!("{raw} %command%");
        let parsed = LaunchText::parse(&probe);
        if let Some(issue) = parsed.issues().first() {
            return Err(issue.to_string());
        }
        if parsed.tokens().len() != 2 {
            return Err("Use one literal token per field; quote whitespace.".into());
        }
        Ok(())
    };
    match kind {
        OverrideKind::Env => {
            let assignment = format!("{key}={value}");
            one_word(&assignment)?;
            let probe = format!("{assignment} %command%");
            let parsed = LaunchText::parse(&probe);
            if !matches!(parsed.tokens().first().map(|token| &token.kind), Some(TokenKind::Assignment { key: parsed_key, .. }) if parsed_key == key)
            {
                return Err("Use an environment key with ASCII letters, digits, or underscore; start with a letter or underscore.".into());
            }
            Ok(assignment)
        }
        OverrideKind::Wrapper | OverrideKind::Argument => {
            one_word(key)?;
            let probe = format!("{key} %command%");
            if !matches!(
                LaunchText::parse(&probe)
                    .tokens()
                    .first()
                    .map(|token| &token.kind),
                Some(TokenKind::Wrapper(_))
            ) {
                return Err(
                    "Enter a literal command or argument, not an assignment or target.".into(),
                );
            }
            if !value.is_empty() {
                one_word(value)?;
            }
            Ok(if value.is_empty() {
                key.into()
            } else {
                format!("{key} {value}")
            })
        }
    }
}

pub(super) fn managed_env(entry: &protonbuddy_lib::models::EnvVarEntry) -> bool {
    let raw = format!("{}={}", entry.key, entry.value);
    if super::PRESET_ENV_VARS.contains(&raw.as_str()) {
        return true;
    }
    if entry.key != "DXVK_CONFIG" {
        return false;
    }
    let probe = format!("{raw} %command%");
    let parsed = LaunchText::parse(&probe);
    match parsed.tokens().first().map(|token| &token.kind) {
        Some(TokenKind::Assignment { value, .. }) => {
            let settings: Vec<_> = value
                .split(';')
                .filter(|setting| !setting.trim().is_empty())
                .collect();
            !settings.is_empty() && settings.iter().all(|setting| matches!(setting.split_once('='), Some((key, _)) if key.trim() == "dxgi.maxDeviceMemory"))
        }
        Some(TokenKind::Wrapper(_) | TokenKind::Command | TokenKind::Argument(_)) | None => false,
    }
}

#[cfg(test)]
mod tests;
