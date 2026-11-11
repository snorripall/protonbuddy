//! Operation-specific compatibility evidence and non-mutating settings guidance.

use crate::dlss::{DlssInfo, DlssStatus};
use crate::upscaling::types::{
    CompatibilityStatus, ComponentKind, GraphicsApi, OperationKind, RuntimeObservation,
    SavedSelection,
};
use serde::{Deserialize, Serialize};

const PROFILE_DATA: &str = include_str!("../../data/upscaling/compatibility.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Linux,
    Windows,
}

impl Platform {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Linux => "Linux",
            Self::Windows => "Windows",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StructuralEvidence {
    pub target_selected: bool,
    pub path_valid: bool,
    pub target_component: Option<ComponentKind>,
    pub replacement_component: Option<ComponentKind>,
    pub target_machine: Option<u16>,
    pub replacement_machine: Option<u16>,
    pub bundle_complete: bool,
    pub loader_conflict: bool,
    pub originals_available: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeCapabilityStatus {
    Supported,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeCapabilityEvidence {
    pub component: ComponentKind,
    pub support: NativeCapabilityStatus,
    pub source_url: String,
    pub checked_date: String,
    pub conditions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompatibilityRequest {
    pub app_id: Option<u32>,
    pub exact_title: Option<String>,
    pub operation: OperationKind,
    /// Exact game input label, e.g. "DLSS" or "FSR2".
    pub input: Option<String>,
    pub output: Option<String>,
    pub component: Option<ComponentKind>,
    pub api: Option<GraphicsApi>,
    pub platform: Option<Platform>,
    pub game_build: Option<String>,
    pub gpu: Option<String>,
    pub proton: Option<String>,
    pub optiscaler_build: Option<String>,
    pub native_capability: Option<NativeCapabilityEvidence>,
    pub saved_input: SavedSelection,
    pub offline_acknowledged: bool,
    pub online_only: Option<bool>,
    pub anti_cheat_blocks_injection: Option<bool>,
    pub experimental_acknowledged: bool,
    pub structure: StructuralEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompatibilityDecision {
    pub schema_version: u32,
    pub status: CompatibilityStatus,
    pub structural_eligible: bool,
    pub experimental_eligible: bool,
    pub reasons: Vec<String>,
    pub evidence: Vec<ScopedEvidence>,
    pub prerequisites: Vec<String>,
    pub settings: SettingsGuidance,
    pub native_capability: Option<NativeCapabilityEvidence>,
    /// Inventory, saved settings and requested output do not establish activation.
    pub runtime: RuntimeObservation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopedEvidence {
    pub source_url: String,
    pub checked_date: String,
    pub evidence_kind: String,
    pub operation: OperationKind,
    pub input: Option<String>,
    pub output: Option<String>,
    pub api: Vec<GraphicsApi>,
    pub platform: Option<String>,
    pub assessment: CompatibilityStatus,
    pub reason: String,
    pub conditions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsGuidance {
    pub saved_input: SavedSelection,
    pub requested_output: Option<String>,
    pub native_component: Option<ComponentKind>,
    pub native_game_setting: Option<NativeGameSetting>,
    pub native_prerequisites: Vec<NativePrerequisite>,
    pub loader: Option<String>,
    pub optiscaler_settings: Vec<String>,
    pub wine_override: Option<String>,
    pub instructions: Vec<String>,
    pub graphics_settings_written: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeGameSetting {
    DlssSuperResolution,
    DlssFrameGeneration,
    DlssRayReconstruction,
    FsrUpscalingIntegration,
    FsrFrameGenerationIntegration,
    ExistingGameIntegration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativePrerequisite {
    ExplicitlySelectComponent,
    ExistingGameIntegrationRequired,
    KeepCorrespondingGameSettingEnabled,
    MatchComponentAndArchitecture,
    PreserveOriginalAndBeforeState,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileData {
    schema_version: u32,
    checked_date: String,
    profiles: Vec<GameProfile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GameProfile {
    app_id: u32,
    normalized_title: String,
    facts: Vec<ProfileFact>,
    loader: Option<String>,
    settings: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFact {
    operation: OperationKind,
    input: Option<String>,
    #[serde(default)]
    input_is_any: bool,
    output: Option<String>,
    #[serde(default)]
    output_is_any: bool,
    api: Vec<GraphicsApi>,
    #[serde(default)]
    api_is_any: bool,
    platform: Option<String>,
    assessment: CompatibilityStatus,
    required_gpu: Option<String>,
    required_optiscaler_build: Option<String>,
    source_url: String,
    evidence_kind: String,
    reason: String,
    conditions: Vec<String>,
}

/// Resolve only a verified app ID or an exact normalized title; never fuzzy-match.
pub fn profile_matches(app_id: Option<u32>, title: Option<&str>) -> bool {
    let Ok(data) = profile_data() else {
        return false;
    };
    let normalized = title.map(normalize_title);
    data.profiles
        .iter()
        .any(|profile| identity_matches(profile, app_id, normalized.as_deref()))
}

/// Combine the existing parser's DLSS status with only recognized Cyberpunk selectors.
///
/// `DlssInfo` carries the established quality/index/conflict/DLAA result. The explicit
/// resolution selector contributes FSR/Off semantics; custom prefixes remain unknown.
pub fn cyberpunk_saved_input(
    app_id: Option<u32>,
    exact_title: Option<&str>,
    group_name: &str,
    selector_name: &str,
    selector_value: Option<&str>,
    dlss_info: Option<&DlssInfo>,
) -> SavedSelection {
    if !matches_game(app_id, exact_title, 1091500, "cyberpunk 2077") {
        return SavedSelection::Unknown;
    }
    let Some(info) = dlss_info.filter(|info| info.settings_source.is_some()) else {
        return SavedSelection::Unknown;
    };
    match (group_name, selector_name) {
        ("/graphics/presets", "ResolutionScaling") => match selector_value {
            Some("DLSS") => saved_input_from_dlss_status(info.super_resolution),
            Some("FSR") if info.super_resolution == DlssStatus::Disabled => SavedSelection::Fsr,
            Some("Off") if info.super_resolution == DlssStatus::Disabled => {
                SavedSelection::Disabled
            }
            Some("FSR" | "Off") => SavedSelection::Unknown,
            Some(_) | None => SavedSelection::Unknown,
        },
        ("/graphics/dynamicresolution", "DLSS") => {
            saved_input_from_dlss_status(info.super_resolution)
        }
        _ => SavedSelection::Unknown,
    }
}

fn saved_input_from_dlss_status(status: DlssStatus) -> SavedSelection {
    match status {
        DlssStatus::Enabled => SavedSelection::Dlss,
        DlssStatus::Disabled => SavedSelection::Disabled,
        DlssStatus::Dlaa => SavedSelection::Dlaa,
        DlssStatus::Unknown => SavedSelection::Unknown,
    }
}

/// Evaluate evidence and prerequisites without inspecting hardware or changing settings.
pub fn assess(request: &CompatibilityRequest) -> CompatibilityDecision {
    let Ok(data) = profile_data() else {
        return empty_decision(
            request,
            CompatibilityStatus::Unknown,
            "Compatibility data is invalid.",
        );
    };
    let profile = find_profile(&data, request);
    let facts: Vec<_> = profile
        .into_iter()
        .flat_map(|profile| profile.facts.iter())
        .filter(|fact| fact_matches(fact, request))
        .map(|fact| ScopedEvidence {
            source_url: fact.source_url.clone(),
            checked_date: data.checked_date.clone(),
            evidence_kind: fact.evidence_kind.clone(),
            operation: fact.operation,
            input: fact.input.clone(),
            output: fact.output.clone(),
            api: fact.api.clone(),
            platform: fact.platform.clone(),
            assessment: fact.assessment,
            reason: fact.reason.clone(),
            conditions: fact.conditions.clone(),
        })
        .collect();

    let mut reasons = Vec::new();
    let mut prerequisites = Vec::new();
    let structural_eligible = structure_is_eligible(request, &mut reasons, &mut prerequisites);
    let known_fact = facts
        .iter()
        .find(|fact| fact.assessment == CompatibilityStatus::Incompatible);
    let native_capability = if request.operation == OperationKind::NativeUpdate {
        request.native_capability.as_ref().filter(|evidence| {
            request.component == Some(evidence.component)
                && request.structure.target_component == Some(evidence.component)
        })
    } else {
        None
    };
    let unsupported_native_capability = native_capability
        .is_some_and(|evidence| evidence.support == NativeCapabilityStatus::Unsupported);

    if request.operation == OperationKind::Optiscaler {
        if request.online_only == Some(true) {
            reasons.push("The game is known to require online-only operation.".into());
        }
        if request.anti_cheat_blocks_injection == Some(true) {
            reasons.push("Known anti-cheat policy blocks unknown DLL injection.".into());
        }
        if request.online_only.is_none() {
            prerequisites.push("Confirm the game can be run offline/single-player.".into());
        }
        if request.anti_cheat_blocks_injection.is_none() {
            prerequisites.push("Anti-cheat and integrity policy is unknown.".into());
        }
        if !request.offline_acknowledged {
            prerequisites
                .push("Explicitly acknowledge the offline/single-player prerequisite.".into());
        }
    }
    if let Some(fact) = known_fact {
        reasons.push(fact.reason.clone());
    }
    if let Some(evidence) = native_capability {
        if evidence.support == NativeCapabilityStatus::Unsupported {
            reasons.push(format!(
                "Explicit capability evidence marks selected {} unsupported: {} (checked {}).",
                component_label(evidence.component),
                evidence.source_url,
                evidence.checked_date
            ));
        }
    } else if request.operation == OperationKind::NativeUpdate {
        prerequisites.push(
            "Selected native component hardware capability is unknown; no GPU name is used to infer support."
                .into(),
        );
        if request.native_capability.is_some() {
            prerequisites.push(
                "Capability evidence does not match the explicitly selected native component."
                    .into(),
            );
        }
    }

    if request.api.is_none() {
        prerequisites
            .push("Graphics API is unknown; do not infer a Windows or Proton backend.".into());
    }
    if request.platform.is_none() {
        prerequisites.push("Platform is unknown.".into());
    }
    if request.gpu.is_none() {
        prerequisites.push("GPU capability is unknown; no device or vendor is inferred.".into());
    }
    if request.proton.is_none() && request.platform == Some(Platform::Linux) {
        prerequisites.push("Proton version is unknown.".into());
    }
    if request.game_build.is_none() {
        prerequisites.push("Game build is unknown.".into());
    }

    let injection_policy_conflict = request.operation == OperationKind::Optiscaler
        && (request.online_only == Some(true) || request.anti_cheat_blocks_injection == Some(true));
    let known_operation_conflict =
        injection_policy_conflict || known_fact.is_some() || unsupported_native_capability;
    let status = if known_operation_conflict {
        CompatibilityStatus::Incompatible
    } else if facts
        .iter()
        .any(|fact| fact.assessment == CompatibilityStatus::Compatible)
    {
        if let Some(fact) = facts
            .iter()
            .find(|fact| fact.assessment == CompatibilityStatus::Compatible)
        {
            reasons.push(fact.reason.clone());
        }
        CompatibilityStatus::Compatible
    } else {
        CompatibilityStatus::Unknown
    };
    if status == CompatibilityStatus::Unknown && reasons.is_empty() {
        reasons.push(
            "No operation-, input-, API- and platform-matched success evidence is available."
                .into(),
        );
    }
    let experimental_eligible = status == CompatibilityStatus::Unknown
        && structural_eligible
        && (request.operation == OperationKind::NativeUpdate || request.offline_acknowledged)
        && request.experimental_acknowledged;
    if status == CompatibilityStatus::Unknown && !request.experimental_acknowledged {
        prerequisites
            .push("Unknown compatibility requires explicit experimental acknowledgement.".into());
    }
    let settings = settings_guidance(request, profile);

    CompatibilityDecision {
        schema_version: 1,
        status,
        structural_eligible,
        experimental_eligible,
        reasons,
        evidence: facts,
        prerequisites,
        settings,
        native_capability: native_capability.cloned(),
        runtime: RuntimeObservation::NotObserved,
    }
}

fn profile_data() -> Result<ProfileData, serde_json::Error> {
    let data: ProfileData = serde_json::from_str(PROFILE_DATA)?;
    if data.schema_version != 1 {
        return Err(<serde_json::Error as serde::de::Error>::custom(
            "unsupported compatibility data schema",
        ));
    }
    Ok(data)
}

fn find_profile<'a>(
    data: &'a ProfileData,
    request: &CompatibilityRequest,
) -> Option<&'a GameProfile> {
    let normalized = request.exact_title.as_deref().map(normalize_title);
    data.profiles
        .iter()
        .find(|profile| identity_matches(profile, request.app_id, normalized.as_deref()))
}

fn identity_matches(profile: &GameProfile, app_id: Option<u32>, title: Option<&str>) -> bool {
    match app_id {
        Some(id) => id == profile.app_id,
        None => title.is_some_and(|name| name == profile.normalized_title),
    }
}

fn fact_matches(fact: &ProfileFact, request: &CompatibilityRequest) -> bool {
    fact.operation == request.operation
        && (fact.input_is_any
            || match fact.input.as_ref() {
                Some(input) => request.input.as_ref() == Some(input),
                None => request.input.is_none(),
            })
        && (fact.output_is_any
            || match fact.output.as_ref() {
                Some(output) => request.output.as_ref() == Some(output),
                None => request.output.is_none(),
            })
        && (fact.api_is_any
            || if fact.api.is_empty() {
                request.api.is_none()
            } else {
                request.api.is_some_and(|api| fact.api.contains(&api))
            })
        && fact.platform.as_deref().is_none_or(|platform| {
            request
                .platform
                .is_some_and(|value| value.as_str() == platform)
        })
        && fact
            .required_gpu
            .as_deref()
            .is_none_or(|gpu| request.gpu.as_deref() == Some(gpu))
        && fact
            .required_optiscaler_build
            .as_deref()
            .is_none_or(|build| request.optiscaler_build.as_deref() == Some(build))
}

fn structure_is_eligible(
    request: &CompatibilityRequest,
    reasons: &mut Vec<String>,
    prerequisites: &mut Vec<String>,
) -> bool {
    let structure = &request.structure;
    let mut eligible = true;
    for (valid, failure, missing) in [
        (
            structure.target_selected,
            "No exact target was selected.",
            "Select the exact target component.",
        ),
        (
            structure.path_valid,
            "Target path failed structural validation.",
            "Validate the exact target path.",
        ),
        (
            structure.bundle_complete,
            "Required replacement bundle is incomplete.",
            "Validate all required replacement files and companions.",
        ),
        (
            !structure.loader_conflict,
            "A loader/proxy conflict is present.",
            "Resolve existing loader or proxy conflicts.",
        ),
        (
            structure.originals_available,
            "Required original/before-state preservation is unavailable.",
            "Capture and verify required original and before-state snapshots.",
        ),
    ] {
        if !valid {
            eligible = false;
            reasons.push(failure.into());
            prerequisites.push(missing.into());
        }
    }
    match (structure.target_component, structure.replacement_component) {
        (Some(target), Some(replacement)) if target == replacement && target.can_manage() => {}
        (Some(_), Some(_)) => {
            eligible = false;
            reasons.push("Target and replacement components do not match.".into());
        }
        _ => {
            eligible = false;
            prerequisites.push("Target/replacement component identity is unknown.".into());
        }
    }
    match (structure.target_machine, structure.replacement_machine) {
        (Some(target), Some(replacement)) if target == replacement => {}
        (Some(_), Some(_)) => {
            eligible = false;
            reasons.push("Target and replacement PE architectures do not match.".into());
        }
        _ => {
            eligible = false;
            prerequisites.push("Target/replacement architecture is unknown.".into());
        }
    }
    if request.operation == OperationKind::NativeUpdate
        && request.component != structure.target_component
    {
        eligible = false;
        reasons.push("Native update selection does not match the exact target component.".into());
    }
    eligible
}

fn settings_guidance(
    request: &CompatibilityRequest,
    profile: Option<&GameProfile>,
) -> SettingsGuidance {
    let native_component = if request.operation == OperationKind::NativeUpdate {
        request.component
    } else {
        None
    };
    let native_game_setting = native_component.map(native_game_setting);
    let native_prerequisites = if request.operation == OperationKind::NativeUpdate {
        vec![
            NativePrerequisite::ExplicitlySelectComponent,
            NativePrerequisite::ExistingGameIntegrationRequired,
            NativePrerequisite::KeepCorrespondingGameSettingEnabled,
            NativePrerequisite::MatchComponentAndArchitecture,
            NativePrerequisite::PreserveOriginalAndBeforeState,
        ]
    } else {
        Vec::new()
    };
    let loader = match (request.operation, request.platform) {
        (OperationKind::Optiscaler, Some(Platform::Linux)) => profile
            .and_then(|profile| profile.loader.clone())
            .or_else(|| Some("dxgi.dll".into())),
        (OperationKind::Optiscaler, _) | (OperationKind::NativeUpdate, _) => None,
    };
    let mut instructions = Vec::new();
    let mut optiscaler_settings = Vec::new();
    match request.operation {
        OperationKind::NativeUpdate => {
            instructions.push("Keep the game's existing graphics settings unchanged.".into());
            instructions
                .push("A native library update does not add missing game integration.".into());
        }
        OperationKind::Optiscaler => {
            instructions.push("Keep the game's graphics option on the selected input; configure output separately.".into());
            instructions.push(
                "Place the complete pinned middleware bundle beside the real game executable."
                    .into(),
            );
            if let Some(loader) = loader.as_deref() {
                instructions.push(format!(
                    "Rename only OptiScaler.dll to the selected loader name {loader} and keep OptiScaler.ini."
                ));
                instructions.push(format!(
                    "Use the native-first Wine rule WINEDLLOVERRIDES=\"{loader_name}=n,b\" %command%; preserve unrelated launch options.",
                    loader_name = loader.trim_end_matches(".dll")
                ));
            } else {
                instructions.push(
                    "Loader guidance requires a known platform; do not infer a Windows or Proton loader.".into(),
                );
            }
            if let Some(profile) = profile.filter(|_| request.platform == Some(Platform::Linux)) {
                optiscaler_settings.clone_from(&profile.settings);
            }
            if let (Some(input), Some(output)) = (&request.input, &request.output) {
                instructions.push(format!(
                    "Selected conversion is {input} input to {output} output; this is configuration guidance, not activation evidence."
                ));
            }
        }
    }
    instructions.push(
        "Saved input, requested output, installed files and runtime activation are separate facts."
            .into(),
    );
    let wine_override = loader.as_ref().map(|_| "native-first".into());
    SettingsGuidance {
        saved_input: request.saved_input,
        requested_output: request.output.clone(),
        native_component,
        native_game_setting,
        native_prerequisites,
        loader,
        optiscaler_settings,
        wine_override,
        instructions,
        graphics_settings_written: false,
    }
}

fn native_game_setting(component: ComponentKind) -> NativeGameSetting {
    match component {
        ComponentKind::DlssSuperResolution => NativeGameSetting::DlssSuperResolution,
        ComponentKind::DlssFrameGeneration => NativeGameSetting::DlssFrameGeneration,
        ComponentKind::DlssRayReconstruction => NativeGameSetting::DlssRayReconstruction,
        ComponentKind::FsrFrameGenerationProvider => {
            NativeGameSetting::FsrFrameGenerationIntegration
        }
        ComponentKind::FsrMonolithicApi
        | ComponentKind::FsrLoader
        | ComponentKind::FsrUpscalerProvider => NativeGameSetting::FsrUpscalingIntegration,
        ComponentKind::FsrLegacyCandidate
        | ComponentKind::FsrSharedCandidate
        | ComponentKind::OtherAmdEffect => NativeGameSetting::ExistingGameIntegration,
    }
}

fn component_label(component: ComponentKind) -> &'static str {
    match component {
        ComponentKind::DlssSuperResolution => "DLSS Super Resolution",
        ComponentKind::DlssFrameGeneration => "DLSS Frame Generation",
        ComponentKind::DlssRayReconstruction => "DLSS Ray Reconstruction",
        ComponentKind::FsrLegacyCandidate => "legacy FSR candidate",
        ComponentKind::FsrSharedCandidate => "shared FSR candidate",
        ComponentKind::FsrMonolithicApi => "FSR monolithic API",
        ComponentKind::FsrLoader => "FSR loader",
        ComponentKind::FsrUpscalerProvider => "FSR upscaler provider",
        ComponentKind::FsrFrameGenerationProvider => "FSR frame-generation provider",
        ComponentKind::OtherAmdEffect => "AMD effect",
    }
}

fn empty_decision(
    request: &CompatibilityRequest,
    status: CompatibilityStatus,
    reason: &str,
) -> CompatibilityDecision {
    CompatibilityDecision {
        schema_version: 1,
        status,
        structural_eligible: false,
        experimental_eligible: false,
        reasons: vec![reason.into()],
        evidence: Vec::new(),
        prerequisites: Vec::new(),
        settings: settings_guidance(request, None),
        native_capability: None,
        runtime: RuntimeObservation::NotObserved,
    }
}

fn normalize_title(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn matches_game(app_id: Option<u32>, title: Option<&str>, id: u32, normalized_title: &str) -> bool {
    match app_id {
        Some(value) => value == id,
        None => title.is_some_and(|value| normalize_title(value) == normalized_title),
    }
}
