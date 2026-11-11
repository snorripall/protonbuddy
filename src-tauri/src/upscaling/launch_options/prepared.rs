use super::*;

/// An unpublished config candidate. Drop never deletes escrow or completes an
/// operation: the engine journals its identifiers before calling publication.
pub struct PreparedRule<'a> {
    pub(super) entry: AnchoredEntry<'a>,
    pub(super) stage: StagedEntry,
    pub(super) record: OwnedRuleRecord,
    pub(super) transient: TransientConfig,
}
impl PreparedRule<'_> {
    pub fn record(&self) -> &OwnedRuleRecord {
        &self.record
    }
    pub fn transient(&self) -> &TransientConfig {
        &self.transient
    }

    /// # Errors
    /// Refuses stale live/staged bytes and missing locks. After an exchange,
    /// the receipt can report retained conflict or recovery-needed, not success.
    pub fn publish(&self, locks: &LockSet) -> Result<PublicationReceipt> {
        Ok(self.entry.publish(&self.stage, locks)?)
    }

    /// Return exact displaced-transient ownership after a verified exchange.
    /// The engine must retain it until the resource completion is durable.
    /// # Errors
    /// A nonverified or mismatched receipt cannot authorize cleanup.
    pub fn displaced(&self, receipt: &PublicationReceipt) -> Result<TransientConfig> {
        displaced(&self.entry, &self.transient, receipt)
    }
}

pub(super) fn displaced(
    entry: &AnchoredEntry<'_>,
    transient: &TransientConfig,
    receipt: &PublicationReceipt,
) -> Result<TransientConfig> {
    if receipt.status != super::paths::PublicationStatus::Verified
        || receipt.staging_path != transient.path
        || receipt.published_identity.as_ref() != Some(&transient.identity)
        || receipt.displaced_identity != entry.before().identity
    {
        return Err(UpscalingError::Conflict.into());
    }
    Ok(TransientConfig {
        path: receipt.staging_path.clone(),
        identity: receipt
            .displaced_identity
            .clone()
            .ok_or(UpscalingError::Integrity)?,
        sha256: Sha256Digest::of_bytes(&entry.before().bytes),
        operation: transient.operation.clone(),
        index: transient.index,
    })
}
