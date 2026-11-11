//! Linux namespace authority. Display strings never enter this module.
//!
//! Descriptors pin the objects being operated on; fresh walks reject replaced
//! roots/ancestors. EXCHANGE retains the actual displaced entry, including a
//! writer's validation-to-rename replacement. Locks coordinate ProtonBuddy
//! processes, not Steam or other writers; the lifecycle must establish quiescence
//! and persist its prepared snapshots and intent before calling `publish`.

use super::types::{
    AbsolutePathBytes, EntryAuthority, EntrySnapshot, FilesystemIdentity, InstallationIdentity,
    MAX_DLL_BYTES, OwnedDirectory, RelativePathBytes, Sha256Digest, UpscalingError,
};
use rustix::fs::{self, AtFlags, Dir, FileType, FlockOperation, Mode, OFlags, RenameFlags, Stat};
use rustix::io::Errno;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, UpscalingError>;
const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
const ENTRY: OFlags = OFlags::PATH.union(OFlags::NOFOLLOW).union(OFlags::CLOEXEC);

fn io(error: Errno) -> UpscalingError {
    UpscalingError::Io(error.into())
}

fn identity(stat: &Stat) -> FilesystemIdentity {
    FilesystemIdentity {
        device: stat.st_dev,
        inode: stat.st_ino,
    }
}

fn stat_identity(fd: &OwnedFd) -> Result<FilesystemIdentity> {
    Ok(identity(&fs::fstat(fd).map_err(io)?))
}

fn absolute(bytes: &[u8]) -> &Path {
    Path::new(OsStr::from_bytes(bytes))
}

fn walk_absolute(path: &AbsolutePathBytes) -> Result<(OwnedFd, Vec<FilesystemIdentity>)> {
    let mut fd = fs::open("/", DIRECTORY, Mode::empty()).map_err(io)?;
    let mut chain = vec![stat_identity(&fd)?];
    for name in path.as_bytes().split(|byte| *byte == b'/').skip(1) {
        fd = fs::openat(&fd, OsStr::from_bytes(name), DIRECTORY, Mode::empty())
            .map_err(|_| UpscalingError::UnsafePath)?;
        chain.push(stat_identity(&fd)?);
    }
    Ok((fd, chain))
}

fn unique_case(parent: &OwnedFd, selected: &OsStr) -> Result<()> {
    let directory = Dir::read_from(parent).map_err(io)?;
    for entry in directory {
        let entry = entry.map_err(io)?;
        let name = entry.file_name().to_bytes();
        if name.eq_ignore_ascii_case(selected.as_bytes()) && name != selected.as_bytes() {
            return Err(UpscalingError::Conflict);
        }
    }
    Ok(())
}

fn no_attributes(fd: &OwnedFd) -> Result<()> {
    let mut attributes = [0u8; 65536];
    if fs::flistxattr(fd, &mut attributes[..]).map_err(io)? != 0 {
        return Err(UpscalingError::UnsafePath);
    }
    Ok(())
}

fn supported_file(stat: &Stat, owner: u32, group: u32) -> Result<()> {
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_nlink != 1
        || stat.st_uid != owner
        || stat.st_gid != group
        || stat.st_mode & 0o7000 != 0
    {
        return Err(UpscalingError::UnsafePath);
    }
    Ok(())
}

fn supported_mode(mode: u32) -> Result<Mode> {
    if mode & !0o777 != 0 {
        return Err(UpscalingError::UnsafePath);
    }
    Ok(Mode::from_raw_mode(mode))
}

/// Whole-root links are resolved once. All subsequent opens are no-follow walks.
#[derive(Debug)]
pub struct AnchoredRoot {
    directory: OwnedFd,
    source: PathBuf,
    identity: InstallationIdentity,
    absolute_chain: Vec<FilesystemIdentity>,
    owner: u32,
    group: u32,
    required_lock: String,
}

impl AnchoredRoot {
    pub fn open(app_id: u32, root: &Path) -> Result<Self> {
        let resolved = std::fs::canonicalize(root)?;
        let resolved_root = AbsolutePathBytes::try_from(resolved.as_os_str().as_bytes().to_vec())?;
        let (directory, absolute_chain) = walk_absolute(&resolved_root)?;
        let stat = fs::fstat(&directory).map_err(io)?;
        if stat.st_mode & 0o022 != 0 {
            return Err(UpscalingError::UnsafePath);
        }
        let identity = InstallationIdentity {
            app_id,
            resolved_root,
            filesystem: identity(&stat),
        };
        let required_lock = installation_key(&identity);
        let anchor = Self {
            directory,
            source: root.to_path_buf(),
            identity,
            absolute_chain,
            owner: stat.st_uid,
            group: stat.st_gid,
            required_lock,
        };
        anchor.revalidate()?;
        Ok(anchor)
    }

