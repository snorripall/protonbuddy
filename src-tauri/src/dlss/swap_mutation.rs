use super::*;
use journal::{Intent, Original, Restored, Stage};

impl SwapManager {
    /// Apply only the opaque plan the user explicitly reviewed and confirmed.
    /// Displaced entries are retained; an ambiguous publication is never retried.
    ///
    /// # Errors
    /// Refuses changed game authority, scan, bytes, mode, component or journal state.
    pub fn apply(&self, game: &Game, confirmed: SwitchPlan) -> Result<SwapOutcome> {
        self.apply_inner(game, confirmed, |entry, stage, locks| {
            entry.publish(stage, locks)
        })
    }

    pub(super) fn apply_inner(
        &self,
        game: &Game,
        plan: SwitchPlan,
        publish: impl FnOnce(
            &crate::upscaling::paths::AnchoredEntry<'_>,
            &crate::upscaling::paths::StagedEntry,
            &LockSet,
        ) -> Result<crate::upscaling::paths::PublicationReceipt>,
    ) -> Result<SwapOutcome> {
        if game.path != plan.source_path
            || game.id.parse::<u32>().ok() != Some(plan.root.identity().app_id)
        {
            return Err(UpscalingError::StalePlan);
        }
        let locks = self.lock(&plan.root)?;
        let (_, library, authority, before) =
            validate::selected(game, &plan.summary.candidate, &plan.root)?;
        if authority != plan.authority
            || before != plan.before
            || library.component != plan.summary.component
        {
            return Err(UpscalingError::StalePlan);
        }
        validate::pe(&plan.bytes, library.component)?;
        if Sha256Digest::of_bytes(&plan.bytes) != plan.summary.to_sha256 {
            return Err(UpscalingError::Integrity);
        }
        let entry = plan.root.preflight(&authority.relative_path)?;
        if *entry.authority() != authority || entry.before().snapshot != before {
            return Err(UpscalingError::StalePlan);
        }
        let (state, _) = self.management(&plan.root, &authority, entry.before())?;
        match state {
            SwapState::Unmanaged | SwapState::Restored | SwapState::Managed => {}
            SwapState::Conflict => return Err(UpscalingError::Conflict),
            SwapState::RecoveryNeeded => return Err(UpscalingError::RecoveryNeeded),
        }
        let ledger = self
            .ledger(&plan.root, &authority, true)?
            .ok_or(UpscalingError::Integrity)?;
        if state == SwapState::Unmanaged {
            // Bytes and metadata are durable before any game-directory staging.
            ledger.write("original.dll", &entry.before().bytes)?;
            ledger.write_json(
                "original.json",
                &Original {
                    schema_version: SchemaVersion,
                    installation: plan.root.identity().clone(),
                    authority: authority.clone(),
                    snapshot: before.clone(),
                    component: library.component,
                    version: library.file_version,
                },
            )?;
        }
        let original = journal::original(&ledger, &plan.root, &authority)?;
        if original.component != library.component
            || (state != SwapState::Managed && original.snapshot != before)
        {
            return Err(UpscalingError::Conflict);
        }
        journal::original_bytes(&ledger, &original)?;
        let sequence = journal::latest(&ledger)?.map_or(Ok(1), |(last, _)| {
            last.checked_add(1).ok_or(UpscalingError::Integrity)
        })?;
        let operations = ledger.required_child("operations")?;
        let operation = operations.required_child(&format!("{sequence:020}"))?;
        let id = operation_id(plan.root.identity(), &authority.relative_path, sequence);
        let after = EntrySnapshot::RegularFile {
            object: plan.summary.to_sha256,
            mode: validate::regular(&before)?.1,
        };
        operation.write_json(
            "intent.json",
            &Intent {
                schema_version: SchemaVersion,
                operation: id.clone(),
                authority: authority.clone(),
                before,
                after: after.clone(),
                component: library.component,
            },
        )?;
        let stage = entry.stage(&id, 0, &after, &plan.bytes, &locks)?;
        operation.write_json("stage.json", &Stage::from_stage(&stage))?;
        // Intent and stage identity are on disk before the publication boundary.
        self.data.revalidate()?;
        let receipt = publish(&entry, &stage, &locks)?;
        let state = journal::save_receipt(&operation, "applied.json", receipt)
            .map_err(|_| UpscalingError::RecoveryNeeded)?;
        Ok(SwapOutcome { state })
    }

