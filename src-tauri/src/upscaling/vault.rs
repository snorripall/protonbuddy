//! Immutable game-byte objects and local typed journals. This module never writes
//! a game or a Steam config. The lifecycle owns namespace changes and reconciliation.
//! Keep the installation handle (and its lock) through preparation/publication.

use super::paths::AnchoredRoot;
use super::types;
use super::types::{
    AbsolutePathBytes, EntrySnapshot, FilesystemIdentity, InstallationIdentity,
    InstallationManifest, JournalState, MAX_ARCHIVE_ENTRIES, MAX_DLL_BYTES, OperationRecord,
    OriginalGeneration, PublicationRecord, RelativePathBytes, Sha256Digest, StorageLayout,
    TransactionResource, UpscalingError,
};
use rustix::fs::{
    self as linux, AtFlags, FileType, FlockOperation, Mode, OFlags, RenameFlags, Stat,
};
use rustix::io::Errno;
use serde::{Serialize, de::DeserializeOwned};
use std::ffi::OsStr;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

type Result<T> = std::result::Result<T, UpscalingError>;
const MAX_RECORD_BYTES: u64 = 16 * 1024 * 1024;
const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
const READ: OFlags = OFlags::RDONLY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);
const CREATE: OFlags = OFlags::RDWR
    .union(OFlags::CREATE)
    .union(OFlags::EXCL)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

fn io(error: Errno) -> UpscalingError {
    UpscalingError::Io(error.into())
}

fn identity(stat: &Stat) -> FilesystemIdentity {
    FilesystemIdentity {
        device: stat.st_dev,
        inode: stat.st_ino,
    }
}

fn path(bytes: &[u8]) -> &Path {
    Path::new(OsStr::from_bytes(bytes))
}

fn no_attributes(fd: &OwnedFd) -> Result<()> {
    if linux::flistxattr(fd, &mut [0u8; 65536][..]).map_err(io)? != 0 {
        return Err(UpscalingError::UnsafePath);
    }
    Ok(())
}

fn private_file(fd: &OwnedFd, owner: u32) -> Result<Stat> {
    let stat = linux::fstat(fd).map_err(io)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_nlink != 1
        || stat.st_uid != owner
        || stat.st_mode & 0o7777 != 0o600
    {
        return Err(UpscalingError::UnsafePath);
    }
    no_attributes(fd)?;
    Ok(stat)
}

fn private_directory(fd: &OwnedFd, owner: u32) -> Result<()> {
    let stat = linux::fstat(fd).map_err(io)?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory
        || stat.st_uid != owner
        || stat.st_mode & 0o7777 != 0o700
    {
        return Err(UpscalingError::UnsafePath);
    }
    no_attributes(fd)
}

fn walk(absolute: &AbsolutePathBytes) -> Result<(OwnedFd, Vec<FilesystemIdentity>)> {
    let mut fd = linux::open("/", DIRECTORY, Mode::empty()).map_err(io)?;
    let mut chain = vec![identity(&linux::fstat(&fd).map_err(io)?)];
    for name in absolute.as_bytes().split(|b| *b == b'/').skip(1) {
        fd = linux::openat(&fd, OsStr::from_bytes(name), DIRECTORY, Mode::empty())
            .map_err(|_| UpscalingError::UnsafePath)?;
        let stat = linux::fstat(&fd).map_err(io)?;
        // Sticky shared ancestors such as /tmp are legitimate; managed
        // directories below the explicit context must still be private.
        if stat.st_mode & 0o022 != 0 && stat.st_mode & 0o1000 == 0 {
            return Err(UpscalingError::UnsafePath);
        }
        chain.push(identity(&stat));
    }
    Ok((fd, chain))
}

#[derive(Debug)]
struct Directory {
    path: AbsolutePathBytes,
    fd: OwnedFd,
    chain: Vec<FilesystemIdentity>,
    owner: u32,
    #[cfg(test)]
    failure: std::cell::Cell<Option<DurableBoundary>>,
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DurableBoundary {
    Write,
    FileSync,
    Rename,
    DirectorySync,
}

fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(value).map_err(|_| UpscalingError::InvalidInput)?;
    if u64::try_from(bytes.len()).map_err(|_| UpscalingError::Integrity)? > MAX_RECORD_BYTES {
        return Err(UpscalingError::InvalidInput);
    }
    Ok(bytes)
}

