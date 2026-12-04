//! Feature-wide orchestration; single-copy publication and journals stay authoritative.
use super::*;
use crate::dlss::DlssFeature;
use crate::upscaling::inspect::scan;

/// A stopped feature operation, including only fully verified completed copies.
#[derive(Debug)]
pub struct FeatureOperationError {
    pub completed: usize,
    pub error: UpscalingError,
}

impl std::fmt::Display for FeatureOperationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "feature operation stopped after {} copies: {}",
            self.completed, self.error
        )
    }
}

impl std::error::Error for FeatureOperationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

impl From<UpscalingError> for FeatureOperationError {
    fn from(error: UpscalingError) -> Self {
        Self {
            completed: 0,
            error,
        }
    }
}

type FeatureResult = std::result::Result<usize, FeatureOperationError>;

#[derive(Debug)]
struct BoundEntry {
    candidate: CandidateId,
    authority: EntryAuthority,
    snapshot: EntrySnapshot,
    component: ComponentKind,
}

struct Batch {
    root: AnchoredRoot,
    entries: Vec<BoundEntry>,
    targets: Vec<usize>,
}

impl Batch {
    fn capture(game: &Game, feature: DlssFeature) -> Result<Self> {
        let root = validate::root(game)?;
        let component = match feature {
            DlssFeature::SuperResolution => ComponentKind::DlssSuperResolution,
            DlssFeature::FrameGeneration => ComponentKind::DlssFrameGeneration,
            DlssFeature::RayReconstruction => ComponentKind::DlssRayReconstruction,
        };
        let entries = Self::inventory(game, &root)?;
        let targets = entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| (entry.component == component).then_some(index))
            .collect();
        Ok(Self {
            root,
            entries,
            targets,
        })
    }

    fn inventory(game: &Game, root: &AnchoredRoot) -> Result<Vec<BoundEntry>> {
        root.revalidate()?;
        let inspection = scan(Path::new(&game.path));
        if inspection.inventory.scan != ScanCompleteness::Complete {
            return Err(UpscalingError::StalePlan);
        }
        let mut entries = Vec::new();
        for library in &inspection.inventory.libraries {
            let candidate = inspection
                .candidate(&library.id)
                .ok_or(UpscalingError::StalePlan)?;
            let entry = root.preflight(&candidate.authority.relative_path)?;
            if entry.authority() != &candidate.authority
                || library.sha256.as_ref() != Some(validate::regular(&entry.before().snapshot)?.0)
            {
                return Err(UpscalingError::StalePlan);
            }
            entries.push(BoundEntry {
                candidate: library.id.clone(),
                authority: candidate.authority.clone(),
                snapshot: entry.before().snapshot.clone(),
                component: library.component,
            });
        }
        entries.sort_by(|a, b| {
            a.authority
                .relative_path
                .as_bytes()
                .cmp(b.authority.relative_path.as_bytes())
        });
        root.revalidate()?;
        Ok(entries)
    }

    fn refresh(&self, game: &Game) -> Result<Vec<CandidateId>> {
        let fresh = Self::inventory(game, &self.root)?;
        if fresh.len() != self.entries.len()
            || fresh.iter().zip(&self.entries).any(|(a, b)| {
                a.authority != b.authority || a.snapshot != b.snapshot || a.component != b.component
            })
        {
            return Err(UpscalingError::StalePlan);
        }
        Ok(fresh.into_iter().map(|entry| entry.candidate).collect())
    }
}

impl SwapManager {
    /// Update every installed copy of this feature, including Development copies.
    /// No DLL is selected using a display path or inferred runtime loading.
    ///
    /// # Errors
    /// Preflights the complete initial set; stops at the first failure without
    /// rollback. The error carries the number of verified completed copies.
    pub fn install_feature(
        &self,
        game: &Game,
        feature: DlssFeature,
        package_id: &str,
    ) -> FeatureResult {
        #[cfg(any(feature = "upscaler-downloads", test))]
        {
            // Capture before acquisition: download latency cannot rebase targets.
            let batch = Batch::capture(game, feature)?;
            self.with_release(package_id, |package| {
                self.install_batch(game, batch, package, |plan| self.apply(game, plan))
            })
        }
        #[cfg(not(any(feature = "upscaler-downloads", test)))]
        {
            let _ = (game, feature, package_id);
            Err(UpscalingError::InvalidInput.into())
        }
    }

