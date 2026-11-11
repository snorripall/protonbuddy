use super::*;
use crate::upscaling::inspect::{Inspection, inspect_bytes, scan};

pub(super) fn root(game: &Game) -> Result<AnchoredRoot> {
    let id = game
        .id
        .parse::<u32>()
        .map_err(|_| UpscalingError::InvalidInput)?;
    if id == 0 || !Path::new(&game.path).is_absolute() {
        return Err(UpscalingError::InvalidInput);
    }
    AnchoredRoot::open(id, Path::new(&game.path))
}

pub(super) fn filename(component: ComponentKind) -> Result<&'static str> {
    match component {
        ComponentKind::DlssSuperResolution => Ok("nvngx_dlss.dll"),
        ComponentKind::DlssFrameGeneration => Ok("nvngx_dlssg.dll"),
        ComponentKind::DlssRayReconstruction => Ok("nvngx_dlssd.dll"),
        ComponentKind::FsrLegacyCandidate
        | ComponentKind::FsrSharedCandidate
        | ComponentKind::FsrMonolithicApi
        | ComponentKind::FsrLoader
        | ComponentKind::FsrUpscalerProvider
        | ComponentKind::FsrFrameGenerationProvider
        | ComponentKind::OtherAmdEffect => Err(UpscalingError::InvalidComponent),
    }
}

pub(super) fn pe(
    bytes: &[u8],
    component: ComponentKind,
) -> Result<crate::upscaling::inspect::PeInspection> {
    let expected = filename(component)?;
    let inspection = inspect_bytes(bytes);
    let file = pelite::PeFile::from_bytes(bytes).map_err(|_| UpscalingError::Integrity)?;
    let machine_matches = match &file {
        pelite::Wrap::T32(_) => inspection.machine == Some(0x14c),
        pelite::Wrap::T64(_) => inspection.machine == Some(0x8664),
    };
    let original = inspection
        .evidence
        .iter()
        .filter_map(|e| match e {
            InspectionEvidence::OriginalFilename(name) => Some(name),
            InspectionEvidence::FilenameCandidate
            | InspectionEvidence::PeExports(_)
            | InspectionEvidence::CatalogDigest(_)
            | InspectionEvidence::Inconclusive => None,
        })
        .collect::<Vec<_>>();
    let exports = inspection.evidence.iter().find_map(|e| match e {
        InspectionEvidence::PeExports(names) => Some(names),
        InspectionEvidence::FilenameCandidate
        | InspectionEvidence::OriginalFilename(_)
        | InspectionEvidence::CatalogDigest(_)
        | InspectionEvidence::Inconclusive => None,
    });
    // NVIDIA production DLLs can record a changelist as OriginalFilename.
    let product_roles = file
        .resources()
        .ok()
        .and_then(|resources| resources.version_info().ok())
        .map(|info| {
            info.translation()
                .iter()
                .filter_map(|language| {
                    let product = info.value(*language, "ProductName")?.to_ascii_lowercase();
                    match product.as_str() {
                        "nvidia deep learning supersampling" => {
                            Some(ComponentKind::DlssSuperResolution)
                        }
                        name if name.starts_with("nvidia dlss-g") => {
                            Some(ComponentKind::DlssFrameGeneration)
                        }
                        "nvidia dlss ray reconstruction" => {
                            Some(ComponentKind::DlssRayReconstruction)
                        }
                        _ => None,
                    }
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let named_role_conflict = original.iter().any(|name| {
        ["nvngx_dlss.dll", "nvngx_dlssg.dll", "nvngx_dlssd.dll"]
            .into_iter()
            .any(|known| name.eq_ignore_ascii_case(known) && known != expected)
    });
    let identified = (!original.is_empty()
        && original
            .iter()
            .all(|name| name.eq_ignore_ascii_case(expected)))
        || product_roles.contains(&component);
    if !inspection.complete
        || !machine_matches
        || file.file_header().Characteristics & 0x2000 == 0
        || !identified
        || named_role_conflict
        || product_roles.iter().any(|role| *role != component)
        || !exports.is_some_and(|names| {
            names.iter().any(|n| n == "NVSDK_NGX_GetAPIVersion")
                && names.iter().any(|n| n == "NVSDK_NGX_D3D12_EvaluateFeature")
        })
    {
        return Err(UpscalingError::InvalidComponent);
    }
    Ok(inspection)
}

pub(super) fn selected(
    game: &Game,
    id: &CandidateId,
    root: &AnchoredRoot,
) -> Result<(Inspection, LibraryComponent, EntryAuthority, EntrySnapshot)> {
    root.revalidate()?;
    let inspection = scan(Path::new(&game.path));
    // Partial discovery is never permission to mutate even a seemingly valid copy.
    if inspection.inventory.scan != ScanCompleteness::Complete {
        return Err(UpscalingError::StalePlan);
    }
    let library = inspection
        .inventory
        .libraries
        .iter()
        .find(|c| &c.id == id)
        .ok_or(UpscalingError::StalePlan)?
        .clone();
    filename(library.component)?;
    let authority = inspection
        .candidate(id)
        .ok_or(UpscalingError::StalePlan)?
        .authority
        .clone();
    let entry = root.preflight(&authority.relative_path)?;
    if *entry.authority() != authority {
        return Err(UpscalingError::StalePlan);
    }
    let (hash, _) = regular(&entry.before().snapshot)?;
    let metadata = pe(&entry.before().bytes, library.component)?;
    if library.sha256.as_ref() != Some(hash) || library.machine != metadata.machine {
        return Err(UpscalingError::StalePlan);
    }
    let snapshot = entry.before().snapshot.clone();
    Ok((inspection, library, authority, snapshot))
}

pub(super) fn regular(snapshot: &EntrySnapshot) -> Result<(&Sha256Digest, u32)> {
    match snapshot {
        EntrySnapshot::RegularFile { object, mode } => Ok((object, *mode)),
        EntrySnapshot::Absent | EntrySnapshot::Symlink { .. } => Err(UpscalingError::UnsafePath),
    }
}

pub(super) fn key(root: &InstallationIdentity, path: &RelativePathBytes) -> Sha256Digest {
    let mut bytes = root.id().as_str().as_bytes().to_vec();
    bytes.extend_from_slice(path.as_bytes());
    Sha256Digest::of_bytes(&bytes)
}
