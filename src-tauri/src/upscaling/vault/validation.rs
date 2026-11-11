use super::*;

impl InstallationVault<'_> {
    pub(super) fn validate_record(&self, record: &OperationRecord) -> Result<()> {
        record.plan.validate_contract()?;
        if record.plan.authority().installation != self.installation
            || record.operation_id != record.plan.plan_id
        {
            return Err(UpscalingError::Conflict);
        }
        self.vault.verify_resources(&record.plan.resources)?;
        let manifest = self.manifest()?.ok_or(UpscalingError::Integrity)?;
        let generation = manifest
            .originals
            .iter()
            .find(|g| g.snapshot_id == record.original_generation)
            .ok_or(UpscalingError::Integrity)?;
        for resource in &record.plan.resources {
            if let TransactionResource::GameEntry {
                authority,
                original,
                ..
            } = resource
            {
                let baseline = generation
                    .resources
                    .iter()
                    .find_map(|baseline| match baseline {
                        TransactionResource::GameEntry {
                            authority: old,
                            original,
                            ..
                        } if old.relative_path == authority.relative_path => Some(original),
                        TransactionResource::GameEntry { .. }
                        | TransactionResource::OwnedWineRule { .. } => None,
                    });
                if baseline != Some(original) {
                    return Err(UpscalingError::Conflict);
                }
            }
        }
        if record.before_snapshot != Self::before_id(&record.plan.resources)? {
            return Err(UpscalingError::Integrity);
        }
        if record.publications.len() > MAX_ARCHIVE_ENTRIES
            || record.introduced_directories.len() > MAX_ARCHIVE_ENTRIES
        {
            return Err(UpscalingError::Integrity);
        }
        for publication in &record.publications {
            if publication.resource_index >= record.plan.resources.len()
                || publication.staging_path == publication.escrow_path
                    && publication.action == super::types::PublicationAction::Escrow
                || !publication.completed && publication.published_identity.is_some()
            {
                return Err(UpscalingError::InvalidResource);
            }
        }
        Ok(())
    }

    /// Binds before-state, without any unrelated launch/profile text.
    pub fn before_id(resources: &[TransactionResource]) -> Result<Sha256Digest> {
        let before: Vec<_> = resources
            .iter()
            .map(|resource| match resource {
                TransactionResource::GameEntry {
                    authority, before, ..
                } => encode(&(&authority.relative_path, before)),
                TransactionResource::OwnedWineRule {
                    config_path,
                    steam_user,
                    app_id,
                    loader,
                    before,
                    ..
                } => encode(&(config_path, steam_user, app_id, loader, before)),
            })
            .collect::<Result<_>>()?;
        Ok(Sha256Digest::of_bytes(&encode(&before)?))
    }
}
