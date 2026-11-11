//! Read-only, all-copy native replacement planning. No installed bytes are written.

mod binary;
mod inventory;
mod selection;

use super::artifacts::{PackageAudit, ValidatedPackage};
use super::compatibility::CompatibilityRequest;
use super::paths::AnchoredRoot;
use super::types::{
    CandidateId, ComponentKind, EntryAuthority, EntrySnapshot, EnvironmentFingerprint,
    MutationAuthority, Sha256Digest, UpscalingError,
};
use inventory::BoundCopy;
use std::path::Path;

type Result<T> = std::result::Result<T, UpscalingError>;

/// One feature choice; the planner, never a display path, selects package members.
pub struct NativeSelection<'a> {
    pub component: ComponentKind,
    pub package: &'a ValidatedPackage,
}

/// Fresh caller-observed game/build/environment, separate from binary evidence.
pub struct NativeContext {
    pub build_id: Option<u32>,
    pub environment: EnvironmentFingerprint,
    pub compatibility: CompatibilityRequest,
}

/// A captured complete inventory, including every Development copy.
#[derive(Debug)]
pub struct NativeInventory {
    root: AnchoredRoot,
    copies: Vec<BoundCopy>,
}

/// Exact replacement binding. It does not assert an immutable original exists.
#[derive(Debug)]
pub struct NativeReplacement {
    candidate: CandidateId,
    authority: EntryAuthority,
    before: EntrySnapshot,
    component: ComponentKind,
    package: Sha256Digest,
    member: String,
    after: Sha256Digest,
    version: Option<String>,
}

impl NativeReplacement {
    pub fn candidate(&self) -> &CandidateId {
        &self.candidate
    }
    pub fn authority(&self) -> &EntryAuthority {
        &self.authority
    }
    pub fn before(&self) -> &EntrySnapshot {
        &self.before
    }
    pub const fn component(&self) -> ComponentKind {
        self.component
    }
    pub fn package(&self) -> &Sha256Digest {
        &self.package
    }
    pub fn member(&self) -> &str {
        &self.member
    }
    pub fn after(&self) -> &Sha256Digest {
        &self.after
    }
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }
}

/// Internally bound planning result, not a serialized preview or execution ticket.
///
/// The lifecycle must attach the vault's retained original, establish writer
/// quiescence, and snapshot resources before it can prepare an operation.
#[derive(Debug)]
pub struct NativePlan {
    id: Sha256Digest,
    inventory: NativeInventory,
    replacements: Vec<NativeReplacement>,
    authority: MutationAuthority,
    decisions: Vec<super::compatibility::CompatibilityDecision>,
}

impl NativeInventory {
    /// Capture exact entries before acquisition or a pending selection can go stale.
    ///
    /// # Errors
    /// Refuses incomplete discovery, unsafe metadata and inconsistent observations.
    pub fn capture(app_id: u32, path: &Path) -> Result<Self> {
        let root = AnchoredRoot::open(app_id, path)?;
        let copies = inventory::capture(&root)?;
        Ok(Self { root, copies })
    }

    /// Plan all selected features as one coherent batch, allowing older releases.
    ///
    /// # Errors
    /// Any stale, conflicting, unsupported or missing matching member blocks all.
    pub fn plan(
        self,
        context: &NativeContext,
        selections: &[NativeSelection<'_>],
    ) -> Result<NativePlan> {
        self.revalidate()?;
        selection::plan(self, context, selections)
    }

    fn revalidate(&self) -> Result<()> {
        if inventory::capture(&self.root)? != self.copies {
            return Err(UpscalingError::StalePlan);
        }
        Ok(())
    }
}

impl NativePlan {
    pub fn id(&self) -> &Sha256Digest {
        &self.id
    }
    pub fn replacements(&self) -> &[NativeReplacement] {
        &self.replacements
    }
    pub fn authority(&self) -> &MutationAuthority {
        &self.authority
    }
    pub fn decisions(&self) -> &[super::compatibility::CompatibilityDecision] {
        &self.decisions
    }

    /// Recheck the whole captured set, exact before identities and bound payloads.
    ///
    /// # Errors
    /// New/deleted/changed copies or changed package payloads invalidate this plan.
    pub fn revalidate(&self, packages: &[&ValidatedPackage]) -> Result<()> {
        self.inventory.revalidate()?;
        for replacement in &self.replacements {
            let package = packages
                .iter()
                .find(|package| {
                    package_binding(package.audit()).is_ok_and(|id| id == replacement.package)
                })
                .ok_or(UpscalingError::StalePlan)?;
            if Sha256Digest::of_bytes(&package.read_member(&replacement.member)?)
                != replacement.after
            {
                return Err(UpscalingError::Integrity);
            }
        }
        Ok(())
    }
}

fn package_binding(audit: &PackageAudit) -> Result<Sha256Digest> {
    let bytes = serde_json::to_vec(audit).map_err(|_| UpscalingError::Integrity)?;
    Ok(Sha256Digest::of_bytes(&bytes))
}
