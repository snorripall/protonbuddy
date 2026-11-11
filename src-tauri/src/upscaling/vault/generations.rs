use super::*;

impl InstallationVault<'_> {
    /// First observation is immutable. A second implicit baseline is refused,
    /// including a new build or same-app replacement.
    pub fn initialize(
        &self,
        build_id: Option<u32>,
        resources: Vec<TransactionResource>,
    ) -> Result<Sha256Digest> {
        if self.manifest()?.is_some() {
            return Err(UpscalingError::Conflict);
        }
        self.add_generation(None, build_id, resources)
    }

    /// Explicit reconciliation appends a baseline; it cannot replace/consume O.
    /// The selected prior generation is a compare-and-swap reconciliation token.
    pub fn reconcile_generation(
        &self,
        expected_latest: &Sha256Digest,
        build_id: Option<u32>,
        resources: Vec<TransactionResource>,
    ) -> Result<Sha256Digest> {
        self.add_generation(Some(expected_latest), build_id, resources)
    }

    pub(super) fn add_generation(
        &self,
        expected_latest: Option<&Sha256Digest>,
        build_id: Option<u32>,
        resources: Vec<TransactionResource>,
    ) -> Result<Sha256Digest> {
        self.revalidate()?;
        self.vault.verify_resources(&resources)?;
        let root = AnchoredRoot::open(
            self.installation.app_id,
            path(self.installation.resolved_root.as_bytes()),
        )?;
        if root.identity() != &self.installation {
            return Err(UpscalingError::StalePlan);
        }
        for resource in &resources {
            match resource {
                TransactionResource::GameEntry {
                    authority,
                    original,
                    before,
                    after,
                    ..
                } => {
                    if original != before || before != after {
                        return Err(UpscalingError::InvalidResource);
                    }
                    let live = root.preflight(&authority.relative_path)?;
                    if live.authority() != authority || &live.before().snapshot != original {
                        return Err(UpscalingError::Conflict);
                    }
                }
                TransactionResource::OwnedWineRule {
                    app_id,
                    before,
                    after,
                    ..
                } => {
                    if *app_id != self.installation.app_id || before != after {
                        return Err(UpscalingError::InvalidResource);
                    }
                }
            }
        }
        let previous = self.manifest()?;
        if previous
            .as_ref()
            .and_then(|m| m.originals.last())
            .map(|g| &g.snapshot_id)
            != expected_latest
        {
            return Err(UpscalingError::Conflict);
        }
        let old_bytes = previous.as_ref().map(encode).transpose()?;
        let mut manifest = previous.unwrap_or(InstallationManifest {
            schema_version: Default::default(),
            installation: self.installation.clone(),
            originals: Vec::new(),
            operations: Vec::new(),
        });
        let mut generation = OriginalGeneration {
            snapshot_id: Sha256Digest::of_bytes(b""),
            build_id,
            resources,
        };
        generation.snapshot_id = Self::generation_id(&generation)?;
        if manifest
            .originals
            .iter()
            .any(|g| g.snapshot_id == generation.snapshot_id)
        {
            return Err(UpscalingError::Conflict);
        }
        let id = generation.snapshot_id.clone();
        manifest.originals.push(generation);
        self.validate_manifest(&manifest)?;
        self.directory
            .publish("manifest.json", &encode(&manifest)?, old_bytes.as_deref())?;
        Ok(id)
    }
}
