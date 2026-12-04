use super::*;

impl Directory {
    pub(super) fn open(directory: &Path, owner: u32) -> Result<Self> {
        let absolute = AbsolutePathBytes::try_from(directory.as_os_str().as_bytes().to_vec())?;
        let (fd, chain) = walk(&absolute)?;
        private_directory(&fd, owner)?;
        Ok(Self {
            path: absolute,
            fd,
            chain,
            owner,
            #[cfg(test)]
            failure: std::cell::Cell::new(None),
        })
    }

    pub(super) fn home(directory: &Path, owner: u32) -> Result<Self> {
        let absolute = AbsolutePathBytes::try_from(directory.as_os_str().as_bytes().to_vec())?;
        let (fd, chain) = walk(&absolute)?;
        let stat = linux::fstat(&fd).map_err(io)?;
        if stat.st_uid != owner || stat.st_mode & 0o022 != 0 {
            return Err(UpscalingError::UnsafePath);
        }
        Ok(Self {
            path: absolute,
            fd,
            chain,
            owner,
            #[cfg(test)]
            failure: std::cell::Cell::new(None),
        })
    }

    pub(super) fn revalidate(&self) -> Result<()> {
        let (fresh, chain) = walk(&self.path)?;
        if chain != self.chain
            || identity(&linux::fstat(&fresh).map_err(io)?)
                != identity(&linux::fstat(&self.fd).map_err(io)?)
        {
            return Err(UpscalingError::Conflict);
        }
        private_directory(&self.fd, self.owner)
    }

