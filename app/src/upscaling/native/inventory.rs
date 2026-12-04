//! Exact read-only entry capture and matching-set freshness.

use super::super::inspect;
use super::super::paths::AnchoredRoot;
use super::super::types::{
    CandidateId, ComponentKind, EntryAuthority, EntrySnapshot, ScanCompleteness, Sha256Digest,
    UpscalingError,
};
use super::Result;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct BoundCopy {
    pub candidate: CandidateId,
    pub authority: EntryAuthority,
    pub before: EntrySnapshot,
    pub hint: ComponentKind,
    pub bytes: Vec<u8>,
}

pub(super) fn capture(root: &AnchoredRoot) -> Result<Vec<BoundCopy>> {
    root.revalidate()?;
    let path = Path::new(OsStr::from_bytes(root.identity().resolved_root.as_bytes()));
    let scan = inspect::scan(path);
    if scan.inventory.scan != ScanCompleteness::Complete {
        return Err(UpscalingError::StalePlan);
    }
    let mut copies = Vec::new();
    for library in &scan.inventory.libraries {
        let candidate = scan
            .candidate(&library.id)
            .ok_or(UpscalingError::MissingMutationAuthority)?;
        let entry = root.preflight(&candidate.authority.relative_path)?;
        if entry.authority() != &candidate.authority
            || library.sha256.as_ref() != Some(&Sha256Digest::of_bytes(&entry.before().bytes))
        {
            return Err(UpscalingError::StalePlan);
        }
        copies.push(BoundCopy {
            candidate: library.id.clone(),
            authority: candidate.authority.clone(),
            before: entry.before().snapshot.clone(),
            hint: library.component,
            bytes: entry.before().bytes.clone(),
        });
    }
    copies.sort_by(|a, b| {
        a.authority
            .relative_path
            .as_bytes()
            .cmp(b.authority.relative_path.as_bytes())
    });
    root.revalidate()?;
    Ok(copies)
}
