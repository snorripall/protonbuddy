//! Private, descriptor-relative storage for this single-component journal.
use super::*;
use rustix::fs::{self, Dir, Mode, OFlags};
use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;

#[derive(Debug)]
pub(super) struct Store {
    pub path: PathBuf,
    file: File,
    chain: Vec<FilesystemIdentity>,
}

fn io(error: rustix::io::Errno) -> UpscalingError {
    UpscalingError::Io(error.into())
}

fn identity(file: &File) -> Result<FilesystemIdentity> {
    let metadata = file.metadata()?;
    Ok(FilesystemIdentity {
        device: metadata.dev(),
        inode: metadata.ino(),
    })
}

fn walk(path: &Path, create: bool) -> Result<(File, Vec<FilesystemIdentity>)> {
    AbsolutePathBytes::try_from(path.as_os_str().as_bytes().to_vec())?;
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mut file = File::from(fs::open("/", flags, Mode::empty()).map_err(io)?);
    let mut chain = vec![identity(&file)?];
    for name in path.as_os_str().as_bytes().split(|b| *b == b'/').skip(1) {
        let name = OsStr::from_bytes(name);
        if create {
            match fs::mkdirat(&file, name, Mode::from_raw_mode(0o700)) {
                Ok(()) => file.sync_all()?,
                Err(rustix::io::Errno::EXIST) => {}
                Err(error) => return Err(io(error)),
            }
        }
        file = File::from(
            fs::openat(&file, name, flags, Mode::empty())
                .map_err(|_| UpscalingError::UnsafePath)?,
        );
        chain.push(identity(&file)?);
    }
    if file.metadata()?.mode() & 0o7777 != 0o700 {
        return Err(UpscalingError::UnsafePath);
    }
    Ok((file, chain))
}

impl Store {
    pub fn open(path: &Path, create: bool) -> Result<Self> {
        let (file, chain) = walk(path, create)?;
        Ok(Self {
            path: path.to_path_buf(),
            file,
            chain,
        })
    }

    pub fn revalidate(&self) -> Result<()> {
        let (_, chain) = walk(&self.path, false)?;
        if chain != self.chain
            || identity(&self.file)? != *self.chain.last().ok_or(UpscalingError::Integrity)?
        {
            return Err(UpscalingError::Conflict);
        }
        Ok(())
    }

    pub fn child(&self, name: &str, create: bool) -> Result<Option<Self>> {
        RelativePathBytes::try_from(name.as_bytes().to_vec())?;
        if name.contains('/') {
            return Err(UpscalingError::UnsafePath);
        }
        self.revalidate()?;
        if !create && !self.names()?.iter().any(|entry| entry == name) {
            return Ok(None);
        }
        let child = Self::open(&self.path.join(name), create)?;
        if !child.chain.starts_with(&self.chain) {
            return Err(UpscalingError::Conflict);
        }
        self.revalidate()?;
        Ok(Some(child))
    }

    pub fn required_child(&self, name: &str) -> Result<Self> {
        self.child(name, true)?.ok_or(UpscalingError::Integrity)
    }

    pub fn names(&self) -> Result<Vec<String>> {
        self.revalidate()?;
        let mut names = Vec::new();
        for entry in Dir::read_from(&self.file).map_err(io)? {
            let entry = entry.map_err(io)?;
            let bytes = entry.file_name().to_bytes();
            if bytes != b"." && bytes != b".." {
                names.push(
                    std::str::from_utf8(bytes)
                        .map_err(|_| UpscalingError::Integrity)?
                        .to_owned(),
                );
            }
        }
        self.revalidate()?;
        Ok(names)
    }

    fn payload(&self, name: &str, create: bool) -> Result<Option<File>> {
        RelativePathBytes::try_from(name.as_bytes().to_vec())?;
        if name.contains('/') {
            return Err(UpscalingError::UnsafePath);
        }
        self.revalidate()?;
        let flags = OFlags::NOFOLLOW
            | OFlags::NONBLOCK
            | OFlags::CLOEXEC
            | if create {
                OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL
            } else {
                OFlags::RDONLY
            };
        let file = match fs::openat(&self.file, name, flags, Mode::from_raw_mode(0o600)) {
            Ok(fd) => File::from(fd),
            Err(rustix::io::Errno::NOENT) if !create => return Ok(None),
            Err(error) => return Err(io(error)),
        };
        let metadata = file.metadata()?;
        let owner = self.file.metadata()?;
        let mut attributes = [0u8; 65536];
        if !metadata.is_file()
            || metadata.nlink() != 1
            || metadata.mode() & 0o7777 != 0o600
            || metadata.uid() != owner.uid()
            || metadata.gid() != owner.gid()
            || fs::flistxattr(&file, &mut attributes[..]).map_err(io)? != 0
        {
            return Err(UpscalingError::UnsafePath);
        }
        Ok(Some(file))
    }

    pub fn read(&self, name: &str, limit: u64) -> Result<Option<Vec<u8>>> {
        let Some(mut file) = self.payload(name, false)? else {
            return Ok(None);
        };
        let before = file.metadata()?;
        if before.len() > limit {
            return Err(UpscalingError::Integrity);
        }
        let mut bytes = Vec::new();
        Read::by_ref(&mut file)
            .take(limit + 1)
            .read_to_end(&mut bytes)?;
        let after = file.metadata()?;
        if u64::try_from(bytes.len()).map_err(|_| UpscalingError::Integrity)? != before.len()
            || before.len() != after.len()
            || before.mtime() != after.mtime()
            || before.mtime_nsec() != after.mtime_nsec()
            || before.ctime() != after.ctime()
            || before.ctime_nsec() != after.ctime_nsec()
        {
            return Err(UpscalingError::Conflict);
        }
        self.revalidate()?;
        Ok(Some(bytes))
    }

    pub fn write(&self, name: &str, bytes: &[u8]) -> Result<()> {
        let mut file = self.payload(name, true)?.ok_or(UpscalingError::Integrity)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        self.file.sync_all()?;
        self.revalidate()
    }

    pub fn json<T: serde::de::DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        self.read(name, 1024 * 1024)?
            .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| UpscalingError::Integrity))
            .transpose()
    }

    pub fn write_json<T: serde::Serialize>(&self, name: &str, value: &T) -> Result<()> {
        self.write(
            name,
            &serde_json::to_vec(value).map_err(|_| UpscalingError::Integrity)?,
        )
    }
}
