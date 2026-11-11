use super::*;
use std::{fs, os::unix::fs::MetadataExt, path::Path};

/// Discover retained manifests and files without polling or importing missed closes.
/// # Errors
/// Refuses foreign/replaced roots, malformed manifests and a live root observer.
pub fn discover(root: &Path) -> Result<Vec<RetainedCapture>> {
    let root = files::Directory::open(root, None)?;
    let _lease = root.lock()?;
    let mut captures = Vec::new();
    for entry in fs::read_dir(&root.path).map_err(io)? {
        let entry = entry.map_err(io)?;
        if !entry
            .file_name()
            .as_encoded_bytes()
            .starts_with(b"capture-")
        {
            continue;
        }
        let directory = files::Directory::open(&entry.path(), None)?;
        let (_, bytes) = directory.read("manifest.json", 1024 * 1024)?;
        let mut record: RetainedCapture = serde_json::from_slice(&bytes)
            .map_err(|_| CaptureError::new(CaptureStage::Recover, CaptureIssue::InvalidLog))?;
        if record.version != 1
            || record.root != root.identity()
            || record.directory != directory.identity()
            || entry.file_name().to_str() != Some(record.id())
            || !(1..=3600).contains(&record.duration)
        {
            return Err(CaptureError::new(
                CaptureStage::Recover,
                CaptureIssue::ChangedIdentity,
            ));
        }
        match record.state() {
            CaptureState::Prepared | CaptureState::Configured | CaptureState::Recording => {
                record.incomplete(CaptureError::new(
                    CaptureStage::Recover,
                    CaptureIssue::ObserverLost,
                ));
                record.restore();
                record.persist()?;
            }
            CaptureState::Imported | CaptureState::Incomplete | CaptureState::Cancelled => {}
        }
        if record.state() == CaptureState::Incomplete {
            let logs = fs::read_dir(&directory.path)
                .map_err(io)?
                .collect::<std::io::Result<Vec<_>>>()
                .map_err(io)?
                .into_iter()
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_str()
                        .is_some_and(observer::sample_name)
                })
                .collect::<Vec<_>>();
            match logs.as_slice() {
                [] => {}
                [log] => {
                    let meta = fs::symlink_metadata(log.path()).map_err(io)?;
                    if !meta.is_file()
                        || meta.nlink() != 1
                        || record
                            .log
                            .as_ref()
                            .is_some_and(|old| old.device != meta.dev() || old.inode != meta.ino())
                    {
                        record.incomplete(CaptureError::new(
                            CaptureStage::Recover,
                            CaptureIssue::ChangedIdentity,
                        ));
                    } else {
                        record.log = Some(manifest::LogIdentity {
                            name: log.file_name().into_string().map_err(io)?,
                            device: meta.dev(),
                            inode: meta.ino(),
                        });
                    }
                }
                _ => record.incomplete(CaptureError::new(
                    CaptureStage::Recover,
                    CaptureIssue::CompletionUnproven,
                )),
            }
            record.persist()?;
        }
        captures.push(record);
    }
    Ok(captures)
}
impl RetainedCapture {
    /// Explicit verification of a retained file, not an invented historical close.
    /// # Errors
    /// Refuses non-incomplete state, multiple files, changed targets or unproven writer completion.
    /// A failed finalization stays persisted as incomplete.
    pub fn finalize(mut self) -> Result<Self> {
        let _lease = self.root()?.lock()?;
        if self.state() != CaptureState::Incomplete {
            return Err(unproven());
        }
        self.target.current()?;
        if matches!(
            self.outcome.cleanup,
            CleanupOutcome::Conflict | CleanupOutcome::Failed(_)
        ) {
            return Err(CaptureError::new(
                CaptureStage::Finalize,
                CaptureIssue::ForeignEdit,
            ));
        }
        let directory = self.open()?;
        let logs: Vec<_> = fs::read_dir(&directory.path)
            .map_err(io)?
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(io)?
            .into_iter()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(observer::sample_name)
            })
            .collect();
        if logs.len() != 1 {
            return Err(unproven());
        }
        let entry = &logs[0];
        let meta = fs::symlink_metadata(entry.path()).map_err(io)?;
        if !meta.is_file() || meta.nlink() != 1 {
            return Err(unproven());
        }
        if self
            .log
            .as_ref()
            .is_some_and(|id| id.device != meta.dev() || id.inode != meta.ino())
        {
            return Err(unproven());
        }
        self.log = Some(manifest::LogIdentity {
            name: entry.file_name().into_string().map_err(io)?,
            device: meta.dev(),
            inode: meta.ino(),
        });
        // A dedicated owned thread contains the lease's blocked, TID-directed
        // SIGIO. It exits joined; no executor or application signal mask changes.
        std::thread::Builder::new()
            .name("pb-finalize".into())
            .spawn(move || {
                let owner = lease::CompletionThread::enter()?;
                if let Err(error) = complete::import(&mut self, true, &owner) {
                    self.incomplete(error.clone());
                    self.persist()?;
                    return Err(error);
                }
                self.restore();
                self.persist()?;
                Ok(self)
            })
            .map_err(io)?
            .join()
            .map_err(io)?
    }
}
fn unproven() -> CaptureError {
    CaptureError::new(CaptureStage::Finalize, CaptureIssue::CompletionUnproven)
}
