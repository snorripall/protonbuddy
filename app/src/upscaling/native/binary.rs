//! Installed binary roles, including Development builds, without executing code.

use super::super::artifacts::catalog;
use super::super::inspect::inspect_bytes;
use super::super::types::{ComponentKind, GraphicsApi, InspectionEvidence, UpscalingError};
use super::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BinaryRole {
    pub component: ComponentKind,
    pub machine: u16,
    pub api: Option<GraphicsApi>,
}

pub(super) fn inspect(bytes: &[u8]) -> Result<BinaryRole> {
    let inspection = inspect_bytes(bytes);
    if !inspection.complete {
        return Err(UpscalingError::InvalidComponent);
    }
    let pe = pelite::PeFile::from_bytes(bytes).map_err(|_| UpscalingError::Integrity)?;
    let machine = inspection.machine.ok_or(UpscalingError::InvalidComponent)?;
    let format_matches = match &pe {
        pelite::Wrap::T32(_) => machine == 0x14c,
        pelite::Wrap::T64(_) => machine == 0x8664,
    };
    if !format_matches || pe.file_header().Characteristics & 0x2000 == 0 {
        return Err(UpscalingError::InvalidComponent);
    }
    // Pinned catalog bytes can identify roles whose upstream metadata is unusual.
    for member in catalog()?
        .packages
        .iter()
        .flat_map(|package| &package.members)
    {
        if Some(&member.sha256) == inspection.sha256.as_ref()
            && let Some(component) = member.component
        {
            return Ok(BinaryRole {
                component,
                machine,
                api: member.api,
            });
        }
    }
    let info = pe
        .resources()
        .ok()
        .and_then(|resources| resources.version_info().ok())
        .ok_or(UpscalingError::InvalidComponent)?;
    let value = |key| {
        info.translation()
            .iter()
            .find_map(|language| info.value(*language, key))
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    let original = value("OriginalFilename");
    let product = value("ProductName");
    let description = value("FileDescription");
    let exports = inspection
        .evidence
        .iter()
        .find_map(|evidence| match evidence {
            InspectionEvidence::PeExports(names) => Some(names.as_slice()),
            InspectionEvidence::FilenameCandidate
            | InspectionEvidence::OriginalFilename(_)
            | InspectionEvidence::CatalogDigest(_)
            | InspectionEvidence::Inconclusive => None,
        })
        .unwrap_or(&[]);
    let has = |name: &str| exports.iter().any(|export| export == name);
    let original_role = match original.as_str() {
        "nvngx_dlss.dll" => Some(ComponentKind::DlssSuperResolution),
        "nvngx_dlssg.dll" => Some(ComponentKind::DlssFrameGeneration),
        "nvngx_dlssd.dll" => Some(ComponentKind::DlssRayReconstruction),
        _ => None,
    };
    let product_role = match product.as_str() {
        "nvidia deep learning supersampling" => Some(ComponentKind::DlssSuperResolution),
        name if name.starts_with("nvidia dlss-g") => Some(ComponentKind::DlssFrameGeneration),
        "nvidia dlss ray reconstruction" => Some(ComponentKind::DlssRayReconstruction),
        _ => None,
    };
    if let Some(component) = original_role.or(product_role) {
        if original_role.is_some() && product_role.is_some() && original_role != product_role
            || !has("NVSDK_NGX_GetAPIVersion")
        {
            return Err(UpscalingError::InvalidComponent);
        }
        return Ok(BinaryRole {
            component,
            machine,
            api: None,
        });
    }
    if ![
        "ffxConfigure",
        "ffxCreateContext",
        "ffxDestroyContext",
        "ffxDispatch",
        "ffxQuery",
    ]
    .iter()
    .all(|name| has(name))
    {
        return Err(UpscalingError::InvalidComponent);
    }
    let (component, api) = if description.contains("loader library") {
        (ComponentKind::FsrLoader, GraphicsApi::Dx12)
    } else if description.contains("upscaler library") {
        (ComponentKind::FsrUpscalerProvider, GraphicsApi::Dx12)
    } else if description.contains("frame generation library") {
        (ComponentKind::FsrFrameGenerationProvider, GraphicsApi::Dx12)
    } else if product == "amd fidelityfx" && description == "dx12 amd fidelityfx library" {
        (ComponentKind::FsrMonolithicApi, GraphicsApi::Dx12)
    } else if product == "amd fidelityfx" && description == "vk amd fidelityfx library" {
        (ComponentKind::FsrMonolithicApi, GraphicsApi::Vulkan)
    } else {
        return Err(UpscalingError::InvalidComponent);
    };
    Ok(BinaryRole {
        component,
        machine,
        api: Some(api),
    })
}

pub(super) fn supports_api(bytes: &[u8], api: GraphicsApi) -> bool {
    let export = match api {
        GraphicsApi::Dx11 => "NVSDK_NGX_D3D11_EvaluateFeature",
        GraphicsApi::Dx12 => "NVSDK_NGX_D3D12_EvaluateFeature",
        GraphicsApi::Vulkan => "NVSDK_NGX_VULKAN_EvaluateFeature",
    };
    inspect_bytes(bytes).evidence.iter().any(|evidence| {
        matches!(evidence, InspectionEvidence::PeExports(names) if names.iter().any(|name| name == export))
    })
}

pub(super) const fn split(component: ComponentKind) -> bool {
    match component {
        ComponentKind::FsrLoader
        | ComponentKind::FsrUpscalerProvider
        | ComponentKind::FsrFrameGenerationProvider => true,
        ComponentKind::DlssSuperResolution
        | ComponentKind::DlssFrameGeneration
        | ComponentKind::DlssRayReconstruction
        | ComponentKind::FsrLegacyCandidate
        | ComponentKind::FsrSharedCandidate
        | ComponentKind::FsrMonolithicApi
        | ComponentKind::OtherAmdEffect => false,
    }
}
