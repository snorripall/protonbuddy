use super::*;
use crate::upscaling::{launch_options::TransientConfig, types::InstallationIdentity};

/// Private retained lifecycle facts, never a complete launch/profile archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetainedCapture {
    pub(super) version: u32,
    pub(super) id: String,
    pub(super) target: CaptureTarget,
    pub(super) directory: InstallationIdentity,
    pub(super) root: InstallationIdentity,
    pub(super) database: PathBuf,
    pub(super) locks: PathBuf,
    pub(super) scenario: String,
    pub(super) protocol: String,
    pub(super) duration: u32,
    pub(super) delta: launch::CaptureDelta,
    pub(super) context: Option<BenchmarkContext>,
    pub(super) log: Option<LogIdentity>,
    pub(super) transient: Option<TransientConfig>,
    pub(super) outcome: CaptureOutcome,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LogIdentity {
    pub name: String,
    pub device: u64,
    pub inode: u64,
}
impl RetainedCapture {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn state(&self) -> CaptureState {
        self.outcome.state
    }
    pub fn outcome(&self) -> &CaptureOutcome {
        &self.outcome
    }
    pub fn context(&self) -> Option<&BenchmarkContext> {
        self.context.as_ref()
    }
    pub fn directory(&self) -> PathBuf {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(
            self.directory.resolved_root.as_bytes(),
        ))
    }
    pub(super) fn open(&self) -> Result<files::Directory> {
        files::Directory::open(&self.directory(), Some(&self.directory))
    }
    pub(super) fn root(&self) -> Result<files::Directory> {
        use std::os::unix::ffi::OsStrExt;
        files::Directory::open(
            std::path::Path::new(std::ffi::OsStr::from_bytes(
                self.root.resolved_root.as_bytes(),
            )),
            Some(&self.root),
        )
    }
    pub(super) fn persist(&self) -> Result<()> {
        self.root()?.validate()?;
        self.open()?
            .write_manifest(&serde_json::to_vec(self).map_err(io)?)
    }
    pub(super) fn restore(&mut self) {
        self.outcome.cleanup = match launch::restore(self) {
            Ok(outcome) => outcome,
            Err(mut error) => {
                error.stage = CaptureStage::Restore;
                CleanupOutcome::Failed(error)
            }
        };
    }
    pub(super) fn incomplete(&mut self, error: CaptureError) {
        self.outcome.state = CaptureState::Incomplete;
        self.outcome.error = Some(error);
    }
}