fn snapshot_object(snapshot: &EntrySnapshot) -> Result<Option<&Sha256Digest>> {
    let (object, mode) = match snapshot {
        EntrySnapshot::Absent => return Ok(None),
        EntrySnapshot::RegularFile { object, mode } => (object, mode),
        EntrySnapshot::Symlink {
            raw_link_text,
            referent_object,
            mode,
            ..
        } => {
            if raw_link_text.is_empty() || raw_link_text.len() > 4096 || raw_link_text.contains(&0)
            {
                return Err(UpscalingError::UnsafePath);
            }
            (referent_object, mode)
        }
    };
    if mode & !0o777 != 0 {
        return Err(UpscalingError::UnsafePath);
    }
    Ok(Some(object))
}

/// Explicit context inputs, never process-global XDG changes or cwd fallback.
#[derive(Debug)]
pub struct Vault {
    layout: StorageLayout,
    application: Directory,
    cache_application: Directory,
    data: Directory,
    objects: Directory,
    installations: Directory,
    cache: Directory,
}

impl Vault {
    /// Opens private stores under existing, explicit absolute data/cache homes.
    /// Refuses unsafe existing entries instead of repairing their permissions.
    pub fn open(data_home: Option<&Path>, cache_home: Option<&Path>) -> Result<Self> {
        let layout = StorageLayout::resolve(data_home, cache_home)?;
        let owner = std::fs::metadata("/proc/self")?.uid();
        let data_home = data_home.ok_or(UpscalingError::DataDirectoryUnavailable)?;
        let cache_home = cache_home.ok_or(UpscalingError::DataDirectoryUnavailable)?;
        // Homes need not be private, but newly created application stores are.
        let data_parent = Directory::home(data_home, owner)?;
        let cache_parent = Directory::home(cache_home, owner)?;
        let application = create_application(&data_parent)?;
        let cache_application = create_application(&cache_parent)?;
        let data = application.child("upscaling")?;
        let cache = cache_application.child("upscaling")?;
        let objects = data.child("objects")?;
        let installations = data.child("installations")?;
        cache.child("downloads")?;
        Ok(Self {
            layout,
            application,
            cache_application,
            data,
            objects,
            installations,
            cache,
        })
    }

    pub fn layout(&self) -> &StorageLayout {
        &self.layout
    }

    fn revalidate(&self) -> Result<()> {
        self.application.revalidate()?;
        self.cache_application.revalidate()?;
        self.data.revalidate()?;
        self.objects.revalidate()?;
        self.installations.revalidate()?;
        self.cache.revalidate()
    }

    /// Capture only an anchored game entry, not a shared VDF/launch field.
    pub fn capture(
        &self,
        root: &AnchoredRoot,
        relative: &RelativePathBytes,
    ) -> Result<EntrySnapshot> {
        // open_config anchors have app_id 0. They never enter game-byte storage.
        if root.identity().app_id == 0 {
            return Err(UpscalingError::InvalidResource);
        }
        let entry = root.preflight(relative)?;
        entry.revalidate()?;
        let capture = entry.before();
        if let Some(digest) = snapshot_object(&capture.snapshot)?
            && self.store_object(&capture.bytes)? != *digest
        {
            return Err(UpscalingError::Integrity);
        }
        entry.revalidate()?;
        Ok(capture.snapshot.clone())
    }
}

/// RAII lock and compare-before-write journal/manifest authority. No mutable
/// generic record API: original generations can only be added explicitly.
#[derive(Debug)]
pub struct InstallationVault<'a> {
    vault: &'a Vault,
    installation: InstallationIdentity,
    directory: Directory,
    operations: Directory,
    lock: OwnedFd,
    lock_identity: FilesystemIdentity,
}

use directory::create_application;

mod directory;
#[cfg(test)]
mod durable_failure_tests;
mod export;
mod generations;
mod installation;
mod journal;
mod objects;
mod publication;
#[cfg(test)]
mod test_support;
mod validation;