    /// Selected configs use a path-stable lock, not the replaceable VDF inode.
    pub fn open_config(path: &AbsolutePathBytes) -> Result<(Self, RelativePathBytes)> {
        let resolved = resolved_config(path)?;
        let parent = resolved.parent().ok_or(UpscalingError::UnsafePath)?;
        let name = resolved.file_name().ok_or(UpscalingError::UnsafePath)?;
        let mut root = Self::open(0, parent)?;
        root.required_lock = config_key(&resolved);
        let relative = RelativePathBytes::try_from(name.as_bytes().to_vec())?;
        root.preflight(&relative)?;
        Ok((root, relative))
    }

    pub fn identity(&self) -> &InstallationIdentity {
        &self.identity
    }

    pub fn revalidate(&self) -> Result<()> {
        let resolved =
            std::fs::canonicalize(&self.source).map_err(|_| UpscalingError::StalePlan)?;
        if resolved.as_os_str().as_bytes() != self.identity.resolved_root.as_bytes() {
            return Err(UpscalingError::StalePlan);
        }
        let (fd, chain) =
            walk_absolute(&self.identity.resolved_root).map_err(|_| UpscalingError::StalePlan)?;
        if chain != self.absolute_chain || stat_identity(&fd)? != self.identity.filesystem {
            return Err(UpscalingError::StalePlan);
        }
        if fs::fstat(&fd).map_err(io)?.st_mode & 0o022 != 0 {
            return Err(UpscalingError::UnsafePath);
        }
        Ok(())
    }

    fn parent(
        &self,
        path: &RelativePathBytes,
    ) -> Result<(OwnedFd, Vec<FilesystemIdentity>, OsString)> {
        let mut names = path.as_bytes().split(|byte| *byte == b'/').peekable();
        let mut fd = fs::openat(&self.directory, ".", DIRECTORY, Mode::empty()).map_err(io)?;
        let mut chain = vec![stat_identity(&fd)?];
        while let Some(name) = names.next() {
            let name = OsStr::from_bytes(name);
            unique_case(&fd, name)?;
            if names.peek().is_none() {
                return Ok((fd, chain, name.to_os_string()));
            }
            fd = fs::openat(&fd, name, DIRECTORY, Mode::empty())
                .map_err(|_| UpscalingError::UnsafePath)?;
            let stat = fs::fstat(&fd).map_err(io)?;
            if stat.st_uid != self.owner || stat.st_mode & 0o022 != 0 {
                return Err(UpscalingError::UnsafePath);
            }
            chain.push(identity(&stat));
        }
        Err(UpscalingError::UnsafePath)
    }

