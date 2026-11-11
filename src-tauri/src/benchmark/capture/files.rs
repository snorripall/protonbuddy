use super::*;
use crate::upscaling::{paths::AnchoredRoot, types::InstallationIdentity};
use rustix::fs::{self as sys, FlockOperation, Mode, OFlags};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::fd::OwnedFd,
    os::unix::fs::MetadataExt,
    path::{Component, Path},
};

/// Namespace-pinned private root. Every access revalidates its ancestor chain.
pub(super) struct Directory {
    pub path: PathBuf,
    anchor: AnchoredRoot,
    pub fd: OwnedFd,
}
impl Directory {
    pub fn open(path: &Path, expected: Option<&InstallationIdentity>) -> Result<Self> {
        if !path.is_absolute()
            || path.components().any(|c| matches!(c, Component::ParentDir))
            || path.canonicalize().map_err(io)? != path
        {
            return Err(unsafe_path());
        }
        let anchor = AnchoredRoot::open(0, path).map_err(|_| unsafe_path())?;
        let fd = sys::open(
            path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(io)?;
        let stat = sys::fstat(&fd).map_err(io)?;
        if stat.st_mode & 0o777 != 0o700 || expected.is_some_and(|id| id != anchor.identity()) {
            return Err(unsafe_path());
        }
        Ok(Self {
            path: path.to_owned(),
            anchor,
            fd,
        })
    }
    pub fn identity(&self) -> InstallationIdentity {
        self.anchor.identity().clone()
    }
    pub fn validate(&self) -> Result<()> {
        self.anchor
            .revalidate()
            .map_err(|_| CaptureError::new(CaptureStage::Observe, CaptureIssue::ChangedIdentity))?;
        if sys::fstat(&self.fd).map_err(io)?.st_mode & 0o777 != 0o700 {
            return Err(unsafe_path());
        }
        Ok(())
    }
    pub fn lock(&self) -> Result<File> {
        self.validate()?;
        let fd = sys::openat(
            &self.fd,
            ".observer.lock",
            OFlags::RDWR | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o600),
        )
        .map_err(io)?;
        sys::flock(&fd, FlockOperation::NonBlockingLockExclusive)
            .map_err(|_| CaptureError::new(CaptureStage::Arm, CaptureIssue::Busy))?;
        Ok(File::from(fd))
    }
    pub fn read(&self, name: &str, limit: u64) -> Result<(File, Vec<u8>)> {
        self.validate()?;
        if name.is_empty() || Path::new(name).components().count() != 1 {
            return Err(unsafe_path());
        }
        let fd = sys::openat(
            &self.fd,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )
        .map_err(io)?;
        let mut file = File::from(fd);
        let before = file.metadata().map_err(io)?;
        if !before.is_file() || before.nlink() != 1 || before.len() > limit {
            return Err(unsafe_path());
        }
        let mut bytes = Vec::new();
        (&mut file)
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(io)?;
        let after = file.metadata().map_err(io)?;
        if u64::try_from(bytes.len()).map_err(io)? > limit || stamp(&before) != stamp(&after) {
            return Err(CaptureError::new(
                CaptureStage::Finalize,
                CaptureIssue::CompletionUnproven,
            ));
        }
        self.validate()?;
        Ok((file, bytes))
    }
    pub fn write_manifest(&self, bytes: &[u8]) -> Result<()> {
        self.validate()?;
        // A unique private staging file avoids trusting a retained/crashed candidate.
        let mut stage = tempfile::NamedTempFile::new_in(&self.path).map_err(io)?;
        stage.write_all(bytes).map_err(io)?;
        stage.as_file().sync_all().map_err(io)?;
        self.validate()?;
        stage.persist(self.path.join("manifest.json")).map_err(io)?;
        sys::fsync(&self.fd).map_err(io)?;
        Ok(())
    }
}
pub(super) fn stamp(meta: &fs::Metadata) -> (u64, u64, u64, i64, i64, i64, i64) {
    (
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec(),
    )
}
pub(super) fn unsafe_path() -> CaptureError {
    CaptureError::new(CaptureStage::Prepare, CaptureIssue::UnsafePath)
}
