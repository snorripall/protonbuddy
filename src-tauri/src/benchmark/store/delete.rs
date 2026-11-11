use super::{BenchmarkStore, DeletedRun, RunSelection, StoreError};
use crate::benchmark::types::RunId;
use rusqlite::{OptionalExtension, TransactionBehavior};

impl BenchmarkStore {
    /// Delete only the selected run; shared captures, samples and contexts survive.
    /// Transient comparisons are invalidated only after a successful commit.
    /// # Errors
    /// Returns database errors; rollback preserves both rows and selection.
    pub fn delete_run(
        &mut self,
        id: &RunId,
        selection: &mut RunSelection,
    ) -> Result<DeletedRun, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let references: Option<(String, String)> = tx
            .query_row(
                "SELECT capture_id,context_id FROM benchmark_runs WHERE run_id=?",
                [&id.0],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let mut result = DeletedRun {
            deleted: false,
            capture_removed: false,
            context_removed: false,
        };
        if let Some((capture, context)) = references {
            tx.execute("DELETE FROM benchmark_runs WHERE run_id=?", [&id.0])?;
            result.deleted = true;
            result.capture_removed = tx.execute(
                "DELETE FROM benchmark_captures WHERE capture_id=? AND NOT EXISTS
                 (SELECT 1 FROM benchmark_runs WHERE capture_id=?)",
                [&capture, &capture],
            )? != 0;
            result.context_removed = tx.execute(
                "DELETE FROM benchmark_contexts WHERE context_id=? AND NOT EXISTS
                 (SELECT 1 FROM benchmark_runs WHERE context_id=?)",
                [&context, &context],
            )? != 0;
        }
        tx.commit()?;
        selection.selected.retain(|selected| selected != id);
        if selection
            .comparison
            .as_ref()
            .is_some_and(|runs| runs.contains(id))
        {
            selection.comparison = None;
        }
        Ok(result)
    }
}
