use super::*;

impl InstallationVault<'_> {
    /// A complete typed Preparing record, retaining all snapshot references.
    pub fn begin(&self, record: &OperationRecord) -> Result<()> {
        self.revalidate()?;
        if record.state != JournalState::Preparing
            || !record.publications.is_empty()
            || record.restore_target.is_some()
        {
            return Err(UpscalingError::InvalidResource);
        }
        self.validate_record(record)?;
        let name = format!("{}.json", record.operation_id.as_str());
        let encoded = encode(record)?;
        match self.operations.read(&name, MAX_RECORD_BYTES)? {
            Some((old, _)) if old == encoded => {}
            Some(_) => return Err(UpscalingError::Conflict),
            None => self.operations.publish(&name, &encoded, None)?,
        }
        let mut manifest = self.manifest()?.ok_or(UpscalingError::Integrity)?;
        let old = encode(&manifest)?;
        if manifest.operations.contains(&record.operation_id) {
            return Ok(());
        }
        manifest.operations.push(record.operation_id.clone());
        self.directory
            .publish("manifest.json", &encode(&manifest)?, Some(&old))
    }

    pub fn journal(&self, operation: &Sha256Digest) -> Result<OperationRecord> {
        self.revalidate()?;
        let record = self
            .operations
            .json::<OperationRecord>(&format!("{}.json", operation.as_str()))?
            .ok_or(UpscalingError::RecoveryNeeded)?;
        if record.operation_id != *operation {
            return Err(UpscalingError::Integrity);
        }
        self.validate_record(&record)?;
        Ok(record)
    }

    /// Every original/before/intended-after object is rehashed before Prepared.
    pub fn prepare(&self, expected: &OperationRecord) -> Result<OperationRecord> {
        if expected.state != JournalState::Preparing {
            return Err(UpscalingError::InvalidResource);
        }
        let mut next = expected.clone();
        next.state = JournalState::Prepared;
        self.save(expected, &next)?;
        Ok(next)
    }

    pub(super) fn save(&self, expected: &OperationRecord, next: &OperationRecord) -> Result<()> {
        self.revalidate()?;
        self.validate_record(next)?;
        if self.journal(&expected.operation_id)? != *expected {
            return Err(UpscalingError::Conflict);
        }
        self.operations.publish(
            &format!("{}.json", expected.operation_id.as_str()),
            &encode(next)?,
            Some(&encode(expected)?),
        )
    }
}
