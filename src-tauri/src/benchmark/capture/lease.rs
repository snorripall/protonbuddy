//! Kernel stopped-writer proof; only used on dedicated owned completion threads.
use super::*;
use rustix::fs::{self as sys, Mode, OFlags};
use std::{
    fs::{self, File, Metadata},
    io::Read,
    marker::PhantomData,
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    rc::Rc,
};

// Linux asm-generic/fcntl.h. libc omits this two-integer UAPI structure.
#[repr(C)]
struct ThreadOwner {
    kind: libc::c_int,
    pid: libc::pid_t,
}
const F_SETOWN_EX: libc::c_int = 15;
const F_OWNER_TID: libc::c_int = 0;

/// !Send: this proof belongs to the dedicated thread that blocked SIGIO.
/// Its thread must exit after completion, never return to an executor pool.
pub(super) struct CompletionThread {
    tid: libc::pid_t,
    _thread: PhantomData<Rc<()>>,
}
impl CompletionThread {
    pub fn enter() -> Result<Self> {
        // SAFETY: FFI category 8. libc's sigset_t is an integer bitset; zero is
        // valid. Both C functions receive live, aligned, initialized storage.
        let mut set: libc::sigset_t = unsafe { std::mem::zeroed() };
        // SAFETY: FFI category 8. `set` remains writable and SIGIO is a valid
        // signal. pthread_sigmask affects only this dedicated current thread.
        let status = unsafe {
            if libc::sigemptyset(&mut set) != 0 || libc::sigaddset(&mut set, libc::SIGIO) != 0 {
                return Err(unproven());
            }
            libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut())
        };
        if status != 0 {
            return Err(unproven());
        }
        // SAFETY: FFI category 8. gettid has no pointer or caller preconditions.
        let tid = unsafe { libc::gettid() };
        Ok(Self {
            tid,
            _thread: PhantomData,
        })
    }
    pub fn read(
        &self,
        directory: &files::Directory,
        log: &manifest::LogIdentity,
    ) -> Result<CompletedSource<'_>> {
        directory.validate()?;
        if std::path::Path::new(&log.name).components().count() != 1 {
            return Err(unproven());
        }
        let file = File::from(
            sys::openat(
                &directory.fd,
                log.name.as_str(),
                OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(io)?,
        );
        let before = file.metadata().map_err(io)?;
        if !before.is_file()
            || before.nlink() != 1
            || before.dev() != log.device
            || before.ino() != log.inode
            || before.len() > u64::try_from(super::super::MAX_INPUT_BYTES).map_err(io)?
        {
            return Err(unproven());
        }
        let owner = ThreadOwner {
            kind: F_OWNER_TID,
            pid: self.tid,
        };
        // SAFETY: FFI category 8. This command takes a pointer to the Linux
        // repr(C) two-int owner. File's borrowed descriptor stays live. The TID
        // is this !Send thread proof; SIGIO is blocked here before lease setup.
        if unsafe { libc::fcntl(file.as_raw_fd(), F_SETOWN_EX, std::ptr::from_ref(&owner)) } == -1 {
            return Err(unproven());
        }
        let lease = ReadLease::acquire(file, self)?;
        let mut bytes = Vec::new();
        (&lease.file)
            .take(u64::try_from(super::super::MAX_INPUT_BYTES).map_err(io)? + 1)
            .read_to_end(&mut bytes)
            .map_err(io)?;
        let completed = CompletedSource {
            lease,
            before,
            bytes,
        };
        completed.validate(directory, log)?;
        Ok(completed)
    }
}
/// Bytes are usable only while their !Send owner-bound lease remains alive.
pub(super) struct CompletedSource<'a> {
    lease: ReadLease<'a>,
    before: Metadata,
    bytes: Vec<u8>,
}
impl CompletedSource<'_> {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    pub fn validate(
        &self,
        directory: &files::Directory,
        log: &manifest::LogIdentity,
    ) -> Result<()> {
        directory.validate()?;
        let named = fs::symlink_metadata(directory.path.join(&log.name)).map_err(io)?;
        let current = self.lease.file.metadata().map_err(io)?;
        if !named.is_file()
            || current.nlink() != 1
            || files::stamp(&self.before) != files::stamp(&current)
            || files::stamp(&self.before) != files::stamp(&named)
            || self.bytes.len() > super::super::MAX_INPUT_BYTES
            || !self.lease.held()?
        {
            return Err(unproven());
        }
        Ok(())
    }
}
struct ReadLease<'a> {
    file: File,
    _owner: &'a CompletionThread,
    active: bool,
}
impl<'a> ReadLease<'a> {
    fn acquire(file: File, owner: &'a CompletionThread) -> Result<Self> {
        // SAFETY: FFI category 8. F_SETLEASE takes an integer lock kind, not a
        // pointer. File supplies a live read-only descriptor for the entire guard.
        if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLEASE, libc::F_RDLCK) } == -1 {
            return Err(CaptureError::new(
                CaptureStage::Finalize,
                if std::io::Error::last_os_error().raw_os_error() == Some(libc::EAGAIN) {
                    CaptureIssue::WriterOpen
                } else {
                    CaptureIssue::CompletionUnproven
                },
            ));
        }
        Ok(Self {
            file,
            _owner: owner,
            active: true,
        })
    }
    fn held(&self) -> Result<bool> {
        // SAFETY: FFI category 8. F_GETLEASE uses no output pointer and File
        // outlives this guard. A pending kernel break already returns F_UNLCK.
        let result = unsafe { libc::fcntl(self.file.as_raw_fd(), libc::F_GETLEASE) };
        if result == -1 {
            return Err(unproven());
        }
        Ok(result == libc::F_RDLCK)
    }
    fn unlock(&mut self) -> Result<()> {
        // SAFETY: FFI category 8. This integer-only operation unlocks only the
        // owned File's lease. Its owner borrow keeps the !Send thread proof live.
        if unsafe { libc::fcntl(self.file.as_raw_fd(), libc::F_SETLEASE, libc::F_UNLCK) } == -1 {
            return Err(unproven());
        }
        self.active = false;
        Ok(())
    }
}
impl Drop for ReadLease<'_> {
    fn drop(&mut self) {
        if self.active
            && let Err(error) = self.unlock()
        {
            tracing::error!("{error}");
        }
    }
}
fn unproven() -> CaptureError {
    CaptureError::new(CaptureStage::Finalize, CaptureIssue::CompletionUnproven)
}
