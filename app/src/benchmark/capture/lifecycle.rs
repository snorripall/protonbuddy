use super::*;
use crate::upscaling::types::Sha256Digest;
use rustix::fs::inotify;
use std::{
    fs,
    os::{fd::OwnedFd, unix::fs::PermissionsExt},
    sync::{Arc, Mutex, mpsc::Receiver},
    thread::JoinHandle,
};

/// Transient launch preview; Save requires the same freshly revalidated revision.
pub struct PreparedCapture {
    record: RetainedCapture,
    preview: String,
    revision: Sha256Digest,
}
pub struct ArmedCapture {
    record: Option<RetainedCapture>,
    observer: Option<observer::Observer>,
    preview: String,
    revision: Sha256Digest,
}
/// The application owns this handle. Drop interrupts, joins and retains recovery.
pub struct ActiveCapture {
    pub(super) fd: Option<Arc<OwnedFd>>,
    pub(super) watch: i32,
    pub(super) gate: Arc<Mutex<Option<CaptureState>>>,
    pub(super) worker: Option<JoinHandle<Result<RetainedCapture>>>,
}
impl PreparedCapture {
    /// # Errors
    /// Refuses invalid declarations, unsafe roots, unavailable MangoHUD and ambiguous launch text.
    pub fn prepare(options: CaptureOptions, target: CaptureTarget) -> Result<Self> {
        Self::prepare_inner(options, target).map_err(|mut error| {
            error.stage = CaptureStage::Prepare;
            error
        })
    }
    fn prepare_inner(options: CaptureOptions, target: CaptureTarget) -> Result<Self> {
        if !(1..=3600).contains(&options.duration_seconds) {
            return Err(CaptureError::new(
                CaptureStage::Prepare,
                CaptureIssue::InvalidDuration,
            ));
        }
        if [&options.scenario, &options.protocol]
            .iter()
            .any(|s| s.trim().is_empty() || s.len() > 4096 || s.chars().any(char::is_control))
        {
            return Err(CaptureError::new(
                CaptureStage::Prepare,
                CaptureIssue::InvalidDeclaration,
            ));
        }
        let tool = fs::metadata(&options.mangohud).map_err(|_| missing_tool())?;
        if !options.mangohud.is_absolute()
            || !tool.is_file()
            || tool.permissions().mode() & 0o111 == 0
        {
            return Err(missing_tool());
        }
        let root = files::Directory::open(&options.root, None)?;
        files::Directory::open(&options.lock_root, None)?;
        if !options.database.is_absolute()
            || options
                .database
                .components()
                .any(|p| matches!(p, std::path::Component::ParentDir))
        {
            return Err(files::unsafe_path());
        }
        let revision = target.revision()?;
        let directory = tempfile::Builder::new()
            .prefix("capture-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(&root.path)
            .map_err(io)?;
        let capture_dir = files::Directory::open(directory.path(), None)?;
        let id = directory
            .path()
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(files::unsafe_path)?
            .to_owned();
        let (delta, preview) = launch::CaptureDelta::prepare(
            &target,
            &revision,
            directory.path(),
            options.duration_seconds,
        )?;
        let record = RetainedCapture {
            version: 1,
            id,
            target,
            directory: capture_dir.identity(),
            root: root.identity(),
            database: options.database,
            locks: options.lock_root,
            scenario: options.scenario,
            protocol: options.protocol,
            duration: options.duration_seconds,
            delta,
            context: None,
            log: None,
            transient: None,
            outcome: CaptureOutcome {
                state: CaptureState::Prepared,
                run_id: None,
                error: None,
                cleanup: CleanupOutcome::NotConfigured,
            },
        };
        record.persist()?;
        let retained_path = directory.keep();
        debug_assert_eq!(retained_path, capture_dir.path);
        Ok(Self {
            record,
            preview,
            revision: revision.revision().clone(),
        })
    }
    pub fn preview(&self) -> &str {
        &self.preview
    }
    pub fn retained(&self) -> &RetainedCapture {
        &self.record
    }
    /// Subscribe the directory and return the receiver BEFORE exposing the Save operation.
    /// # Errors
    /// Refuses changed output authority or another active observer for this root.
    pub fn arm(self) -> Result<(ArmedCapture, Receiver<CaptureEvent>)> {
        let (observer, receiver) = observer::Observer::arm(&self.record).map_err(|mut error| {
            error.stage = CaptureStage::Arm;
            error
        })?;
        Ok((
            ArmedCapture {
                record: Some(self.record),
                observer: Some(observer),
                preview: self.preview,
                revision: self.revision,
            },
            receiver,
        ))
    }
}
impl ArmedCapture {
    /// Save the literal preview for precisely the prepared selection; never launch it.
    /// # Errors
    /// Refuses a switched selection/revision; failures retain an incomplete manifest.
    pub fn activate(self, selected: &CaptureTarget) -> Result<ActiveCapture> {
        self.activate_inner(selected).map_err(|mut error| {
            error.stage = CaptureStage::Activate;
            error
        })
    }
    fn activate_inner(mut self, selected: &CaptureTarget) -> Result<ActiveCapture> {
        let record = self.record.as_mut().ok_or_else(lost)?;
        if &record.target != selected {
            return Err(CaptureError::new(
                CaptureStage::Activate,
                CaptureIssue::ChangedIdentity,
            ));
        }
        record.root()?.validate()?;
        record.open()?.validate()?;
        let fresh = selected.revision()?;
        if fresh.revision() != &self.revision {
            return Err(CaptureError::new(
                CaptureStage::Activate,
                CaptureIssue::ChangedIdentity,
            ));
        }
        record.outcome.state = CaptureState::Configured;
        record.outcome.cleanup = CleanupOutcome::Pending;
        record.persist()?;
        launch::publish(record, &fresh, &self.preview)?;
        let observer = self.observer.take().ok_or_else(lost)?;
        let active = observer.spawn(record.clone())?;
        self.record = None;
        Ok(active)
    }
}
impl Drop for ArmedCapture {
    fn drop(&mut self) {
        // Closing the unactivated descriptor removes its watch without a thread.
        self.observer.take();
        if let Some(record) = &mut self.record
            && record.state() == CaptureState::Configured
        {
            record.incomplete(CaptureError::new(
                CaptureStage::Activate,
                CaptureIssue::Publication,
            ));
            record.restore();
            if let Err(error) = record.persist() {
                tracing::error!("{error}");
            }
        }
    }
}
impl ActiveCapture {
    /// # Errors
    /// Reports join/filesystem failures; a capture failure is carried in the outcome.
    pub fn finish(mut self) -> Result<RetainedCapture> {
        self.join()
    }
    /// # Errors
    /// Same as finish. Cancellation cannot undo an already committed run.
    pub fn cancel(mut self) -> Result<RetainedCapture> {
        self.stop(CaptureState::Cancelled)?;
        self.join()
    }
    /// # Errors
    /// Same as finish. Retains an interrupted capture, never imports it on reopen.
    pub fn interrupt(mut self) -> Result<RetainedCapture> {
        self.stop(CaptureState::Incomplete)?;
        self.join()
    }
    fn stop(&self, state: CaptureState) -> Result<()> {
        *self.gate.lock().map_err(io)? = Some(state);
        if let Some(fd) = &self.fd {
            match inotify::remove_watch(&**fd, self.watch) {
                Ok(()) | Err(rustix::io::Errno::INVAL) => {}
                Err(error) => return Err(io(error)),
            }
        }
        Ok(())
    }
    fn join(&mut self) -> Result<RetainedCapture> {
        let result = self.worker.take().ok_or_else(lost)?.join().map_err(io)?;
        self.fd.take();
        result
    }
}
impl Drop for ActiveCapture {
    fn drop(&mut self) {
        if self.worker.is_some() {
            if let Err(error) = self.stop(CaptureState::Incomplete) {
                tracing::error!("{error}");
            }
            if let Err(error) = self.join() {
                tracing::error!("{error}");
            }
        }
    }
}
fn missing_tool() -> CaptureError {
    CaptureError::new(CaptureStage::Prepare, CaptureIssue::MissingTool)
}
fn lost() -> CaptureError {
    CaptureError::new(CaptureStage::Observe, CaptureIssue::ObserverLost)
}
