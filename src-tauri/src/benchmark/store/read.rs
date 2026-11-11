use super::{GameKey, LegacyHistory, StoreError, StoredRun};
use crate::benchmark::types::*;
use rusqlite::{Connection, OptionalExtension};

pub(super) fn run(conn: &Connection, id: &RunId) -> Result<StoredRun, StoreError> {
    let (run_json, context_json, installation_id, app_id, document_json): (
        String,
        String,
        String,
        String,
        String,
    ) = conn
        .query_row(
            "SELECT r.run_json,x.context_json,c.installation_id,c.game_id,c.document_json
             FROM benchmark_runs r JOIN benchmark_contexts x USING(context_id)
             JOIN benchmark_captures c USING(capture_id) WHERE r.run_id=?",
            [&id.0],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional()?
        .ok_or(StoreError::MissingRun)?;
    let run: BenchmarkRun = serde_json::from_str(&run_json)?;
    let mut capture: MangoHudDocument = serde_json::from_str(&document_json)?;
    match &mut capture {
        MangoHudDocument::Samples(capture) => {
            let mut stmt = conn.prepare(
                "SELECT source_line,elapsed_ns,fps,frametime_ms FROM benchmark_samples
                 WHERE capture_id=? ORDER BY ordinal",
            )?;
            let rows = stmt.query_map([&run.capture_id.0], |row| {
                Ok((
                    row.get::<_, usize>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<f64>>(2)?,
                    row.get::<_, Option<f64>>(3)?,
                ))
            })?;
            for row in rows {
                let (source_line, elapsed, fps, frametime) = row?;
                capture.samples.push(BenchmarkSample {
                    source_line,
                    elapsed_ns: elapsed
                        .map(|value| value.parse().map(ElapsedNs))
                        .transpose()
                        .map_err(|_| StoreError::InvalidRecord)?,
                    fps: fps.map(Fps),
                    frametime_ms: frametime.map(FrameTimeMs),
                });
            }
        }
        MangoHudDocument::Summary(_) => {}
    }
    Ok(StoredRun {
        game: GameKey {
            installation_id,
            app_id,
        },
        run,
        context: serde_json::from_str(&context_json)?,
        capture,
    })
}

pub(super) fn legacy(conn: &Connection, app_id: u32) -> Result<Vec<LegacyHistory>, StoreError> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='performances')",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        "SELECT game_id,timestamp,fps_avg,params,notes FROM performances WHERE game_id=? ORDER BY timestamp"
    )?;
    let rows = stmt.query_map([app_id], |row| {
        Ok(LegacyHistory {
            entry: crate::models::PerformanceEntry {
                game_id: row.get(0)?,
                timestamp: row.get(1)?,
                fps_avg: row.get(2)?,
                params: row.get(3)?,
                notes: row.get(4)?,
            },
            average_frametime_ms: None,
            low_1pct_fps: None,
            low_01pct_fps: None,
            sampling: SamplingProvenance::Unknown,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