    pub fn preflight(&self, path: &RelativePathBytes) -> Result<AnchoredEntry<'_>> {
        self.revalidate()?;
        let (parent, chain, name) = self.parent(path)?;
        let capture = self.capture(&parent, &name, path)?;
        let authority = EntryAuthority {
            relative_path: path.clone(),
            parent: stat_identity(&parent)?,
            entry: capture.identity.clone(),
        };
        let entry = AnchoredEntry {
            root: self,
            parent,
            chain,
            name,
            authority,
            before: capture,
        };
        entry.revalidate()?;
        Ok(entry)
    }

    fn regular(&self, parent: &OwnedFd, name: &OsStr) -> Result<CapturedEntry> {
        let fd = fs::openat(
            parent,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|_| UpscalingError::UnsafePath)?;
        let before = fs::fstat(&fd).map_err(io)?;
        supported_file(&before, self.owner, self.group)?;
        no_attributes(&fd)?;
        if before.st_size < 0
            || u64::try_from(before.st_size).map_err(|_| UpscalingError::Integrity)? > MAX_DLL_BYTES
        {
            return Err(UpscalingError::Integrity);
        }
        let mut file = File::from(fd);
        let mut bytes = Vec::new();
        Read::by_ref(&mut file)
            .take(MAX_DLL_BYTES + 1)
            .read_to_end(&mut bytes)?;
        let after = fs::fstat(&file).map_err(io)?;
        if u64::try_from(bytes.len()).map_err(|_| UpscalingError::Integrity)? > MAX_DLL_BYTES
            || before.st_size != after.st_size
            || before.st_mtime != after.st_mtime
            || before.st_mtime_nsec != after.st_mtime_nsec
            || before.st_ctime != after.st_ctime
            || before.st_ctime_nsec != after.st_ctime_nsec
            || before.st_mode != after.st_mode
            || before.st_nlink != after.st_nlink
        {
            return Err(UpscalingError::Conflict);
        }
        Ok(CapturedEntry {
            identity: Some(identity(&after)),
            snapshot: EntrySnapshot::RegularFile {
                object: Sha256Digest::of_bytes(&bytes),
                mode: after.st_mode & 0o777,
            },
            bytes,
        })
    }

    fn link_referent(&self, path: &RelativePathBytes, text: &[u8]) -> Result<(OwnedFd, OsString)> {
        let text_path = absolute(text);
        let mut parts: Vec<OsString> = if text_path.is_absolute() {
            Vec::new()
        } else {
            absolute(path.as_bytes())
                .parent()
                .ok_or(UpscalingError::UnsafePath)?
                .components()
                .map(|component| component.as_os_str().to_os_string())
                .collect()
        };
        let target = if text_path.is_absolute() {
            text_path
                .strip_prefix(absolute(self.identity.resolved_root.as_bytes()))
                .map_err(|_| UpscalingError::UnsafePath)?
        } else {
            text_path
        };
        let mut directory = if text_path.is_absolute() {
            fs::openat(&self.directory, ".", DIRECTORY, Mode::empty()).map_err(io)?
        } else {
            self.parent(path)?.0
        };
        // Walk raw components before cancellation: even hop/.. requires a safe,
        // existing directory. Keep the descriptor that has the kernel meaning.
        let mut names = target
            .as_os_str()
            .as_bytes()
            .split(|byte| *byte == b'/')
            .peekable();
        while let Some(name) = names.next() {
            match name {
                b"" | b"." => continue,
                b".." => {
                    parts.pop().ok_or(UpscalingError::UnsafePath)?;
                    directory = fs::openat(&directory, "..", DIRECTORY, Mode::empty())
                        .map_err(|_| UpscalingError::UnsafePath)?;
                }
                name => {
                    let name = OsStr::from_bytes(name);
                    unique_case(&directory, name)?;
                    parts.push(name.to_os_string());
                    if names.peek().is_none() {
                        let normalized: PathBuf = parts.iter().collect();
                        let relative = RelativePathBytes::try_from(
                            normalized.as_os_str().as_bytes().to_vec(),
                        )?;
                        let (rooted_parent, _, _) = self.parent(&relative)?;
                        if stat_identity(&directory)? != stat_identity(&rooted_parent)? {
                            return Err(UpscalingError::UnsafePath);
                        }
                        return Ok((directory, name.to_os_string()));
                    }
                    directory = fs::openat(&directory, name, DIRECTORY, Mode::empty())
                        .map_err(|_| UpscalingError::UnsafePath)?;
                }
            }
            let stat = fs::fstat(&directory).map_err(io)?;
            if stat.st_uid != self.owner || stat.st_mode & 0o022 != 0 {
                return Err(UpscalingError::UnsafePath);
            }
        }
        Err(UpscalingError::UnsafePath)
    }

    fn capture(
        &self,
        parent: &OwnedFd,
        name: &OsStr,
        path: &RelativePathBytes,
    ) -> Result<CapturedEntry> {
        let fd = match fs::openat(parent, name, ENTRY, Mode::empty()) {
            Ok(fd) => fd,
            Err(Errno::NOENT) => {
                return Ok(CapturedEntry {
                    identity: None,
                    snapshot: EntrySnapshot::Absent,
                    bytes: Vec::new(),
                });
            }
            Err(error) => return Err(io(error)),
        };
        let stat = fs::fstat(&fd).map_err(io)?;
        let capture = match FileType::from_raw_mode(stat.st_mode) {
            FileType::RegularFile => self.regular(parent, name)?,
            FileType::Symlink => {
                if stat.st_nlink != 1 || stat.st_uid != self.owner || stat.st_gid != self.group {
                    return Err(UpscalingError::UnsafePath);
                }
                // O_PATH pins the link itself; the empty readlinkat never follows its referent.
                let text = fs::readlinkat(&fd, "", Vec::new())
                    .map_err(io)?
                    .into_bytes();
                // Linux lacks flistxattr on O_PATH. The proc descriptor is an anchored
                // parent alias; llistxattr still refuses to follow the final link.
                let alias =
                    PathBuf::from(format!("/proc/self/fd/{}", parent.as_raw_fd())).join(name);
                let mut attributes = [0u8; 65536];
                if fs::llistxattr(&alias, &mut attributes[..]).map_err(io)? != 0 {
                    return Err(UpscalingError::UnsafePath);
                }
                let (referent_parent, referent_name) = self.link_referent(path, &text)?;
                let regular = self.regular(&referent_parent, &referent_name)?;
                let (referent_object, mode) = match regular.snapshot {
                    EntrySnapshot::RegularFile { object, mode } => (object, mode),
                    EntrySnapshot::Absent | EntrySnapshot::Symlink { .. } => {
                        return Err(UpscalingError::UnsafePath);
                    }
                };
                CapturedEntry {
                    identity: Some(identity(&stat)),
                    snapshot: EntrySnapshot::Symlink {
                        raw_link_text: text,
                        referent_object,
                        referent_identity: regular.identity.ok_or(UpscalingError::UnsafePath)?,
                        mode,
                    },
                    bytes: regular.bytes,
                }
            }
            _ => return Err(UpscalingError::UnsafePath),
        };
        let current = fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW).map_err(io)?;
        if capture.identity.as_ref() != Some(&identity(&stat))
            || identity(&current) != identity(&stat)
        {
            return Err(UpscalingError::Conflict);
        }
        Ok(capture)
    }

    /// A created directory is published from an operation-owned hidden name.
    pub fn create_directory(
        &self,
        path: &RelativePathBytes,
        operation: &Sha256Digest,
        index: usize,
        locks: &LockSet,
    ) -> Result<OwnedDirectory> {
        locks.require(&self.required_lock)?;
        let entry = self.preflight(path)?;
        if entry.before.snapshot != EntrySnapshot::Absent {
            return Err(UpscalingError::Conflict);
        }
        probe(&entry.parent, operation, index, |_| Ok(()))?;
        let name = transaction_name(operation, index, "directory");
        fs::mkdirat(&entry.parent, &name, Mode::from_raw_mode(0o700)).map_err(io)?;
        let fd = fs::openat(&entry.parent, &name, DIRECTORY, Mode::empty()).map_err(io)?;
        let owned = OwnedDirectory {
            relative_path: path.clone(),
            prior_absent: true,
            identity: stat_identity(&fd)?,
        };
        fs::fsync(&fd).map_err(io)?;
        entry.revalidate()?;
        locks.require(&self.required_lock)?;
        fs::renameat_with(
            &entry.parent,
            &name,
            &entry.parent,
            &entry.name,
            RenameFlags::NOREPLACE,
        )
        .map_err(|error| {
            if error == Errno::EXIST {
                UpscalingError::Conflict
            } else {
                io(error)
            }
        })?;
        fs::fsync(&entry.parent).map_err(io)?;
        self.revalidate()?;
        if identity(&fs::statat(&entry.parent, &entry.name, AtFlags::SYMLINK_NOFOLLOW).map_err(io)?)
            != owned.identity
        {
            return Err(UpscalingError::Conflict);
        }
        Ok(owned)
    }

    /// Move an empty owned directory into predictable escrow before deleting.
    /// A foreign displacement is retained there and reported, never removed.
    pub fn remove_directory(
        &self,
        owned: &OwnedDirectory,
        operation: &Sha256Digest,
        index: usize,
        locks: &LockSet,
    ) -> Result<()> {
        locks.require(&self.required_lock)?;
        self.revalidate()?;
        if !owned.prior_absent {
            return Err(UpscalingError::Conflict);
        }
        let (parent, _, name) = self.parent(&owned.relative_path)?;
        let fd = fs::openat(&parent, &name, DIRECTORY, Mode::empty()).map_err(io)?;
        if stat_identity(&fd)? != owned.identity || !directory_empty(&fd)? {
            return Err(UpscalingError::Conflict);
        }
        let escrow = transaction_name(operation, index, "directory-escrow");
        fs::renameat_with(&parent, &name, &parent, &escrow, RenameFlags::NOREPLACE).map_err(io)?;
        let displaced = fs::openat(&parent, &escrow, DIRECTORY, Mode::empty()).map_err(io)?;
        if stat_identity(&displaced)? != owned.identity || !directory_empty(&displaced)? {
            return Err(UpscalingError::Conflict);
        }
        fs::unlinkat(&parent, &escrow, AtFlags::REMOVEDIR).map_err(io)?;
        fs::fsync(&parent).map_err(io)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedEntry {
    pub identity: Option<FilesystemIdentity>,
    pub snapshot: EntrySnapshot,
    /// Regular bytes, or the supported link's referent bytes, for task-6 snapshots.
    pub bytes: Vec<u8>,
}

#[derive(Debug)]
pub struct AnchoredEntry<'root> {
    root: &'root AnchoredRoot,
    parent: OwnedFd,
    chain: Vec<FilesystemIdentity>,
    name: OsString,
    authority: EntryAuthority,
    before: CapturedEntry,
}

