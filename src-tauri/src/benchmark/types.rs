//! Versioned, owned snapshots. Unknown context is never filled from current settings.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecordVersion {
    V1,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureId(pub String);
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunId(pub String);
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextId(pub String);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ElapsedNs(pub u64);
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fps(pub f64);
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FrameTimeMs(pub f64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SamplingMode {
    PerFrame,
    Interval,
    Unknown,
}

/// A user declaration is not evidence of per-frame collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SamplingProvenance {
    Unknown,
    Declared(SamplingMode),
    ObservedLogInterval { milliseconds: u64, source: String },
}

impl SamplingProvenance {
    pub const fn mode(&self) -> SamplingMode {
        match self {
            Self::Unknown => SamplingMode::Unknown,
            Self::Declared(mode) => *mode,
            Self::ObservedLogInterval {
                milliseconds: 0, ..
            } => SamplingMode::PerFrame,
            Self::ObservedLogInterval { .. } => SamplingMode::Interval,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormatEvidence {
    SchemaOnly,
    PinnedVersion,
    UnverifiedVersion(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureSource {
    pub capture_id: CaptureId,
    pub sampling: SamplingProvenance,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureMetadata {
    pub schema_version: RecordVersion,
    pub source: CaptureSource,
    pub source_sha256: String,
    pub format_version: String,
    pub parser_version: String,
    pub normalization_method: String,
    pub format_evidence: FormatEvidence,
    pub diagnostic_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkSample {
    pub source_line: usize,
    pub elapsed_ns: Option<ElapsedNs>,
    pub fps: Option<Fps>,
    pub frametime_ms: Option<FrameTimeMs>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagnosticKind {
    MissingValue,
    InvalidNumeric,
    RowWidth,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowDiagnostic {
    pub source_line: usize,
    pub column: String,
    pub kind: DiagnosticKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkCapture {
    pub metadata: CaptureMetadata,
    pub samples: Vec<BenchmarkSample>,
    pub diagnostics: Vec<RowDiagnostic>,
}

/// Upstream aggregate definitions remain separate from normalized frame samples.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BenchmarkSummary {
    pub metadata: CaptureMetadata,
    pub average_fps: Option<Fps>,
    pub average_frametime_ms: Option<FrameTimeMs>,
    pub upstream_low_1pct_fps: Option<Fps>,
    pub diagnostics: Vec<RowDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MangoHudDocument {
    Samples(BenchmarkCapture),
    Summary(BenchmarkSummary),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeWindow {
    pub start_ns: ElapsedNs,
    pub end_ns: ElapsedNs,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BenchmarkRun {
    pub schema_version: RecordVersion,
    pub run_id: RunId,
    pub capture_id: CaptureId,
    pub context_id: ContextId,
    pub name: String,
    pub scenario: String,
    pub protocol: Option<String>,
    pub replicate_group: Option<String>,
    pub window: Option<TimeWindow>,
    pub metric_method: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpscalerIdentity {
    pub component: String,
    pub version: Option<String>,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclaredSettings {
    pub resolution: Option<Resolution>,
    pub graphics: Option<String>,
    pub reported_memory_mib: Option<u64>,
    pub recognized_launch_settings: Vec<(String, String)>,
    pub unknown_launch_sha256: Option<String>,
    pub unknown_launch_redacted: bool,
    pub upscalers: Vec<UpscalerIdentity>,
    #[serde(default)]
    pub proton_tool: Option<DeclaredTool>,
    #[serde(default)]
    pub prefixes: Vec<RedactedPrefix>,
}

/// A selected mapping is a declaration, not a running-process observation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclaredTool {
    pub name: String,
    pub version: Option<String>,
    pub source: String,
}

/// Paths and account names never enter benchmark history in plaintext.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedPrefix {
    pub role: String,
    pub path_sha256: Option<String>,
    pub source: String,
    pub availability: String,
    pub redacted: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuntimeObservation {
    #[default]
    Unknown,
    Observed {
        value: String,
        source: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedContext {
    pub observed_at_unix_ms: Option<u64>,
    pub source: Option<String>,
    pub installation_id: Option<String>,
    pub game_id: Option<String>,
    pub build_id: Option<String>,
    pub proton_tool: Option<String>,
    pub execution_gpu: Option<String>,
    pub ui_renderer: Option<String>,
    pub driver: Option<String>,
    pub kernel: Option<String>,
    pub graphics_api: Option<String>,
    pub upscaler_runtime: RuntimeObservation,
    pub frame_generation_runtime: RuntimeObservation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BenchmarkContext {
    pub schema_version: RecordVersion,
    pub context_id: ContextId,
    pub declared: DeclaredSettings,
    pub observed: ObservedContext,
}
