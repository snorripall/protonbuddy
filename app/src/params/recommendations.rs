//! Conservative advice, independent of the recognition/export catalog.
mod types;
pub use types::{
    Applicability, PolicyContext, PolicyEvidence, PolicyReport, Proposal, Reason, RecognizedOption,
    RuntimeEvidence, SelectedOption, Source,
};

use super::launch_options::{LaunchError, LaunchText, TokenKind};
use crate::models::RendererChoice;

/// Inspect existing selections and propose only evidence-backed optional tools.
/// No runtime override is warranted by vendor or tool-version metadata alone.
pub fn recommend(options: &str, context: &PolicyContext<'_>) -> PolicyReport {
    let parsed = LaunchText::parse(options);
    let mut selected = Vec::new();
    let mut issues = parsed.issues().to_vec();
    let mut renderer = RendererChoice::Unset;
    let mut gamemode_selected = false;
    for token in parsed.tokens() {
        match &token.kind {
            TokenKind::Command => continue,
            TokenKind::Wrapper(name) => {
                gamemode_selected |= name == "gamemoderun";
            }
            TokenKind::Assignment { key, value } => {
                if key == "PROTON_USE_WINED3D" {
                    let choice = match value.as_str() {
                        "0" => RendererChoice::Dxvk,
                        "1" => RendererChoice::WineD3d,
                        _ => RendererChoice::Unset,
                    };
                    match (renderer, choice) {
                        (RendererChoice::Dxvk, RendererChoice::WineD3d)
                        | (RendererChoice::WineD3d, RendererChoice::Dxvk) => {
                            issues.push(LaunchError::RendererConflict);
                        }
                        (RendererChoice::Unset, RendererChoice::Unset)
                        | (RendererChoice::Dxvk, RendererChoice::Unset)
                        | (RendererChoice::WineD3d, RendererChoice::Unset) => {}
                        (RendererChoice::Unset, RendererChoice::Dxvk)
                        | (RendererChoice::Dxvk, RendererChoice::Dxvk)
                        | (RendererChoice::Unset, RendererChoice::WineD3d)
                        | (RendererChoice::WineD3d, RendererChoice::WineD3d) => renderer = choice,
                    }
                }
            }
            TokenKind::Argument(_) => {}
        }
        let recognized = parsed.recognized(token).map(|param| {
            let (reason, source, applicability) = assessment(&param.name, context);
            RecognizedOption {
                name: param.name,
                value: param.value,
                reason,
                source,
                applicability,
            }
        });
        selected.push(SelectedOption {
            raw: options[token.span.clone()].to_owned(),
            recognized,
        });
    }
    let proposals = if issues.is_empty() && context.system.has_gamemode && !gamemode_selected {
        let (reason, source, applicability) = assessment("gamemoderun", context);
        vec![Proposal {
            name: "gamemoderun",
            value: None,
            reason,
            source,
            applicability,
            optional: true,
        }]
    } else {
        Vec::new()
    };
    PolicyReport {
        schema_version: 1,
        original: parsed.original().to_owned(),
        selected,
        proposals,
        issues,
        evidence: PolicyEvidence {
            gpu_vendor: context.system.gpu_vendor.clone(),
            compositor: context.system.compositor.clone(),
            runtime: context.runtime.clone(),
            gamemode_detected: context.system.has_gamemode,
            mangohud_detected: context.system.has_mangohud,
        },
    }
}

fn assessment(name: &str, context: &PolicyContext<'_>) -> (Reason, Source, Applicability) {
    match name {
        "gamemoderun" => (
            Reason::OptionalGameMode,
            Source::GameModeReadme,
            if context.system.has_gamemode {
                Applicability::Available
            } else {
                Applicability::Unavailable
            },
        ),
        "mangohud" => (
            Reason::MonitoringOptIn,
            Source::RecognitionCatalog,
            if context.system.has_mangohud {
                Applicability::Available
            } else {
                Applicability::Unavailable
            },
        ),
        "MANGOHUD_LOG_FILE" => (
            Reason::ExplicitCaptureOnly,
            Source::RecognitionCatalog,
            Applicability::Unknown,
        ),
        "DXVK_ASYNC" => (
            Reason::LegacyOption,
            Source::RecognitionCatalog,
            Applicability::Unknown,
        ),
        "PROTON_ENABLE_NVAPI" | "RADV_PERFTEST" => (
            Reason::DriverSpecific,
            Source::RecognitionCatalog,
            match context.system.gpu_vendor.as_deref() {
                Some(vendor)
                    if vendor.eq_ignore_ascii_case(if name == "RADV_PERFTEST" {
                        "amd"
                    } else {
                        "nvidia"
                    }) =>
                {
                    Applicability::Unknown
                }
                Some(_) => Applicability::Inapplicable,
                None => Applicability::Unknown,
            },
        ),
        "__GL_SHADER_DISK_CACHE" => (
            Reason::DriverSpecific,
            Source::RecognitionCatalog,
            Applicability::Unknown,
        ),
        _ => (
            Reason::RuntimeSpecific,
            Source::ProtonRuntimeOptions,
            Applicability::Unknown,
        ),
    }
}

#[cfg(test)]
mod tests;