#[derive(Debug)]
pub struct StagedEntry {
    name: OsString,
    path: AbsolutePathBytes,
    target: EntryAuthority,
    before: EntrySnapshot,
    identity: FilesystemIdentity,
    snapshot: EntrySnapshot,
}

impl StagedEntry {
    pub fn path(&self) -> &AbsolutePathBytes {
        &self.path
    }
    pub fn identity(&self) -> &FilesystemIdentity {
        &self.identity
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicationStatus {
    Verified,
    ConflictRetained,
    RecoveryNeeded,
}

#[derive(Debug)]
pub struct PublicationReceipt {
    pub status: PublicationStatus,
    pub staging_path: AbsolutePathBytes,
    pub published_identity: Option<FilesystemIdentity>,
    pub displaced_identity: Option<FilesystemIdentity>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicationBoundary {
    BeforeRevalidation,
    BeforeRename,
    AfterRename,
}

impl AnchoredEntry<'_> {
    pub fn authority(&self) -> &EntryAuthority {
        &self.authority
    }
    pub fn before(&self) -> &CapturedEntry {
        &self.before
    }

    pub fn revalidate(&self) -> Result<()> {
        self.root.revalidate()?;
        let (_, chain, _) = self.root.parent(&self.authority.relative_path)?;
        if chain != self.chain {
            return Err(UpscalingError::StalePlan);
        }
        let current = self
            .root
            .capture(&self.parent, &self.name, &self.authority.relative_path)?;
        if current != self.before {
            return Err(UpscalingError::Conflict);
        }
        Ok(())
    }

    /// Same-filesystem, create-new staging. The caller journals this path/identity
    /// before publication. Nothing is automatically deleted on errors or Drop.
    pub fn stage(
        &self,
        operation: &Sha256Digest,
        index: usize,
        snapshot: &EntrySnapshot,
        bytes: &[u8],
        locks: &LockSet,
    ) -> Result<StagedEntry> {
        locks.require(&self.root.required_lock)?;
        self.revalidate()?;
        probe(&self.parent, operation, index, |_| Ok(()))?;
        let name = transaction_name(operation, index, "stage");
        let fd = match snapshot {
            EntrySnapshot::RegularFile { object, mode } => {
                let mode = supported_mode(*mode)?;
                if Sha256Digest::of_bytes(bytes) != *object {
                    return Err(UpscalingError::Integrity);
                }
                let fd = fs::openat(
                    &self.parent,
                    &name,
                    OFlags::WRONLY
                        | OFlags::CREATE
                        | OFlags::EXCL
                        | OFlags::NOFOLLOW
                        | OFlags::CLOEXEC,
                    Mode::from_raw_mode(0o600),
                )
                .map_err(io)?;
                let mut file = File::from(fd);
                file.write_all(bytes)?;
                fs::fchmod(&file, mode).map_err(io)?;
                file.sync_all()?;
                fs::openat(&self.parent, &name, ENTRY, Mode::empty()).map_err(io)?
            }
            EntrySnapshot::Symlink {
                raw_link_text,
                referent_object,
                referent_identity,
                mode,
            } => {
                supported_mode(*mode)?;
                let (parent, referent) = self
                    .root
                    .link_referent(&self.authority.relative_path, raw_link_text)?;
                let current = self.root.regular(&parent, &referent)?;
                if current.identity.as_ref() != Some(referent_identity)
                    || current.snapshot
                        != (EntrySnapshot::RegularFile {
                            object: referent_object.clone(),
                            mode: *mode,
                        })
                {
                    return Err(UpscalingError::Conflict);
                }
                fs::symlinkat(OsStr::from_bytes(raw_link_text), &self.parent, &name).map_err(io)?;
                fs::openat(&self.parent, &name, ENTRY, Mode::empty()).map_err(io)?
            }
            EntrySnapshot::Absent => return Err(UpscalingError::InvalidResource),
        };
        let stage = StagedEntry {
            path: self.hidden_path(&name)?,
            name,
            target: self.authority.clone(),
            before: self.before.snapshot.clone(),
            identity: stat_identity(&fd)?,
            snapshot: snapshot.clone(),
        };
        let captured =
            self.root
                .capture(&self.parent, &stage.name, &self.authority.relative_path)?;
        if captured.identity.as_ref() != Some(&stage.identity)
            || captured.snapshot != stage.snapshot
        {
            return Err(UpscalingError::Integrity);
        }
        fs::fsync(&self.parent).map_err(io)?;
        Ok(stage)
    }

    fn hidden_path(&self, name: &OsStr) -> Result<AbsolutePathBytes> {
        let relative = absolute(self.authority.relative_path.as_bytes());
        let path = absolute(self.root.identity.resolved_root.as_bytes())
            .join(relative.parent().ok_or(UpscalingError::UnsafePath)?)
            .join(name);
        AbsolutePathBytes::try_from(path.as_os_str().as_bytes().to_vec())
    }

    pub fn publish(&self, stage: &StagedEntry, locks: &LockSet) -> Result<PublicationReceipt> {
        self.publish_inner(stage, locks, |_| {})
    }

    #[cfg(test)]
    pub fn publish_observed(
        &self,
        stage: &StagedEntry,
        locks: &LockSet,
        observe: impl Fn(PublicationBoundary),
    ) -> Result<PublicationReceipt> {
        self.publish_inner(stage, locks, observe)
    }

    #[cfg(test)]
    pub fn probe_refusal(
        &self,
        operation: &Sha256Digest,
        index: usize,
        flags: RenameFlags,
    ) -> Result<()> {
        probe(&self.parent, operation, index, |primitive| {
            if matches!(
                (primitive, flags),
                (ProbePrimitive::Exchange, RenameFlags::EXCHANGE)
                    | (ProbePrimitive::NoReplace, RenameFlags::NOREPLACE)
            ) {
                Err(io(Errno::OPNOTSUPP))
            } else {
                Ok(())
            }
        })
    }

    #[cfg(test)]
    pub fn metadata_refusal(&self, operation: &Sha256Digest, index: usize) -> Result<()> {
        probe(&self.parent, operation, index, |primitive| {
            if primitive == ProbePrimitive::Metadata {
                Err(io(Errno::OPNOTSUPP))
            } else {
                Ok(())
            }
        })
    }

    fn publish_inner(
        &self,
        stage: &StagedEntry,
        locks: &LockSet,
        observe: impl Fn(PublicationBoundary),
    ) -> Result<PublicationReceipt> {
        observe(PublicationBoundary::BeforeRevalidation);
        locks.require(&self.root.required_lock)?;
        self.revalidate()?;
        if stage.target != self.authority || stage.path != self.hidden_path(&stage.name)? {
            return Err(UpscalingError::UnsafePath);
        }
        if stage.before != self.before.snapshot {
            return Err(UpscalingError::Conflict);
        }
        let current =
            self.root
                .capture(&self.parent, &stage.name, &self.authority.relative_path)?;
        if current.identity.as_ref() != Some(&stage.identity) || current.snapshot != stage.snapshot
        {
            return Err(UpscalingError::Conflict);
        }
        let flags = match self.before.snapshot {
            EntrySnapshot::Absent => RenameFlags::NOREPLACE,
            EntrySnapshot::RegularFile { .. } | EntrySnapshot::Symlink { .. } => {
                RenameFlags::EXCHANGE
            }
        };
        observe(PublicationBoundary::BeforeRename);
        // Recheck namespace membership independently of target ownership. A target
        // racing this boundary must be retained by EXCHANGE, not silently restored.
        self.root.revalidate()?;
        let (_, chain, _) = self.root.parent(&self.authority.relative_path)?;
        if chain != self.chain {
            return Err(UpscalingError::StalePlan);
        }
        locks.require(&self.root.required_lock)?;
        fs::renameat_with(&self.parent, &stage.name, &self.parent, &self.name, flags).map_err(
            |error| match error {
                Errno::EXIST | Errno::NOENT => UpscalingError::Conflict,
                error => io(error),
            },
        )?;
        observe(PublicationBoundary::AfterRename);
        let (published, publication_unknown) =
            match fs::statat(&self.parent, &self.name, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat) => (Some(identity(&stat)), false),
                Err(_) => (None, true),
            };
        let (displaced, displacement_unknown) =
            match fs::statat(&self.parent, &stage.name, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat) => (Some(identity(&stat)), false),
                Err(Errno::NOENT) => (None, false),
                Err(_) => (None, true),
            };
        let mut receipt = PublicationReceipt {
            status: PublicationStatus::ConflictRetained,
            staging_path: stage.path.clone(),
            published_identity: published,
            displaced_identity: displaced,
        };
        let live = self
            .root
            .capture(&self.parent, &self.name, &self.authority.relative_path);
        let displaced_matches = match self.before.snapshot {
            EntrySnapshot::Absent => receipt.displaced_identity.is_none(),
            EntrySnapshot::RegularFile { .. } | EntrySnapshot::Symlink { .. } => self
                .root
                .capture(&self.parent, &stage.name, &self.authority.relative_path)
                .is_ok_and(|capture| capture == self.before),
        };
        let namespace_matches = self.root.revalidate().is_ok()
            && self
                .root
                .parent(&self.authority.relative_path)
                .is_ok_and(|(_, chain, _)| chain == self.chain)
            && locks.require(&self.root.required_lock).is_ok();
        if namespace_matches
            && displaced_matches
            && live.is_ok_and(|capture| {
                capture.identity.as_ref() == Some(&stage.identity)
                    && capture.snapshot == stage.snapshot
            })
        {
            receipt.status = PublicationStatus::Verified;
        }
        if publication_unknown || displacement_unknown || fs::fsync(&self.parent).is_err() {
            receipt.status = PublicationStatus::RecoveryNeeded;
        }
        Ok(receipt)
    }

