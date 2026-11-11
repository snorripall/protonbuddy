use super::*;
use crate::upscaling::{compatibility, inspect};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

pub(super) fn registered_game(
    root: &AnchoredRoot,
    selection: &GameSelection<'_>,
) -> Result<(), UpscalingError> {
    let game = selection
        .steam
        .resolve_game(selection.library, &root.identity().app_id.to_string())
        .map_err(|_| UpscalingError::StalePlan)?;
    let resolved = std::fs::canonicalize(&game.game.path)?;
    if resolved.as_os_str().as_bytes() != root.identity().resolved_root.as_bytes() {
        return Err(UpscalingError::StalePlan);
    }
    root.revalidate()
}

pub(super) fn bind(
    root: &AnchoredRoot,
    path: &RelativePathBytes,
    absent: bool,
    bindings: &mut Vec<Binding>,
) -> Result<Vec<u8>, UpscalingError> {
    let entry = root.preflight(path)?;
    if absent != matches!(entry.before().snapshot, EntrySnapshot::Absent) {
        return Err(UpscalingError::Conflict);
    }
    bindings.push(Binding {
        authority: entry.authority().clone(),
        snapshot: entry.before().snapshot.clone(),
    });
    Ok(entry.before().bytes.clone())
}

pub(super) fn beside(
    exe: &RelativePathBytes,
    name: &str,
) -> Result<RelativePathBytes, UpscalingError> {
    let mut bytes = exe
        .as_bytes()
        .iter()
        .rposition(|byte| *byte == b'/')
        .map_or_else(Vec::new, |index| exe.as_bytes()[..=index].to_vec());
    bytes.extend_from_slice(name.as_bytes());
    RelativePathBytes::try_from(bytes)
}

pub(super) fn executable(bytes: &[u8], path: &RelativePathBytes) -> Result<String, UpscalingError> {
    let pe = pelite::PeFile::from_bytes(bytes).map_err(|_| UpscalingError::InvalidInput)?;
    if pe.file_header().Machine != 0x8664 || pe.file_header().Characteristics & 0x2002 != 2 {
        return Err(UpscalingError::InvalidComponent);
    }
    let name = Path::new(OsStr::from_bytes(path.as_bytes()))
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or(UpscalingError::UnsafePath)?;
    if !name.to_ascii_lowercase().ends_with(".exe")
        || name
            .chars()
            .any(|ch| ch.is_control() || ";=[]|".contains(ch))
    {
        return Err(UpscalingError::InvalidInput);
    }
    Ok(name.to_owned())
}

