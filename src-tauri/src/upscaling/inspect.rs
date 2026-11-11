//! Bounded, read-only discovery. Private scan bindings are not mutation permission.

use super::types::{
    CandidateId, ComponentKind, EntryAuthority, InspectionEvidence, Inventory, MAX_DLL_BYTES,
    ScanCompleteness, Sha256Digest,
};
use crate::dlss::{DlssFeature, DlssInfo, DlssScanStatus};
use std::path::Path;

mod filesystem;
mod walk;
use walk::scan_selected;

const MAX_EXPORT_NAMES: usize = 4096;
const MAX_EXPORT_NAME_BYTES: usize = 256;

/// Metadata measured from one bounded byte buffer, without loading the PE.
#[derive(Debug, Clone, Default)]
pub struct PeInspection {
    pub machine: Option<u16>,
    pub file_version: Option<String>,
    pub sha256: Option<Sha256Digest>,
    pub evidence: Vec<InspectionEvidence>,
    pub complete: bool,
}

/// Inspect Machine, FileVersion, exported names and OriginalFilename resources.
/// Malformed or oversized input retains explicit uncertainty.
pub fn inspect_bytes(bytes: &[u8]) -> PeInspection {
    let mut result = PeInspection::default();
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_DLL_BYTES {
        result.evidence.push(InspectionEvidence::Inconclusive);
        return result;
    }
    result.sha256 = Some(Sha256Digest::of_bytes(bytes));
    let pe = match pelite::PeFile::from_bytes(bytes) {
        Ok(pe) => pe,
        Err(_) => {
            result.evidence.push(InspectionEvidence::Inconclusive);
            return result;
        }
    };
    result.machine = Some(pe.file_header().Machine);
    result.complete = true;
    if let Ok(resources) = pe.resources()
        && let Ok(version) = resources.version_info()
    {
        result.file_version = version
            .fixed()
            .filter(|fixed| fixed.dwSignature == 0xfeef04bd)
            .map(|fixed| {
                let value = &fixed.dwFileVersion;
                format!(
                    "{}.{}.{}.{}",
                    value.Major, value.Minor, value.Patch, value.Build
                )
            });
        for language in version.translation() {
            if let Some(name) = version.value(*language, "OriginalFilename") {
                if name.len() <= MAX_EXPORT_NAME_BYTES {
                    let evidence = InspectionEvidence::OriginalFilename(name);
                    if !result.evidence.contains(&evidence) {
                        result.evidence.push(evidence);
                    }
                } else {
                    result.complete = false;
                }
            }
        }
    }
    match pe.exports() {
        Ok(exports) => {
            let names = exports.by().and_then(|table| {
                if table.names().len() > MAX_EXPORT_NAMES {
                    return Err(pelite::Error::Bounds);
                }
                table
                    .names()
                    .iter()
                    .enumerate()
                    .map(|(index, rva)| {
                        match table.hint(index)? {
                            pelite::pe64::exports::Export::Symbol(address) => {
                                pe.slice_bytes(*address)?;
                            }
                            pelite::pe64::exports::Export::Forward(name) => {
                                if name.as_ref().len() > MAX_EXPORT_NAME_BYTES {
                                    return Err(pelite::Error::Bounds);
                                }
                            }
                        }
                        let bytes = pe.slice_bytes(*rva)?;
                        let end = bytes
                            .iter()
                            .take(MAX_EXPORT_NAME_BYTES + 1)
                            .position(|byte| *byte == 0)
                            .ok_or(pelite::Error::Bounds)?;
                        let name = std::str::from_utf8(&bytes[..end])
                            .map_err(|_| pelite::Error::Encoding)?;
                        Ok(name.to_owned())
                    })
                    .collect::<pelite::Result<Vec<_>>>()
            });
            match names {
                Ok(names) => result.evidence.push(InspectionEvidence::PeExports(names)),
                Err(_) => result.complete = false,
            }
        }
        Err(pelite::Error::Null) => {}
        Err(_) => result.complete = false,
    }
    if !result.complete {
        result.evidence.push(InspectionEvidence::Inconclusive);
    }
    result
}

/// Lossless read-time binding. Mutation must independently revalidate this state.
#[derive(Debug)]
pub struct InspectedCandidate {
    pub id: CandidateId,
    pub authority: EntryAuthority,
}

/// One scan provides both neutral inventory and the unchanged legacy projection.
#[derive(Debug, Default)]
pub struct Inspection {
    pub inventory: Inventory,
    candidates: Vec<InspectedCandidate>,
    legacy: DlssInfo,
}

impl Inspection {
    /// Lookup never reconstructs private authority from a display string.
    pub fn candidate(&self, id: &CandidateId) -> Option<&InspectedCandidate> {
        self.candidates.iter().find(|candidate| &candidate.id == id)
    }

    /// Refresh only discovery fields, leaving saved settings and their source intact.
    pub fn project_dlss(&self, info: &mut DlssInfo) {
        info.scan = self.legacy.scan;
        info.libraries.clone_from(&self.legacy.libraries);
    }

    pub fn dlss(&self) -> DlssInfo {
        self.legacy.clone()
    }
}

fn dlss_feature(component: ComponentKind) -> Option<DlssFeature> {
    match component {
        ComponentKind::DlssSuperResolution => Some(DlssFeature::SuperResolution),
        ComponentKind::DlssFrameGeneration => Some(DlssFeature::FrameGeneration),
        ComponentKind::DlssRayReconstruction => Some(DlssFeature::RayReconstruction),
        ComponentKind::FsrLegacyCandidate
        | ComponentKind::FsrSharedCandidate
        | ComponentKind::FsrMonolithicApi
        | ComponentKind::FsrLoader
        | ComponentKind::FsrUpscalerProvider
        | ComponentKind::FsrFrameGenerationProvider
        | ComponentKind::OtherAmdEffect => None,
    }
}

fn candidate_kind(name: &str, include_fsr: bool) -> Option<ComponentKind> {
    match name.to_ascii_lowercase().as_str() {
        "nvngx_dlss.dll" => Some(ComponentKind::DlssSuperResolution),
        "nvngx_dlssg.dll" => Some(ComponentKind::DlssFrameGeneration),
        "nvngx_dlssd.dll" => Some(ComponentKind::DlssRayReconstruction),
        _ if include_fsr => crate::fsr::candidate_kind(name),
        _ => None,
    }
}

impl Inspection {
    fn incomplete(&mut self, issue: &str, legacy: bool) {
        self.inventory.scan = ScanCompleteness::Partial;
        if !self
            .inventory
            .issues
            .iter()
            .any(|existing| existing == issue)
        {
            self.inventory.issues.push(issue.to_owned());
        }
        if legacy {
            self.legacy.scan = DlssScanStatus::Partial;
        }
    }
}

/// Scan all supported filename candidates, preserving every copy and path case.
/// Whole-installation symlinks are legitimate; external entry links are not read.
pub fn scan(install_dir: &Path) -> Inspection {
    scan_selected(install_dir, true)
}

/// The legacy caller uses the same walker/reader, without reading unrelated FSR DLLs.
pub(crate) fn scan_dlss(install_dir: &Path) -> DlssInfo {
    scan_selected(install_dir, false).dlss()
}
