//! Additive local history. All I/O belongs on the caller's background executor.
mod delete;
mod error;
mod path;
mod read;
mod records;
mod schema;
mod write;
use super::{mangohud::parse_mangohud, types::*};
pub use error::StoreError;
pub use path::database_path;
pub use records::{DeletedRun, GameKey, LegacyHistory, RunImport, RunSelection, StoredRun};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use std::path::Path;

pub struct BenchmarkStore {
    conn: Connection,
}

impl BenchmarkStore {
    /// Open only a private normalized local path, preserving all legacy tables.
    /// # Errors
    /// Returns path, permission, SQLite or unsupported-version errors without fallback.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let path = path::prepare(path)?;
        let mut conn = Connection::open(path)?;
        schema::initialize(&mut conn)?;
        Ok(Self { conn })
    }

    /// Resolve XDG_DATA_HOME or HOME/.local/share, never the current directory.
    /// # Errors
    /// Returns the same errors as `open`, or unavailable/invalid user data roots.
    pub fn open_default() -> Result<Self, StoreError> {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let data = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from);
        Self::open(&database_path(home.as_deref(), data.as_deref())?)
    }

    /// Parse and atomically publish a full import. Repeated source bytes return
    /// the existing run and its original immutable context, even with new IDs.
    /// # Errors
    /// Refuses malformed input, foreign IDs, immutable conflicts and failed transactions.
    pub fn import(&mut self, input: RunImport<'_>) -> Result<StoredRun, StoreError> {
        self.import_guarded(input, || Ok(()))
    }

    /// Run the caller's synchronous ownership check immediately before commit.
    /// A failed check rolls back all staged rows, including the idempotent path.
    pub(crate) fn import_guarded(
        &mut self,
        input: RunImport<'_>,
        before_commit: impl FnOnce() -> Result<(), StoreError>,
    ) -> Result<StoredRun, StoreError> {
        write::validate(input.game, input.run, input.context)?;
        if input.source.capture_id != input.run.capture_id {
            return Err(StoreError::ForeignCapture);
        }
        let document = parse_mangohud(input.bytes, input.source)?;
        let metadata = write::metadata(&document);
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let owner: Option<(String,String,String)> = tx.query_row(
            "SELECT installation_id,game_id,source_sha256 FROM benchmark_captures WHERE capture_id=?",
            [&input.run.capture_id.0], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)),
        ).optional()?;
        if owner.is_some_and(|(installation, game, digest)| {
            installation != input.game.installation_id
                || game != input.game.app_id
                || digest != metadata.source_sha256
        }) {
            return Err(StoreError::ForeignCapture);
        }
        let existing: Option<String> = tx.query_row(
            "SELECT r.run_id FROM benchmark_captures c JOIN benchmark_runs r USING(capture_id)
             WHERE c.installation_id=? AND c.game_id=? AND c.source_sha256=? ORDER BY r.rowid LIMIT 1",
            rusqlite::params![input.game.installation_id,input.game.app_id,metadata.source_sha256],
            |row| row.get(0),
        ).optional()?;
        if let Some(id) = existing {
            let stored = read::run(&tx, &RunId(id))?;
            let bound: Option<String> = tx
                .query_row(
                    "SELECT capture_id FROM benchmark_runs WHERE run_id=?",
                    [&input.run.run_id.0],
                    |row| row.get(0),
                )
                .optional()?;
            if bound.is_some_and(|capture| capture != stored.run.capture_id.0) {
                return Err(StoreError::IdentityConflict);
            }
            before_commit()?;
            tx.commit()?;
            return Ok(stored);
        }
        write::capture(&tx, input.game, &document)?;
        write::run(&tx, input.run, input.context)?;
        let stored = read::run(&tx, &input.run.run_id)?;
        before_commit()?;
        tx.commit()?;
        Ok(stored)
    }

    /// Add an explicitly selected analysis run referencing an existing capture.
    /// This is not another import or an automatically invented replicate.
    /// # Errors
    /// Refuses missing/foreign captures and attempts to replace immutable records.
    pub fn add_run(
        &mut self,
        game: &GameKey,
        run: &BenchmarkRun,
        context: &BenchmarkContext,
    ) -> Result<StoredRun, StoreError> {
        write::validate(game, run, context)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let owner: Option<(String, String)> = tx
            .query_row(
                "SELECT installation_id,game_id FROM benchmark_captures WHERE capture_id=?",
                [&run.capture_id.0],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if owner != Some((game.installation_id.clone(), game.app_id.clone())) {
            return Err(StoreError::ForeignCapture);
        }
        write::run(&tx, run, context)?;
        let stored = read::run(&tx, &run.run_id)?;
        tx.commit()?;
        Ok(stored)
    }

    /// # Errors
    /// Returns missing-run, database or record-decoding errors.
    pub fn load_run(&self, id: &RunId) -> Result<StoredRun, StoreError> {
        read::run(&self.conn, id)
    }

    /// # Errors
    /// Returns database errors. Legacy rows remain separate and unmodified.
    pub fn legacy_history(&self, app_id: u32) -> Result<Vec<LegacyHistory>, StoreError> {
        read::legacy(&self.conn, app_id)
    }
}
