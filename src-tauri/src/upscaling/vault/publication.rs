use super::*;

impl InstallationVault<'_> {
    /// Durable expected staged/escrow identity and action BEFORE namespace work.
    /// This API records intent only; task 7 performs and verifies the operation.
    pub fn intent(
        &self,
        expected: &OperationRecord,
        publication: PublicationRecord,
    ) -> Result<OperationRecord> {
        if publication.completed || publication.published_identity.is_some() {
            return Err(UpscalingError::InvalidResource);
        }
        if expected.publications.iter().any(|p| !p.completed) {
            return Err(UpscalingError::Conflict);
        }
        let mut next = expected.clone();
        match next.state {
            JournalState::Prepared => next.state = JournalState::Applying,
            JournalState::Applying | JournalState::Restoring => {}
            JournalState::Preparing
            | JournalState::Active
            | JournalState::Restored
            | JournalState::RecoveryNeeded
            | JournalState::Conflict => {
                return Err(UpscalingError::InvalidResource);
            }
        }
        next.publications.push(publication);
        self.save(expected, &next)?;
        Ok(next)
    }

    /// Completion follows task 7's actual identity/hash verification.
    pub fn complete(
        &self,
        expected: &OperationRecord,
        published: Option<FilesystemIdentity>,
        displaced: Option<FilesystemIdentity>,
    ) -> Result<OperationRecord> {
        let mut next = expected.clone();
        let publication = next
            .publications
            .last_mut()
            .ok_or(UpscalingError::InvalidResource)?;
        if publication.completed || publication.displaced_identity != displaced {
            return Err(UpscalingError::Conflict);
        }
        match publication.action {
            super::types::PublicationAction::Exchange
            | super::types::PublicationAction::NoReplace
            | super::types::PublicationAction::Restore => {
                if published.as_ref() != Some(&publication.staging_identity) {
                    return Err(UpscalingError::Conflict);
                }
            }
            super::types::PublicationAction::Escrow => {
                if published.is_some() {
                    return Err(UpscalingError::Conflict);
                }
            }
        }
        publication.published_identity = published;
        publication.completed = true;
        self.save(expected, &next)?;
        Ok(next)
    }

    /// Persist task 7's final/recovery state or selected restore intent, while
    /// preserving the plan, original generation and before snapshot.
    pub fn record_state(
        &self,
        expected: &OperationRecord,
        state: JournalState,
        restore_target: Option<super::types::RestoreTarget>,
    ) -> Result<OperationRecord> {
        let mut next = expected.clone();
        if matches!(
            state,
            JournalState::Preparing | JournalState::Prepared | JournalState::Applying
        ) || matches!(state, JournalState::Active | JournalState::Restored)
            && (next.publications.iter().any(|p| !p.completed)
                || (0..next.plan.resources.len()).any(|index| {
                    !next
                        .publications
                        .iter()
                        .any(|p| p.resource_index == index && p.completed)
                }))
            || matches!(state, JournalState::Restoring | JournalState::Restored)
                && restore_target.is_none()
        {
            return Err(UpscalingError::InvalidResource);
        }
        if let Some(super::types::RestoreTarget::OriginalGeneration { snapshot_id }) =
            &restore_target
            && !self
                .manifest()?
                .ok_or(UpscalingError::Integrity)?
                .originals
                .iter()
                .any(|g| &g.snapshot_id == snapshot_id)
        {
            return Err(UpscalingError::InvalidResource);
        }
        next.state = state;
        next.restore_target = restore_target;
        self.save(expected, &next)?;
        Ok(next)
    }
}
