use crate::benchmark::{store::GameKey, types::*};
use serde::{Deserialize, Serialize};

/// Values are never replaced with zero when unavailable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Metric {
    Available(f64),
    Unavailable(Unavailable),
}

impl Metric {
    pub fn value(&self) -> Option<f64> {
        match self {
            Self::Available(value) => Some(*value),
            Self::Unavailable(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unavailable {
    NoEligibleSamples,
    UnverifiedPerFrame,
    FewerThan100Frames,
    SummaryOnly,
    InvalidInput,
    ArithmeticRange,
    ZeroBaseline,
    MissingRunMetric,
    UnmatchedReplicateGroup,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompareError {
    InvalidBinding,
    InvalidWindow,
    InvalidSummary,
    SampleLimit,
    EmptyGroup,
    DuplicateCapture { run_id: RunId },
}

impl std::fmt::Display for CompareError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Benchmark comparison refused: {self:?}")
    }
}
impl std::error::Error for CompareError {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub input_rows: usize,
    pub selected_time_rows: usize,
    pub eligible_frames: usize,
    pub excluded_frames: usize,
    pub sample_fps_count: usize,
    pub sample_frametime_count: usize,
    /// Zero unless a verified per-frame low is actually available.
    pub tail_count: usize,
}

/// Arithmetic cell means, never frame-distribution or time-weighted metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SampleStatistics {
    pub method: String,
    pub mean_fps: Metric,
    pub mean_frametime_ms: Metric,
}

/// Owns the actual historical bindings, including the original method declaration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunMetrics {
    pub method: String,
    pub window_method: String,
    pub eligibility_method: String,
    pub game: GameKey,
    pub run: BenchmarkRun,
    pub context: BenchmarkContext,
    pub capture: CaptureMetadata,
    pub counts: Counts,
    pub mean_frametime_ms: Metric,
    pub average_fps: Metric,
    pub low_1pct_fps: Metric,
    pub sample_statistics: SampleStatistics,
    pub upstream_summary: Option<BenchmarkSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Delta {
    pub absolute_fps: Metric,
    pub relative_percent: Metric,
}

/// Explicit caller declarations, not inferred runtime identities or stored settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariantChange {
    pub baseline_id: String,
    pub candidate_id: String,
    pub description: String,
    /// Only this declared upscaler component may differ as the intended variant.
    /// All essential runtime observations still participate in comparability.
    pub upscaler_component: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComparisonSpec {
    pub scenario: String,
    pub protocol: String,
    pub variant: Option<VariantChange>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContextField {
    Game,
    Installation,
    Build,
    Scenario,
    Protocol,
    Resolution,
    Graphics,
    Method,
    Sampling,
    Normalization,
    Parser,
    GraphicsApi,
    ExecutionGpu,
    ProtonTool,
    Driver,
    Kernel,
    UpscalerRuntime,
    FrameGenerationRuntime,
    ObservationProvenance,
    ReportedMemory,
    LaunchSettings,
    UnknownLaunch,
    DeclaredTool,
    Prefixes,
    Upscalers,
    Variant,
    ReplicateGroup,
    Window,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difference {
    Unknown,
    Different,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextIssue {
    pub baseline: RunId,
    pub candidate: RunId,
    pub field: ContextField,
    pub difference: Difference,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplicateMetrics {
    pub runs: Vec<RunMetrics>,
    pub average_fps: Metric,
    pub low_1pct_fps: Metric,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Interpretation {
    DescriptiveOnly,
}

/// Equal run weights; no adjacent-history verdict or causal inference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub schema_version: RecordVersion,
    pub method: String,
    pub spec: ComparisonSpec,
    pub baseline: ReplicateMetrics,
    pub candidate: ReplicateMetrics,
    pub average_delta: Delta,
    pub low_1pct_delta: Delta,
    pub issues: Vec<ContextIssue>,
    pub interpretation: Interpretation,
}