    /// Only for an unpublished candidate; never use to delete displaced escrow.
    pub fn discard_stage(&self, stage: &StagedEntry, locks: &LockSet) -> Result<()> {
        locks.require(&self.root.required_lock)?;
        self.revalidate()?;
        if stage.target != self.authority || stage.path != self.hidden_path(&stage.name)? {
            return Err(UpscalingError::UnsafePath);
        }
        if stage.before != self.before.snapshot {
            return Err(UpscalingError::Conflict);
        }
        let current =
            self.root
                .capture(&self.parent, &stage.name, &self.authority.relative_path)?;
        if current.identity.as_ref() != Some(&stage.identity) || current.snapshot != stage.snapshot
        {
            return Err(UpscalingError::Conflict);
        }
        fs::unlinkat(&self.parent, &stage.name, AtFlags::empty()).map_err(io)?;
        fs::fsync(&self.parent).map_err(io)
    }
}

fn transaction_name(operation: &Sha256Digest, index: usize, suffix: &str) -> OsString {
    OsString::from(format!(
        ".protonbuddy-{}-{index}.{suffix}",
        operation.as_str()
    ))
}

fn directory_empty(fd: &OwnedFd) -> Result<bool> {
    for entry in Dir::read_from(fd).map_err(io)? {
        let entry = entry.map_err(io)?;
        if !matches!(entry.file_name().to_bytes(), b"." | b"..") {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Probe both flags on transaction-owned scratch entries, never on game entries.
/// Fault injection exists only at the integration-test compile boundary.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProbePrimitive {
    Metadata,
    Exchange,
    NoReplace,
}

fn probe(
    parent: &OwnedFd,
    operation: &Sha256Digest,
    index: usize,
    check: impl Fn(ProbePrimitive) -> Result<()>,
) -> Result<()> {
    let name = transaction_name(operation, index, "probe");
    fs::mkdirat(parent, &name, Mode::from_raw_mode(0o700)).map_err(io)?;
    let fd = fs::openat(parent, &name, DIRECTORY, Mode::empty()).map_err(io)?;
    let owned = stat_identity(&fd)?;
    let mut children = Vec::new();
    let result = (|| {
        let a = fs::openat(
            &fd,
            "a",
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW,
            Mode::from_raw_mode(0o600),
        )
        .map_err(io)?;
        children.push(stat_identity(&a)?);
        let b = fs::openat(
            &fd,
            "b",
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW,
            Mode::from_raw_mode(0o600),
        )
        .map_err(io)?;
        children.push(stat_identity(&b)?);
        let a_id = stat_identity(&a)?;
        let b_id = stat_identity(&b)?;
        check(ProbePrimitive::Metadata)?;
        no_attributes(&fd)?;
        no_attributes(&a)?;
        no_attributes(&b)?;
        fs::fchmod(&a, Mode::from_raw_mode(0o600)).map_err(io)?;
        fs::fchmod(&fd, Mode::from_raw_mode(0o700)).map_err(io)?;
        if fs::fstat(&a).map_err(io)?.st_mode & 0o777 != 0o600
            || fs::fstat(&fd).map_err(io)?.st_mode & 0o777 != 0o700
        {
            return Err(UpscalingError::Integrity);
        }
        fs::fsync(&a).map_err(io)?;
        fs::fsync(&b).map_err(io)?;
        check(ProbePrimitive::Exchange)?;
        fs::renameat_with(&fd, "a", &fd, "b", RenameFlags::EXCHANGE).map_err(io)?;
        if identity(&fs::statat(&fd, "a", AtFlags::SYMLINK_NOFOLLOW).map_err(io)?) != b_id
            || identity(&fs::statat(&fd, "b", AtFlags::SYMLINK_NOFOLLOW).map_err(io)?) != a_id
        {
            return Err(UpscalingError::Integrity);
        }
        check(ProbePrimitive::NoReplace)?;
        match fs::renameat_with(&fd, "a", &fd, "b", RenameFlags::NOREPLACE) {
            Err(Errno::EXIST) => {}
            Ok(()) => return Err(UpscalingError::Integrity),
            Err(error) => return Err(io(error)),
        }
        fs::renameat_with(&fd, "a", &fd, "c", RenameFlags::NOREPLACE).map_err(io)?;
        if identity(&fs::statat(&fd, "c", AtFlags::SYMLINK_NOFOLLOW).map_err(io)?) != b_id {
            return Err(UpscalingError::Integrity);
        }
        fs::fsync(&fd).map_err(io)
    })();
    // No external names can enter this private probe directory through our API.
    let cleanup = (|| {
        for entry in Dir::read_from(&fd).map_err(io)? {
            let entry = entry.map_err(io)?;
            if matches!(entry.file_name().to_bytes(), b"a" | b"b" | b"c") {
                let stat =
                    fs::statat(&fd, entry.file_name(), AtFlags::SYMLINK_NOFOLLOW).map_err(io)?;
                if !children.contains(&identity(&stat)) || stat.st_size != 0 || stat.st_nlink != 1 {
                    return Err(UpscalingError::Conflict);
                }
                fs::unlinkat(&fd, entry.file_name(), AtFlags::empty()).map_err(io)?;
            } else if !matches!(entry.file_name().to_bytes(), b"." | b"..") {
                return Err(UpscalingError::Conflict);
            }
        }
        if identity(&fs::statat(parent, &name, AtFlags::SYMLINK_NOFOLLOW).map_err(io)?) != owned {
            return Err(UpscalingError::Conflict);
        }
        fs::unlinkat(parent, &name, AtFlags::REMOVEDIR).map_err(io)?;
        fs::fsync(parent).map_err(io)
    })();
    cleanup?;
    result
}

fn installation_key(installation: &InstallationIdentity) -> String {
    format!("installation-{}", installation.id().as_str())
}

fn config_key(path: &Path) -> String {
    format!(
        "config-{}",
        Sha256Digest::of_bytes(path.as_os_str().as_bytes()).as_str()
    )
}

fn resolved_config(path: &AbsolutePathBytes) -> Result<PathBuf> {
    let path = absolute(path.as_bytes());
    let parent = std::fs::canonicalize(path.parent().ok_or(UpscalingError::UnsafePath)?)?;
    let resolved = parent.join(path.file_name().ok_or(UpscalingError::UnsafePath)?);
    // Parsing rejects NUL/traversal before any descriptor walk.
    AbsolutePathBytes::try_from(resolved.as_os_str().as_bytes().to_vec())?;
    Ok(resolved)
}

/// Persistent lock files are never unlinked on release. Config lock keys survive
/// VDF exchanges and are shared by different installations using that account.
#[derive(Debug)]
pub struct LockSet {
    directory: OwnedFd,
    root: AbsolutePathBytes,
    chain: Vec<FilesystemIdentity>,
    keys: Vec<String>,
    files: Vec<OwnedFd>,
    identities: Vec<FilesystemIdentity>,
}

impl LockSet {
    /// Nonblocking all-or-nothing acquisition, sorted independently of caller order.
    /// The durable lock directory must already exist and be private.
    pub fn try_acquire(
        lock_root: &Path,
        installation: &InstallationIdentity,
        configs: &[AbsolutePathBytes],
    ) -> Result<Self> {
        let resolved = std::fs::canonicalize(lock_root)?;
        let root = AbsolutePathBytes::try_from(resolved.as_os_str().as_bytes().to_vec())?;
        let (directory, chain) = walk_absolute(&root)?;
        let stat = fs::fstat(&directory).map_err(io)?;
        if stat.st_mode & 0o777 != 0o700 {
            return Err(UpscalingError::UnsafePath);
        }
        let mut keys = vec![installation_key(installation)];
        for config in configs {
            keys.push(config_key(&resolved_config(config)?));
        }
        keys.sort_unstable();
        keys.dedup();
        let mut locks = Self {
            directory,
            root,
            chain,
            keys,
            files: Vec::new(),
            identities: Vec::new(),
        };
        for key in &locks.keys {
            let fd = fs::openat(
                &locks.directory,
                key.as_str(),
                OFlags::RDWR
                    | OFlags::CREATE
                    | OFlags::NOFOLLOW
                    | OFlags::NONBLOCK
                    | OFlags::CLOEXEC,
                Mode::from_raw_mode(0o600),
            )
            .map_err(io)?;
            let file_stat = fs::fstat(&fd).map_err(io)?;
            supported_file(&file_stat, stat.st_uid, stat.st_gid)?;
            if file_stat.st_mode & 0o777 != 0o600 {
                return Err(UpscalingError::UnsafePath);
            }
            no_attributes(&fd)?;
            fs::flock(&fd, FlockOperation::NonBlockingLockExclusive).map_err(|error| {
                if error == Errno::WOULDBLOCK {
                    UpscalingError::Conflict
                } else {
                    io(error)
                }
            })?;
            locks.identities.push(identity(&file_stat));
            locks.files.push(fd);
        }
        locks.revalidate()?;
        Ok(locks)
    }

    pub fn keys(&self) -> &[String] {
        &self.keys
    }

    pub fn revalidate(&self) -> Result<()> {
        let (_, chain) = walk_absolute(&self.root).map_err(|_| UpscalingError::Conflict)?;
        if chain != self.chain {
            return Err(UpscalingError::Conflict);
        }
        let directory_stat = fs::fstat(&self.directory).map_err(io)?;
        if directory_stat.st_mode & 0o777 != 0o700 {
            return Err(UpscalingError::UnsafePath);
        }
        for ((key, expected), fd) in self.keys.iter().zip(&self.identities).zip(&self.files) {
            let stat =
                fs::statat(&self.directory, key.as_str(), AtFlags::SYMLINK_NOFOLLOW).map_err(io)?;
            if identity(&stat) != *expected || stat_identity(fd)? != *expected || stat.st_nlink != 1
            {
                return Err(UpscalingError::Conflict);
            }
            let held_stat = fs::fstat(fd).map_err(io)?;
            supported_file(&held_stat, directory_stat.st_uid, directory_stat.st_gid)?;
            if held_stat.st_mode & 0o777 != 0o600 {
                return Err(UpscalingError::UnsafePath);
            }
            no_attributes(fd)?;
        }
        Ok(())
    }

    fn require(&self, key: &str) -> Result<()> {
        if !self.keys.iter().any(|held| held == key) {
            return Err(UpscalingError::MissingMutationAuthority);
        }
        self.revalidate()
    }
}
