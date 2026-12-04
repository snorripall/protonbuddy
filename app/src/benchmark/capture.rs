//! Opt-in blocking capture API. Call from an application background executor.
//! Preparing/activating never executes MangoHUD or a game.
mod complete;
mod files;
mod launch;
mod lease;
mod lifecycle;
mod manifest;
mod observer;
mod recover;
mod target;

use super::types::{BenchmarkContext, RunId};
pub use lifecycle::{ActiveCapture, ArmedCapture, PreparedCapture};
pub use manifest::RetainedCapture;
pub use recover::discover;
use serde::{Deserialize, Serialize};
use std::{fmt, path::PathBuf};
pub use target::CaptureTarget;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureState {
    Prepared,
    Configured,
    Recording,
    Imported,
    Incomplete,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureStage {
    Prepare,
    Arm,
    Activate,
    Observe,
    Finalize,
    Import,
    Restore,
    Recover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureIssue {
    InvalidDuration,
    InvalidDeclaration,
    UnsafePath,
    ChangedIdentity,
    MissingTool,
    LaunchGrammar,
    ConfigGrammar,
    ForeignEdit,
    Busy,
    ObserverLost,
    WriterOpen,
    CompletionUnproven,
    InvalidLog,
    Storage,
    Publication,
    Io,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureError {
    pub stage: CaptureStage,
    pub issue: CaptureIssue,
}
impl CaptureError {
    pub(super) const fn new(stage: CaptureStage, issue: CaptureIssue) -> Self {
        Self { stage, issue }
    }
    pub const fn guidance(&self) -> &'static str {
        match self.issue {
            CaptureIssue::InvalidDuration => {
                "Choose a capture duration from 1 through 3600 seconds."
            }
            CaptureIssue::InvalidDeclaration => "Supply a nonempty scenario and protocol.",
            CaptureIssue::UnsafePath => {
                "Choose an absolute private directory without links or configuration delimiters."
            }
            CaptureIssue::ChangedIdentity => {
                "Reselect the unchanged Steam installation, account, game and output directory."
            }
            CaptureIssue::MissingTool => {
                "Install or select an available MangoHUD executable before preparing capture."
            }
            CaptureIssue::LaunchGrammar => {
                "Resolve duplicate assignments, shell controls or unsupported launch grammar before Save."
            }
            CaptureIssue::ConfigGrammar => {
                "Use unique comma-separated literal MangoHUD keys; remove conflicting capture keys and config-file/preset overrides before Save."
            }
            CaptureIssue::ForeignEdit => {
                "Temporary capture keys changed externally; reconcile them manually. Other launch text was preserved."
            }
            CaptureIssue::Busy => {
                "End the existing application capture observer before starting another."
            }
            CaptureIssue::ObserverLost => {
                "Observation was interrupted. Explicitly finalize only after the writer has stopped."
            }
            CaptureIssue::WriterOpen => {
                "The capture still has a writable handle. Stop logging before explicit finalization."
            }
            CaptureIssue::CompletionUnproven => {
                "Writer completion could not be verified. Retain this capture as incomplete."
            }
            CaptureIssue::InvalidLog => "The completed log is not a valid MangoHUD sample series.",
            CaptureIssue::Storage => {
                "The benchmark transaction failed; retain the incomplete capture for inspection."
            }
            CaptureIssue::Publication => {
                "Publication or transient cleanup needs reconciliation; retained ownership records identify it."
            }
            CaptureIssue::Io => {
                "Capture filesystem access failed; retain the capture and check directory permissions."
            }
        }
    }
}
impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.stage, self.guidance())
    }
}
impl std::error::Error for CaptureError {}
type Result<T> = std::result::Result<T, CaptureError>;
pub(super) fn io(_: impl fmt::Debug) -> CaptureError {
    CaptureError::new(CaptureStage::Observe, CaptureIssue::Io)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CleanupOutcome {
    NotConfigured,
    Pending,
    Restored,
    Conflict,
    Failed(CaptureError),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureOutcome {
    pub state: CaptureState,
    pub run_id: Option<RunId>,
    pub error: Option<CaptureError>,
    pub cleanup: CleanupOutcome,
}

#[derive(Debug)]
pub enum CaptureEvent {
    Configured,
    Created {
        filename: String,
        context: Box<BenchmarkContext>,
    },
    ClosedWrite {
        filename: String,
    },
    Finished(CaptureOutcome),
}

pub struct CaptureOptions {
    pub root: PathBuf,
    pub database: PathBuf,
    pub lock_root: PathBuf,
    pub mangohud: PathBuf,
    pub scenario: String,
    pub protocol: String,
    pub duration_seconds: u32,
}
impl CaptureOptions {
    /// Default duration is 60 seconds; the explicit root never falls back to cwd.
    pub fn new(root: PathBuf, database: PathBuf, lock_root: PathBuf, mangohud: PathBuf) -> Self {
        Self {
            root,
            database,
            lock_root,
            mangohud,
            scenario: String::new(),
            protocol: String::new(),
            duration_seconds: 60,
        }
    }
}
