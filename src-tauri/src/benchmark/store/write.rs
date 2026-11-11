use super::{GameKey, StoreError};
use crate::benchmark::{MAX_LINE_BYTES, context::recognized, types::*};
use rusqlite::{Connection, OptionalExtension, params};

pub(super) fn metadata(document: &MangoHudDocument) -> &CaptureMetadata {
    match document {
        MangoHudDocument::Samples(capture) => &capture.metadata,
        MangoHudDocument::Summary(summary) => &summary.metadata,
    }
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.:".contains(&byte))
}

pub(super) fn validate(
    game: &GameKey,
    run: &BenchmarkRun,
    context: &BenchmarkContext,
) -> Result<(), StoreError> {
    if run.context_id != context.context_id {
        return Err(StoreError::ForeignCapture);
    }
    if context
        .observed
        .installation_id
        .as_ref()
        .is_some_and(|id| id != &game.installation_id)
        || context
            .observed
            .game_id
            .as_ref()
            .is_some_and(|id| id != &game.app_id)
    {
        return Err(StoreError::ForeignCapture);
    }
    if [
        &game.installation_id,
        &game.app_id,
        &run.run_id.0,
        &run.capture_id.0,
        &run.context_id.0,
    ]
    .into_iter()
    .any(|id| !identifier(id))
        || run.name.trim().is_empty()
        || run.scenario.trim().is_empty()
        || run.name.len() > MAX_LINE_BYTES
        || run.scenario.len() > MAX_LINE_BYTES
        || run
            .window
            .as_ref()
            .is_some_and(|window| window.start_ns >= window.end_ns)
        || context
            .declared
            .recognized_launch_settings
            .iter()
            .any(|(key, value)| !recognized(key, value))
        || context.declared.unknown_launch_redacted
            != context.declared.unknown_launch_sha256.is_some()
        || context
            .declared
            .unknown_launch_sha256
            .as_ref()
            .is_some_and(|hash| {
                hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
    {
        return Err(StoreError::InvalidRecord);
    }
    Ok(())
}

pub(super) fn capture(
    conn: &Connection,
    game: &GameKey,
    document: &MangoHudDocument,
) -> Result<(), StoreError> {
    let metadata = metadata(document);
    let header = match document {
        MangoHudDocument::Samples(capture) => MangoHudDocument::Samples(BenchmarkCapture {
            metadata: capture.metadata.clone(),
            samples: Vec::new(),
            diagnostics: capture.diagnostics.clone(),
        }),
        MangoHudDocument::Summary(summary) => MangoHudDocument::Summary(summary.clone()),
    };
    conn.execute(
        "INSERT INTO benchmark_captures VALUES(?,?,?,?,?)",
        params![
            metadata.source.capture_id.0,
            game.installation_id,
            game.app_id,
            metadata.source_sha256,
            serde_json::to_string(&header)?
        ],
    )?;
    match document {
        MangoHudDocument::Samples(capture) => {
            let mut statement =
                conn.prepare("INSERT INTO benchmark_samples VALUES(?,?,?,?,?,?)")?;
            for (ordinal, sample) in capture.samples.iter().enumerate() {
                statement.execute(params![
                    metadata.source.capture_id.0,
                    ordinal,
                    sample.source_line,
                    sample.elapsed_ns.map(|ns| ns.0.to_string()),
                    sample.fps.map(|fps| fps.0),
                    sample.frametime_ms.map(|ms| ms.0),
                ])?;
            }
        }
        MangoHudDocument::Summary(_) => {}
    }
    Ok(())
}

pub(super) fn run(
    conn: &Connection,
    run: &BenchmarkRun,
    context: &BenchmarkContext,
) -> Result<(), StoreError> {
    let context_json = serde_json::to_string(context)?;
    let previous: Option<String> = conn
        .query_row(
            "SELECT context_json FROM benchmark_contexts WHERE context_id=?",
            [&context.context_id.0],
            |row| row.get(0),
        )
        .optional()?;
    match previous {
        Some(previous) if previous != context_json => return Err(StoreError::IdentityConflict),
        Some(_) => {}
        None => {
            conn.execute(
                "INSERT INTO benchmark_contexts VALUES(?,?)",
                params![context.context_id.0, context_json],
            )?;
        }
    }
    let run_json = serde_json::to_string(run)?;
    let previous: Option<String> = conn
        .query_row(
            "SELECT run_json FROM benchmark_runs WHERE run_id=?",
            [&run.run_id.0],
            |row| row.get(0),
        )
        .optional()?;
    match previous {
        Some(previous) if previous != run_json => return Err(StoreError::IdentityConflict),
        Some(_) => {}
        None => {
            conn.execute(
                "INSERT INTO benchmark_runs VALUES(?,?,?,?)",
                params![run.run_id.0, run.capture_id.0, run.context_id.0, run_json],
            )?;
        }
    }
    Ok(())
}