pub(super) fn native_input(
    root: &AnchoredRoot,
    path: &RelativePathBytes,
    kind: ComponentKind,
    api: GraphicsApi,
    bindings: &mut Vec<Binding>,
) -> Result<(), UpscalingError> {
    let install = Path::new(OsStr::from_bytes(root.identity().resolved_root.as_bytes()));
    let scan = inspect::scan(install);
    if scan.inventory.scan != ScanCompleteness::Complete {
        return Err(UpscalingError::InvalidComponent);
    }
    let candidate = scan
        .inventory
        .libraries
        .iter()
        .find(|library| {
            library.component == kind
                && scan
                    .candidate(&library.id)
                    .is_some_and(|candidate| candidate.authority.relative_path == *path)
        })
        .ok_or(UpscalingError::InvalidComponent)?;
    let bytes = bind(root, path, false, bindings)?;
    let pe = pelite::PeFile::from_bytes(&bytes).map_err(|_| UpscalingError::InvalidComponent)?;
    let info = inspect::inspect_bytes(&bytes);
    if pe.file_header().Characteristics & 0x2000 == 0
        || info.machine != Some(0x8664)
        || !info.complete
        || candidate.machine != Some(0x8664)
    {
        return Err(UpscalingError::InvalidComponent);
    }
    if matches!(
        kind,
        ComponentKind::FsrMonolithicApi
            | ComponentKind::FsrLoader
            | ComponentKind::FsrUpscalerProvider
            | ComponentKind::FsrFrameGenerationProvider
    ) && !crate::upscaling::artifacts::catalog()?
        .packages
        .iter()
        .flat_map(|package| &package.members)
        .any(|member| {
            member.component == Some(kind)
                && member.api == Some(api)
                && Some(&member.sha256) == info.sha256.as_ref()
        })
    {
        return Err(UpscalingError::InvalidComponent);
    }
    let required: &[&str] = match kind {
        ComponentKind::DlssSuperResolution => match api {
            GraphicsApi::Dx11 => &["NVSDK_NGX_D3D11_EvaluateFeature", "NVSDK_NGX_GetAPIVersion"],
            GraphicsApi::Dx12 => &["NVSDK_NGX_D3D12_EvaluateFeature", "NVSDK_NGX_GetAPIVersion"],
            GraphicsApi::Vulkan => &[
                "NVSDK_NGX_VULKAN_EvaluateFeature",
                "NVSDK_NGX_GetAPIVersion",
            ],
        },
        ComponentKind::FsrMonolithicApi
        | ComponentKind::FsrLoader
        | ComponentKind::FsrUpscalerProvider
        | ComponentKind::FsrFrameGenerationProvider => &[
            "ffxCreateContext",
            "ffxConfigure",
            "ffxDispatch",
            "ffxQuery",
            "ffxDestroyContext",
        ],
        ComponentKind::DlssFrameGeneration
        | ComponentKind::DlssRayReconstruction
        | ComponentKind::FsrLegacyCandidate
        | ComponentKind::FsrSharedCandidate
        | ComponentKind::OtherAmdEffect => return Err(UpscalingError::InvalidComponent),
    };
    if !info.evidence.iter().any(|evidence| match evidence {
        InspectionEvidence::PeExports(exports) => required
            .iter()
            .all(|name| exports.iter().any(|e| e == name)),
        _ => false,
    }) {
        return Err(UpscalingError::InvalidComponent);
    }
    Ok(())
}

pub(super) fn decision(
    root: &AnchoredRoot,
    request: &RecipeRequest,
) -> Result<CompatibilityDecision, UpscalingError> {
    let mut conditions = request.conditions.clone();
    conditions.app_id = Some(root.identity().app_id);
    conditions.operation = OperationKind::Optiscaler;
    conditions.platform = Some(compatibility::Platform::Linux);
    conditions.input = Some(
        match request.input {
            Upscaler::Dlss => "DLSS",
            Upscaler::Fsr => "FSR",
        }
        .to_owned(),
    );
    conditions.output = Some(
        match request.output {
            Upscaler::Dlss => "DLSS",
            Upscaler::Fsr => "FSR",
        }
        .to_owned(),
    );
    conditions.api = Some(request.api);
    conditions.optiscaler_build = Some("0.9.4".to_owned());
    if !conditions.offline_acknowledged || !request.real_game_executable_acknowledged {
        return Err(UpscalingError::InvalidInput);
    }
    conditions.structure = compatibility::StructuralEvidence {
        target_selected: true,
        path_valid: true,
        target_component: Some(ComponentKind::DlssSuperResolution),
        replacement_component: Some(ComponentKind::DlssSuperResolution),
        target_machine: Some(0x8664),
        replacement_machine: Some(0x8664),
        bundle_complete: true,
        loader_conflict: false,
        originals_available: true,
    };
    let decision = compatibility::assess(&conditions);
    match decision.status {
        CompatibilityStatus::Incompatible => Err(UpscalingError::Incompatible),
        CompatibilityStatus::Unknown if !decision.experimental_eligible => {
            Err(UpscalingError::Incompatible)
        }
        CompatibilityStatus::Compatible | CompatibilityStatus::Unknown => Ok(decision),
    }
}
