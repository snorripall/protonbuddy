//! Filename discovery is a candidate hint, never vendor or runtime proof.

use crate::upscaling::types::ComponentKind;

/// Classify a DLL name case-insensitively without inferring its effect version.
pub fn candidate_kind(name: &str) -> Option<ComponentKind> {
    let name = name.to_ascii_lowercase();
    match name.as_str() {
        "amd_fidelityfx_dx12.dll" | "amd_fidelityfx_vk.dll" => {
            Some(ComponentKind::FsrMonolithicApi)
        }
        "amd_fidelityfx_loader_dx12.dll" => Some(ComponentKind::FsrLoader),
        "amd_fidelityfx_upscaler_dx12.dll" => Some(ComponentKind::FsrUpscalerProvider),
        "amd_fidelityfx_framegeneration_dx12.dll" => {
            Some(ComponentKind::FsrFrameGenerationProvider)
        }
        _ if name.ends_with(".dll") && name.starts_with("ffx_fsr2_api") => {
            Some(ComponentKind::FsrLegacyCandidate)
        }
        _ if name.ends_with(".dll") && name.starts_with("ffx_fsr3") => {
            Some(ComponentKind::FsrSharedCandidate)
        }
        _ if name.ends_with(".dll") && name.starts_with("amd_fidelityfx_") => {
            Some(ComponentKind::OtherAmdEffect)
        }
        _ => None,
    }
}
