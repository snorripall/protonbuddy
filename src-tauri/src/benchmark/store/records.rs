use super::super::types::*;
use serde::{Deserialize, Serialize};

/// Installation-qualified ownership, independent of a mutable game cache.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameKey {
    pub installation_id: String,
    pub app_id: String,
}

pub struct RunImport<'a> {
    pub bytes: &'a [u8],
    pub source: CaptureSource,
    pub game: &'a GameKey,
    pub run: &'a BenchmarkRun,
    pub context: &'a BenchmarkContext,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredRun {
    pub game: GameKey,
    pub run: BenchmarkRun,
    pub context: BenchmarkContext,
    pub capture: MangoHudDocument,
}

/// Transient references only. No comparison metrics or durable comparison rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunSelection {
    pub selected: Vec<RunId>,
    pub comparison: Option<[RunId; 2]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedRun {
    pub deleted: bool,
    pub capture_removed: bool,
    pub context_removed: bool,
}

/// The old five columns remain exact; no frame distribution can be recovered.
#[derive(Debug, Serialize)]
pub struct LegacyHistory {
    pub entry: crate::models::PerformanceEntry,
    pub average_frametime_ms: Option<FrameTimeMs>,
    pub low_1pct_fps: Option<Fps>,
    pub low_01pct_fps: Option<Fps>,
    pub sampling: SamplingProvenance,
}