    /// Restore the immutable original for the same freshly scanned candidate.
    /// Foreign bytes, inode replacements and ambiguous publication fail closed.
    ///
    /// # Errors
    /// Refuses unmanaged candidates, stale authority, damaged backups or conflicts.
    pub fn restore(&self, game: &Game, candidate: &CandidateId) -> Result<SwapOutcome> {
        let root = validate::root(game)?;
        let locks = self.lock(&root)?;
        let (_, library, authority, _) = validate::selected(game, candidate, &root)?;
        let entry = root.preflight(&authority.relative_path)?;
        let ledger = self
            .ledger(&root, &authority, false)?
            .ok_or(UpscalingError::InvalidInput)?;
        let original = journal::original(&ledger, &root, &authority)?;
        if original.component != library.component {
            return Err(UpscalingError::InvalidComponent);
        }
        let (_, operation) = journal::latest(&ledger)?.ok_or(UpscalingError::RecoveryNeeded)?;
        let state = journal::state(&operation, &original, &authority, entry.before())?;
        match state {
            SwapState::Restored => return Ok(SwapOutcome { state }),
            SwapState::Conflict | SwapState::Unmanaged => return Err(UpscalingError::Conflict),
            SwapState::Managed => {}
            SwapState::RecoveryNeeded => {
                // A failed prepublication attempt can be closed only if its exact
                // original target is still live. Other ambiguity stays retained.
                let intent: Intent = operation
                    .json("intent.json")?
                    .ok_or(UpscalingError::RecoveryNeeded)?;
                if authority == intent.authority
                    && entry.before().snapshot == intent.before
                    && operation
                        .read("restore-intent.json", 1024 * 1024)?
                        .is_none()
                {
                    if entry.before().snapshot == original.snapshot {
                        journal::original_bytes(&ledger, &original)?;
                        operation.write_json(
                            "restored.json",
                            &Restored {
                                authority,
                                snapshot: original.snapshot,
                            },
                        )?;
                        return Ok(SwapOutcome {
                            state: SwapState::Restored,
                        });
                    }
                    // Failed sequential switching left the prior managed bytes
                    // untouched. Restore may proceed from that exact authority.
                } else {
                    return Err(UpscalingError::RecoveryNeeded);
                }
            }
        }
        let bytes = journal::original_bytes(&ledger, &original)?;
        let metadata = validate::pe(&bytes, original.component)?;
        if metadata.machine != library.machine {
            return Err(UpscalingError::Integrity);
        }
        let intent: Intent = operation
            .json("intent.json")?
            .ok_or(UpscalingError::RecoveryNeeded)?;
        operation.write_json(
            "restore-intent.json",
            &Restored {
                authority: authority.clone(),
                snapshot: original.snapshot.clone(),
            },
        )?;
        let stage = entry.stage(&intent.operation, 1, &original.snapshot, &bytes, &locks)?;
        operation.write_json("restore-stage.json", &Stage::from_stage(&stage))?;
        self.data.revalidate()?;
        let receipt = entry.publish(&stage, &locks)?;
        let published = receipt.published_identity.clone();
        let state = journal::save_receipt(&operation, "restore-receipt.json", receipt)
            .map_err(|_| UpscalingError::RecoveryNeeded)?;
        if state != SwapState::Managed {
            return Ok(SwapOutcome { state });
        }
        let restored = root.preflight(&authority.relative_path)?;
        if restored.before().identity != published
            || restored.before().snapshot != original.snapshot
        {
            return Err(UpscalingError::RecoveryNeeded);
        }
        operation
            .write_json(
                "restored.json",
                &Restored {
                    authority: restored.authority().clone(),
                    snapshot: original.snapshot,
                },
            )
            .map_err(|_| UpscalingError::RecoveryNeeded)?;
        Ok(SwapOutcome {
            state: SwapState::Restored,
        })
    }
}

pub(super) fn operation_id(
    root: &InstallationIdentity,
    path: &RelativePathBytes,
    sequence: u64,
) -> Sha256Digest {
    let mut bytes = validate::key(root, path).as_str().as_bytes().to_vec();
    bytes.extend_from_slice(&sequence.to_le_bytes());
    Sha256Digest::of_bytes(&bytes)
}
