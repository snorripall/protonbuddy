use super::StoreError;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior};

pub(super) const VERSION: i64 = 1;

pub(super) fn initialize(conn: &mut Connection) -> Result<(), StoreError> {
    conn.pragma_update(None, "foreign_keys", true)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='benchmark_schema_version')",
        [],
        |row| row.get(0),
    )?;
    if exists {
        let version: Option<i64> = tx
            .query_row(
                "SELECT version FROM benchmark_schema_version WHERE singleton=1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match version {
            Some(VERSION) => {
                tx.commit()?;
                return Ok(());
            }
            Some(version) => return Err(StoreError::FutureSchema(version)),
            None => return Err(StoreError::InvalidRecord),
        }
    }
    let tables: i64 = tx.query_row(
        "SELECT count(*) FROM sqlite_master WHERE name IN
         ('benchmark_captures','benchmark_runs','benchmark_samples','benchmark_contexts')",
        [],
        |row| row.get(0),
    )?;
    if tables != 0 {
        return Err(StoreError::InvalidRecord);
    }
    tx.execute_batch(
        "CREATE TABLE benchmark_schema_version (
            singleton INTEGER PRIMARY KEY CHECK(singleton=1), version INTEGER NOT NULL);
         INSERT INTO benchmark_schema_version VALUES(1,1);
         CREATE TABLE benchmark_captures (
            capture_id TEXT PRIMARY KEY NOT NULL,
            installation_id TEXT NOT NULL, game_id TEXT NOT NULL,
            source_sha256 TEXT NOT NULL, document_json TEXT NOT NULL,
            UNIQUE(installation_id,game_id,source_sha256));
         CREATE TABLE benchmark_contexts (
            context_id TEXT PRIMARY KEY NOT NULL, context_json TEXT NOT NULL);
         CREATE TABLE benchmark_runs (
            run_id TEXT PRIMARY KEY NOT NULL,
            capture_id TEXT NOT NULL REFERENCES benchmark_captures(capture_id) ON DELETE RESTRICT,
            context_id TEXT NOT NULL REFERENCES benchmark_contexts(context_id) ON DELETE RESTRICT,
            run_json TEXT NOT NULL);
         CREATE INDEX benchmark_runs_capture ON benchmark_runs(capture_id);
         CREATE INDEX benchmark_runs_context ON benchmark_runs(context_id);
         CREATE TABLE benchmark_samples (
            capture_id TEXT NOT NULL REFERENCES benchmark_captures(capture_id) ON DELETE CASCADE,
            ordinal INTEGER NOT NULL, source_line INTEGER NOT NULL,
            elapsed_ns TEXT, fps REAL CHECK(fps>=0), frametime_ms REAL CHECK(frametime_ms>=0),
            PRIMARY KEY(capture_id,ordinal));",
    )?;
    tx.commit()?;
    Ok(())
}