    pub(super) fn child(&self, name: &str) -> Result<Self> {
        self.revalidate()?;
        match linux::mkdirat(&self.fd, name, Mode::from_raw_mode(0o700)) {
            Ok(()) => linux::fsync(&self.fd).map_err(io)?,
            Err(Errno::EXIST) => {}
            Err(error) => return Err(io(error)),
        }
        let child = Self::open(&path(self.path.as_bytes()).join(name), self.owner)?;
        self.revalidate()?;
        if identity(&linux::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW).map_err(io)?)
            != identity(&linux::fstat(&child.fd).map_err(io)?)
        {
            return Err(UpscalingError::Conflict);
        }
        linux::fsync(&child.fd).map_err(io)?;
        Ok(child)
    }

    pub(super) fn read(
        &self,
        name: &str,
        limit: u64,
    ) -> Result<Option<(Vec<u8>, FilesystemIdentity)>> {
        self.revalidate()?;
        let fd = match linux::openat(&self.fd, name, READ, Mode::empty()) {
            Ok(fd) => fd,
            Err(Errno::NOENT) => return Ok(None),
            Err(error) => return Err(io(error)),
        };
        let before = private_file(&fd, self.owner)?;
        if before.st_size < 0
            || u64::try_from(before.st_size).map_err(|_| UpscalingError::Integrity)? > limit
        {
            return Err(UpscalingError::Integrity);
        }
        let mut file = File::from(fd);
        let mut bytes = Vec::new();
        Read::by_ref(&mut file)
            .take(limit + 1)
            .read_to_end(&mut bytes)?;
        let after = linux::fstat(&file).map_err(io)?;
        let current = linux::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW).map_err(io)?;
        if u64::try_from(bytes.len()).map_err(|_| UpscalingError::Integrity)? > limit
            || before.st_size != after.st_size
            || before.st_mtime != after.st_mtime
            || before.st_mtime_nsec != after.st_mtime_nsec
            || before.st_ctime != after.st_ctime
            || before.st_ctime_nsec != after.st_ctime_nsec
            || before.st_mode != after.st_mode
            || after.st_nlink != 1
            || identity(&before) != identity(&current)
        {
            return Err(UpscalingError::Conflict);
        }
        self.revalidate()?;
        Ok(Some((bytes, identity(&after))))
    }

    pub(super) fn json<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        self.read(name, MAX_RECORD_BYTES)?
            .map(|(bytes, _)| serde_json::from_slice(&bytes).map_err(|_| UpscalingError::Integrity))
            .transpose()
    }

    /// No overwrite on create; on update EXCHANGE retains an unexpected
    /// displaced entry and reports conflict. Sync failures never report success.
    pub(super) fn publish(&self, name: &str, bytes: &[u8], expected: Option<&[u8]>) -> Result<()> {
        if u64::try_from(bytes.len()).map_err(|_| UpscalingError::Integrity)? > MAX_RECORD_BYTES {
            return Err(UpscalingError::Integrity);
        }
        let previous = self.read(name, MAX_RECORD_BYTES)?;
        if previous.as_ref().map(|(bytes, _)| bytes.as_slice()) != expected {
            return Err(UpscalingError::Conflict);
        }
        let staging = format!(".{name}.{}.pending", Sha256Digest::of_bytes(bytes).as_str());
        let (fd, created) = match linux::openat(
            &self.fd,
            staging.as_str(),
            CREATE,
            Mode::from_raw_mode(0o600),
        ) {
            Ok(fd) => (fd, true),
            Err(Errno::EXIST) => {
                if self.read(&staging, MAX_RECORD_BYTES)?.map(|(b, _)| b) != Some(bytes.to_vec()) {
                    return Err(UpscalingError::Integrity);
                }
                (
                    linux::openat(&self.fd, staging.as_str(), READ, Mode::empty()).map_err(io)?,
                    false,
                )
            }
            Err(error) => return Err(io(error)),
        };
        let owned = identity(&private_file(&fd, self.owner)?);
        let mut file = File::from(fd);
        if created {
            #[cfg(test)]
            self.checkpoint(DurableBoundary::Write)?;
            file.write_all(bytes)?;
        }
        #[cfg(test)]
        self.checkpoint(DurableBoundary::FileSync)?;
        file.sync_all()?;
        #[cfg(test)]
        self.checkpoint(DurableBoundary::Rename)?;
        self.revalidate()?;
        if self.read(name, MAX_RECORD_BYTES)? != previous
            || self.read(&staging, MAX_RECORD_BYTES)? != Some((bytes.to_vec(), owned.clone()))
        {
            return Err(UpscalingError::Conflict);
        }
        linux::renameat_with(
            &self.fd,
            staging.as_str(),
            &self.fd,
            name,
            if previous.is_some() {
                RenameFlags::EXCHANGE
            } else {
                RenameFlags::NOREPLACE
            },
        )
        .map_err(io)?;
        #[cfg(test)]
        self.checkpoint(DurableBoundary::DirectorySync)?;
        linux::fsync(&self.fd).map_err(io)?;
        if self.read(name, MAX_RECORD_BYTES)? != Some((bytes.to_vec(), owned)) {
            return Err(UpscalingError::Conflict);
        }
        if let Some(old) = previous {
            if self.read(&staging, MAX_RECORD_BYTES)? != Some(old) {
                return Err(UpscalingError::Conflict);
            }
            linux::unlinkat(&self.fd, staging.as_str(), AtFlags::empty()).map_err(io)?;
            linux::fsync(&self.fd).map_err(io)?;
        }
        self.revalidate()
    }

    #[cfg(test)]
    pub(super) fn checkpoint(&self, boundary: DurableBoundary) -> Result<()> {
        if self.failure.get() == Some(boundary) {
            return Err(io(Errno::NOSPC));
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn inject_failure<T>(
        &self,
        boundary: DurableBoundary,
        operation: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let previous = self.failure.replace(Some(boundary));
        let result = operation();
        self.failure.set(previous);
        result
    }
}

pub(super) fn create_application(home: &Directory) -> Result<Directory> {
    // The external context home may be 0755; all managed descendants are 0700.
    let (fresh, chain) = walk(&home.path)?;
    if chain != home.chain
        || identity(&linux::fstat(&fresh).map_err(io)?)
            != identity(&linux::fstat(&home.fd).map_err(io)?)
    {
        return Err(UpscalingError::Conflict);
    }
    match linux::mkdirat(&home.fd, "protonbuddy", Mode::from_raw_mode(0o700)) {
        Ok(()) => linux::fsync(&home.fd).map_err(io)?,
        Err(Errno::EXIST) => {}
        Err(error) => return Err(io(error)),
    }
    Directory::open(&path(home.path.as_bytes()).join("protonbuddy"), home.owner)
}
