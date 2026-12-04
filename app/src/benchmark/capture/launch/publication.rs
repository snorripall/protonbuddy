use super::*;
use crate::upscaling::{
    launch_options::{ConfigSession, LaunchEdit},
    types::Sha256Digest,
};
pub(in crate::benchmark::capture) fn publish(
    record: &mut RetainedCapture,
    revision: &LaunchRevision,
    output: &str,
) -> Result<()> {
    let vars = assignments(output)?;
    let current = assignments(revision.text())?;
    let edits: Vec<_> = ["MANGOHUD_CONFIG", "MANGOHUD"]
        .iter()
        .filter(|key| vars.get(**key) != current.get(**key))
        .map(|key| AssignmentEdit {
            key,
            value: vars.get(*key).map(String::as_str),
        })
        .collect();
    let locks = revision
        .selected()
        .lock(&record.locks, record.target.game_identity())
        .map_err(|_| publication())?;
    let session = ConfigSession::open(revision.selected()).map_err(|_| publication())?;
    let operation =
        Sha256Digest::of_bytes(format!("{}:{:?}", record.id, record.outcome.state).as_bytes());
    match session
        .stage_launch(revision, &edits, &operation, 0, &locks)
        .map_err(|_| publication())?
    {
        LaunchEdit::Unchanged => {}
        LaunchEdit::Prepared(prepared) => {
            record.transient = Some(prepared.transient().clone());
            record.persist()?;
            let receipt = prepared.publish(&locks).map_err(|_| publication())?;
            let displaced = prepared.displaced(&receipt).map_err(|_| publication())?;
            record.transient = Some(displaced.clone());
            record.persist()?;
            session
                .remove_transient(&displaced, &locks)
                .map_err(|_| publication())?;
            record.transient = None;
            record.persist()?;
        }
    }
    Ok(())
}
pub(in crate::benchmark::capture) fn restore(
    record: &mut RetainedCapture,
) -> Result<CleanupOutcome> {
    match record.outcome.cleanup {
        CleanupOutcome::NotConfigured => return Ok(CleanupOutcome::NotConfigured),
        CleanupOutcome::Pending
        | CleanupOutcome::Restored
        | CleanupOutcome::Conflict
        | CleanupOutcome::Failed(_) => {}
    }
    let revision = record.target.revision()?;
    if let Some(transient) = record.transient.clone() {
        let session = ConfigSession::open(revision.selected()).map_err(|_| publication())?;
        let locks = revision
            .selected()
            .lock(&record.locks, record.target.game_identity())
            .map_err(|_| publication())?;
        session
            .remove_transient(&transient, &locks)
            .map_err(|_| publication())?;
        record.transient = None;
    }
    let vars = assignments(revision.text())?;
    let input = vars.get("MANGOHUD_CONFIG").map_or("", String::as_str);
    let entries = config(input)?;
    if record.delta.before.len() != 6 || record.delta.after.len() != 6 {
        return Err(grammar());
    }
    let mut conflict = vars.contains_key("MANGOHUD_CONFIGFILE");
    let mut parts = Vec::new();
    for ((key, value), raw) in entries.iter().zip(input.split(',')) {
        match KEYS.iter().position(|k| k == key) {
            Some(i) if *value == record.delta.after[i] => {
                if record.delta.before[i].is_some() {
                    parts.push(raw.to_owned());
                }
            }
            Some(i) => {
                conflict |= record.delta.before[i].as_deref() != Some(value);
                parts.push(raw.to_owned());
            }
            None => parts.push(raw.to_owned()),
        }
    }
    let merged = parts.join(",");
    let hud = match vars.get("MANGOHUD").map(String::as_str) {
        Some("1") => record.delta.hud_before.as_deref(),
        other => {
            conflict |= other != record.delta.hud_before.as_deref();
            other
        }
    };
    let output = rewrite(
        &record.target,
        &revision,
        &[
            AssignmentEdit {
                key: "MANGOHUD_CONFIG",
                value: if merged.is_empty() && record.delta.config_absent {
                    None
                } else {
                    Some(&merged)
                },
            },
            AssignmentEdit {
                key: "MANGOHUD",
                value: hud,
            },
        ],
    )?;
    publish(record, &revision, &output)?;
    Ok(if conflict {
        CleanupOutcome::Conflict
    } else {
        CleanupOutcome::Restored
    })
}
fn publication() -> CaptureError {
    CaptureError::new(CaptureStage::Activate, CaptureIssue::Publication)
}
