use super::*;

impl ConfigSession {
    /// Stage the rule from fresh bytes, still bound to the selected before inode.
    /// No mutation of the live field occurs here.
    /// # Errors
    /// Refuses stale selection, unsupported grammar, or missing selected lock.
    pub fn stage_apply(
        &self,
        loader: &LoaderName,
        after: WineLoadOrder,
        operation: &Sha256Digest,
        index: usize,
        locks: &LockSet,
    ) -> Result<PreparedRule<'_>> {
        self.require_lock(locks)?;
        let entry = self.root.preflight(&self.name)?;
        let (identity, _) = regular(&entry)?;
        if identity != self.selected.identity {
            return Err(UpscalingError::StalePlan.into());
        }
        let field = launch_field(&entry.before().bytes, self.selected.app_id)?;
        let (input, presence) = match &field.token {
            None => ("", FieldPresence::Absent),
            Some(token) if token.text.is_empty() => ("", FieldPresence::Empty),
            Some(token) => (token.text.as_str(), FieldPresence::Present),
        };
        let (edits, delta) = merge(input, presence, loader, after)?;
        let bytes = edit_field(&entry.before().bytes, &field, &edits)?;
        let record = OwnedRuleRecord {
            resource: TransactionResource::OwnedWineRule {
                config_path: self.selected.path.clone(),
                config_identity: identity,
                steam_user: self.selected.steam_user.clone(),
                app_id: self.selected.app_id,
                loader: loader.clone(),
                before: delta.before,
                after: Some(after),
            },
            delta,
            parent: self.selected.parent.clone(),
        };
        self.stage(entry, &bytes, record, operation, index, locks)
    }

    /// Three-way restoration edits only a still-installed owned rule. Later
    /// unrelated text survives; an absent field or changed owned rule conflicts.
    /// # Errors
    /// Refuses conflicting owned state or mismatched account/target authority.
    pub fn stage_restore(
        &self,
        record: &OwnedRuleRecord,
        operation: &Sha256Digest,
        index: usize,
        locks: &LockSet,
    ) -> Result<PreparedRule<'_>> {
        self.require_lock(locks)?;
        self.check_record(record)?;
        let entry = self.root.preflight(&self.name)?;
        regular(&entry)?;
        let field = launch_field(&entry.before().bytes, self.selected.app_id)?;
        let token = field.token.as_ref().ok_or(UpscalingError::Conflict)?;
        let edits = restore(&token.text, &record.delta)?;
        let mut bytes = edit_field(&entry.before().bytes, &field, &edits)?;
        if record.delta.launch_before == FieldPresence::Absent
            && edited(&token.text, &edits).is_empty()
        {
            // Delete only the introduced pair and its one generated delimiter.
            // Existing whitespace/comments and all other app keys survive.
            let end = token.span.end
                + usize::from(entry.before().bytes.get(token.span.end) == Some(&b' '));
            bytes = entry.before().bytes.clone();
            bytes.drain(field.key_start..end);
        }
        self.stage(entry, &bytes, record.clone(), operation, index, locks)
    }

    pub(super) fn stage<'a>(
        &'a self,
        entry: AnchoredEntry<'a>,
        bytes: &[u8],
        record: OwnedRuleRecord,
        operation: &Sha256Digest,
        index: usize,
        locks: &LockSet,
    ) -> Result<PreparedRule<'a>> {
        let (stage, transient) = self.stage_config(&entry, bytes, operation, index, locks)?;
        Ok(PreparedRule {
            entry,
            stage,
            record,
            transient,
        })
    }

    pub(super) fn stage_config(
        &self,
        entry: &AnchoredEntry<'_>,
        bytes: &[u8],
        operation: &Sha256Digest,
        index: usize,
        locks: &LockSet,
    ) -> Result<(StagedEntry, TransientConfig)> {
        // The full-file candidate and displaced config are transient/private
        // beside the original. They must never be passed to the object vault.
        let snapshot = EntrySnapshot::RegularFile {
            object: Sha256Digest::of_bytes(bytes),
            mode: regular(entry)?.1,
        };
        let stage = entry.stage(operation, index, &snapshot, bytes, locks)?;
        let transient = TransientConfig {
            path: stage.path().clone(),
            identity: stage.identity().clone(),
            sha256: Sha256Digest::of_bytes(bytes),
            operation: operation.clone(),
            index,
        };
        #[cfg(test)]
        println!(
            "TASK7_LAUNCH_TRANSIENT {}",
            serde_json::json!({
                "registration": "T7-launch", "path": Path::new(OsStr::from_bytes(transient.path.as_bytes())),
                "device": transient.identity.device, "inode": transient.identity.inode,
                "sha256": transient.sha256
            })
        );
        Ok((stage, transient))
    }
}
