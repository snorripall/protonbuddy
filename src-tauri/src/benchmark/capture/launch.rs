use super::*;
use crate::{
    models::{LaunchSnapshot, LaunchTarget},
    params::launch_options::{AssignmentEdit, LaunchText, TokenKind},
    upscaling::launch_options::LaunchRevision,
};
use std::collections::BTreeMap;

const KEYS: [&str; 6] = [
    "output_folder",
    "autostart_log",
    "log_interval",
    "log_duration",
    "permit_upload",
    "upload_logs",
];
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CaptureDelta {
    before: Vec<Option<String>>,
    after: Vec<String>,
    hud_before: Option<String>,
    config_absent: bool,
}
fn grammar() -> CaptureError {
    CaptureError::new(CaptureStage::Prepare, CaptureIssue::ConfigGrammar)
}
fn assignments(text: &str) -> Result<BTreeMap<String, String>> {
    let text = if text.is_empty() { "%command%" } else { text };
    let parsed = LaunchText::parse(text);
    if !parsed.issues().is_empty() {
        return Err(CaptureError::new(
            CaptureStage::Prepare,
            CaptureIssue::LaunchGrammar,
        ));
    }
    Ok(parsed
        .tokens()
        .iter()
        .filter_map(|token| match &token.kind {
            TokenKind::Assignment { key, value } => Some((key.clone(), value.clone())),
            TokenKind::Wrapper(_) | TokenKind::Command | TokenKind::Argument(_) => None,
        })
        .collect())
}
// MangoHUD's pinned parser also treats : ; = and backslash escapes as grammar.
// Only the unambiguous comma/literal subset is editable; retain unsupported text.
fn config(value: &str) -> Result<Vec<(&str, &str)>> {
    let mut result = Vec::new();
    if value.is_empty() {
        return Ok(result);
    }
    for part in value.split(',') {
        let (key, val) = part.split_once('=').unwrap_or((part, "1"));
        if key.is_empty()
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || val.is_empty()
            || val
                .chars()
                .any(|ch| ch.is_control() || ":;=\\$`'\"".contains(ch))
            || part.trim() != part
            || result.iter().any(|(k, _)| k == &key)
            || matches!(key, "preset" | "read_cfg" | "config" | "include")
        {
            return Err(grammar());
        }
        result.push((key, val));
    }
    Ok(result)
}
impl CaptureDelta {
    pub fn prepare(
        target: &CaptureTarget,
        revision: &LaunchRevision,
        directory: &std::path::Path,
        duration: u32,
    ) -> Result<(Self, String)> {
        let folder = directory.to_str().ok_or_else(grammar)?;
        if !folder
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-._".contains(&b))
        {
            return Err(grammar());
        }
        let vars = assignments(revision.text())?;
        if vars.contains_key("MANGOHUD_CONFIGFILE")
            || vars
                .get("MANGOHUD")
                .is_some_and(|s| !matches!(s.as_str(), "0" | "1"))
        {
            return Err(grammar());
        }
        let entries = config(vars.get("MANGOHUD_CONFIG").map_or("", String::as_str))?;
        let after = vec![
            folder.into(),
            "1".into(),
            "0".into(),
            duration.to_string(),
            "0".into(),
            "0".into(),
        ];
        let before: Vec<_> = KEYS
            .iter()
            .map(|key| {
                entries
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| (*v).to_owned())
            })
            .collect();
        if before
            .iter()
            .zip(&after)
            .any(|(old, new)| old.as_ref().is_some_and(|old| old != new))
        {
            return Err(grammar());
        }
        let delta = Self {
            before,
            after,
            hud_before: vars.get("MANGOHUD").cloned(),
            config_absent: !vars.contains_key("MANGOHUD_CONFIG"),
        };
        let merged = delta.configured(
            &entries,
            vars.get("MANGOHUD_CONFIG").map_or("", String::as_str),
        );
        let preview = rewrite(
            target,
            revision,
            &[
                AssignmentEdit {
                    key: "MANGOHUD_CONFIG",
                    value: Some(&merged),
                },
                AssignmentEdit {
                    key: "MANGOHUD",
                    value: Some("1"),
                },
            ],
        )?;
        Ok((delta, preview))
    }
    fn configured(&self, entries: &[(&str, &str)], input: &str) -> String {
        let mut parts: Vec<String> = if input.is_empty() {
            Vec::new()
        } else {
            input.split(',').map(str::to_owned).collect()
        };
        parts.extend(
            KEYS.iter()
                .zip(&self.after)
                .filter(|(k, _)| !entries.iter().any(|(key, _)| key == *k))
                .map(|(k, v)| format!("{k}={v}")),
        );
        parts.join(",")
    }
    pub fn require_owned(&self, revision: &LaunchRevision) -> Result<()> {
        let vars = assignments(revision.text())?;
        let entries = config(vars.get("MANGOHUD_CONFIG").map_or("", String::as_str))?;
        if vars.get("MANGOHUD").map(String::as_str) != Some("1")
            || vars.contains_key("MANGOHUD_CONFIGFILE")
            || self.after.len() != 6
            || self.before.len() != 6
            || KEYS
                .iter()
                .zip(&self.after)
                .any(|(key, value)| !entries.contains(&(*key, value.as_str())))
        {
            return Err(CaptureError::new(
                CaptureStage::Observe,
                CaptureIssue::ForeignEdit,
            ));
        }
        Ok(())
    }
}
fn rewrite(
    target: &CaptureTarget,
    revision: &LaunchRevision,
    edits: &[AssignmentEdit<'_>],
) -> Result<String> {
    // Revision-binding is also performed again by the native publication adapter.
    let target: LaunchTarget = target.launch_target()?;
    let text = if revision.text().is_empty() {
        "%command%"
    } else {
        revision.text()
    };
    let snapshot = LaunchSnapshot::new(&target, revision.revision().as_str().as_bytes(), text);
    snapshot.rewrite(&snapshot, edits).map_err(|_| grammar())
}

mod publication;
pub(super) use publication::{publish, restore};
