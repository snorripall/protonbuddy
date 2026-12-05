//! Recommendation evidence is not a measurement of runtime benefit.
use crate::models::SystemInfo;
use crate::params::launch_options::LaunchError;
use serde::Serialize;

/// Caller-observed tool metadata, not proof of activation or option support.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RuntimeEvidence {
    #[default]
    Unknown,
    Identified {
        tool: String,
        version: String,
    },
}

/// Passed observations keep policy evaluation independent of the live host.
pub struct PolicyContext<'a> {
    pub system: &'a SystemInfo,
    pub runtime: RuntimeEvidence,
}

/// Snapshot of the observations actually used by the policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PolicyEvidence {
    pub gpu_vendor: Option<String>,
    pub compositor: Option<String>,
    pub runtime: RuntimeEvidence,
    pub gamemode_detected: bool,
    pub mangohud_detected: bool,
}

/// Recognition alone never establishes applicability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Applicability {
    Available,
    Unavailable,
    Unknown,
    Inapplicable,
}

/// Machine-readable reasons; no inferred performance or population statistics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    OptionalGameMode,
    MonitoringOptIn,
    ExplicitCaptureOnly,
    RuntimeSpecific,
    LegacyOption,
    DriverSpecific,
}

/// Documentation provenance, separate from machine/runtime observations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "reference", rename_all = "snake_case")]
pub enum Source {
    ProtonRuntimeOptions,
    GameModeReadme,
    RecognitionCatalog,
}

impl Source {
    pub const fn reference(self) -> &'static str {
        match self {
            Self::ProtonRuntimeOptions => {
                "https://github.com/ValveSoftware/Proton/tree/proton_10.0#runtime-config-options"
            }
            Self::GameModeReadme => "https://github.com/FeralInteractive/gamemode/tree/1.8.2",
            Self::RecognitionCatalog => "protonbuddy:recognition-catalog-v3",
        }
    }
}

/// An assessment of a recognized selection, not a recommendation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecognizedOption {
    pub name: String,
    pub value: Option<String>,
    pub applicability: Applicability,
    pub reason: Reason,
    pub source: Source,
}

/// Existing selections retain raw spelling even if unknown or inapplicable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelectedOption {
    pub raw: String,
    pub recognized: Option<RecognizedOption>,
}

/// Optional advice is never selected or published by policy evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Proposal {
    pub name: &'static str,
    pub value: Option<&'static str>,
    pub reason: Reason,
    pub source: Source,
    pub applicability: Applicability,
    pub optional: bool,
}

impl Proposal {
    pub fn launch_fragment(&self) -> String {
        match self.value {
            Some(value) => format!("{}={value}", self.name),
            None => self.name.to_owned(),
        }
    }
}

/// Read-only policy result. `original` is never reconstructed from tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PolicyReport {
    pub schema_version: u32,
    pub original: String,
    pub selected: Vec<SelectedOption>,
    pub proposals: Vec<Proposal>,
    pub issues: Vec<LaunchError>,
    pub evidence: PolicyEvidence,
}