    #[cfg(any(feature = "upscaler-downloads", test))]
    fn install_batch(
        &self,
        game: &Game,
        mut batch: Batch,
        package: &ValidatedPackage,
        mut apply: impl FnMut(SwitchPlan) -> Result<SwapOutcome>,
    ) -> FeatureResult {
        if batch.targets.is_empty() {
            return Err(UpscalingError::InvalidComponent.into());
        }
        batch.refresh(game)?;
        let mut plans = Vec::new();
        // All compatibility, management and backup checks precede any mutation.
        for &index in &batch.targets {
            let entry = &batch.entries[index];
            let plan = self.plan(
                game,
                &entry.candidate,
                package,
                package
                    .audit()
                    .package_id
                    .as_deref()
                    .unwrap_or("validated local fixture"),
            )?;
            if plan.authority != entry.authority
                || plan.before != entry.snapshot
                || plan.root.identity() != batch.root.identity()
            {
                return Err(UpscalingError::StalePlan.into());
            }
            if let Some(ledger) = self.ledger(&batch.root, &entry.authority, false)? {
                let original = journal::original(&ledger, &batch.root, &entry.authority)?;
                journal::original_bytes(&ledger, &original)?;
                if original.component != entry.component {
                    return Err(UpscalingError::InvalidComponent.into());
                }
            }
            let sequence = self
                .ledger(&batch.root, &entry.authority, false)?
                .map(|ledger| journal::latest(&ledger))
                .transpose()?
                .flatten()
                .map_or(Ok(1), |(last, _)| {
                    last.checked_add(1).ok_or(UpscalingError::Integrity)
                })?;
            plans.push((index, sequence, plan));
        }
        let mut completed = 0;
        for (index, sequence, mut plan) in plans {
            let step = (|| {
                plan.summary.candidate = batch.refresh(game)?[index].clone();
                let after = EntrySnapshot::RegularFile {
                    object: plan.summary.to_sha256.clone(),
                    mode: validate::regular(&plan.before)?.1,
                };
                let outcome = apply(plan)?;
                if outcome.state != SwapState::Managed {
                    return Err(UpscalingError::RecoveryNeeded);
                }
                completed += 1;
                let entry = &mut batch.entries[index];
                let ledger = self
                    .ledger(&batch.root, &entry.authority, false)?
                    .ok_or(UpscalingError::Integrity)?;
                let (actual, operation) =
                    journal::latest(&ledger)?.ok_or(UpscalingError::Integrity)?;
                if actual != sequence {
                    return Err(UpscalingError::StalePlan);
                }
                let stage: journal::Stage = operation
                    .json("stage.json")?
                    .ok_or(UpscalingError::Integrity)?;
                entry.authority.entry = Some(stage.identity);
                entry.snapshot = after;
                batch.refresh(game)?;
                Ok(())
            })();
            if let Err(error) = step {
                return Err(FeatureOperationError { completed, error });
            }
        }
        Ok(completed)
    }

    /// Restore every managed or safely recoverable copy of the feature.
    ///
    /// # Errors
    /// Refuses conflicts, damaged originals and changed initial authority. Stops
    /// on the first failure and reports completed copies without rollback.
    pub fn restore_feature(&self, game: &Game, feature: DlssFeature) -> FeatureResult {
        let mut batch = Batch::capture(game, feature)?;
        let mut targets = Vec::new();
        for &index in &batch.targets {
            let bound = &batch.entries[index];
            let (_, library, authority, before) =
                validate::selected(game, &bound.candidate, &batch.root)?;
            if authority != bound.authority || before != bound.snapshot {
                return Err(UpscalingError::StalePlan.into());
            }
            let entry = batch.root.preflight(&authority.relative_path)?;
            let (state, _) = self.management(&batch.root, &authority, entry.before())?;
            match state {
                SwapState::Unmanaged | SwapState::Restored => continue,
                SwapState::Conflict => return Err(UpscalingError::Conflict.into()),
                SwapState::Managed | SwapState::RecoveryNeeded => {}
            }
            let ledger = self
                .ledger(&batch.root, &authority, false)?
                .ok_or(UpscalingError::Integrity)?;
            let original = journal::original(&ledger, &batch.root, &authority)?;
            let bytes = journal::original_bytes(&ledger, &original)?;
            if original.component != library.component
                || validate::pe(&bytes, original.component)?.machine != library.machine
            {
                return Err(UpscalingError::InvalidComponent.into());
            }
            let (_, operation) = journal::latest(&ledger)?.ok_or(UpscalingError::RecoveryNeeded)?;
            if state == SwapState::RecoveryNeeded {
                let intent: journal::Intent = operation
                    .json("intent.json")?
                    .ok_or(UpscalingError::RecoveryNeeded)?;
                if intent.authority != authority
                    || intent.before != before
                    || operation
                        .read("restore-intent.json", 1024 * 1024)?
                        .is_some()
                {
                    return Err(UpscalingError::RecoveryNeeded.into());
                }
            }
            targets.push((index, operation, original.snapshot));
        }
        let mut completed = 0;
        for (index, operation, original) in targets {
            let step = (|| {
                let candidates = batch.refresh(game)?;
                let outcome = self.restore(game, &candidates[index])?;
                if outcome.state != SwapState::Restored {
                    return Err(UpscalingError::RecoveryNeeded);
                }
                completed += 1;
                let restored: journal::Restored = operation
                    .json("restored.json")?
                    .ok_or(UpscalingError::RecoveryNeeded)?;
                if restored.snapshot != original
                    || restored.authority.relative_path
                        != batch.entries[index].authority.relative_path
                    || restored.authority.parent != batch.entries[index].authority.parent
                {
                    return Err(UpscalingError::Conflict);
                }
                batch.entries[index].authority = restored.authority;
                batch.entries[index].snapshot = original;
                batch.refresh(game)?;
                Ok(())
            })();
            if let Err(error) = step {
                return Err(FeatureOperationError { completed, error });
            }
        }
        Ok(completed)
    }
}

#[cfg(test)]
#[path = "swap_feature_tests.rs"]
mod tests;
