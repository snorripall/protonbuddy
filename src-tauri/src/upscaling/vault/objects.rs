use super::*;

impl Vault {
    /// Independent create-new content object, retained indefinitely. Reuse
    /// requires safe metadata, exact bytes/hash and a fresh file/directory sync.
    pub fn store_object(&self, bytes: &[u8]) -> Result<Sha256Digest> {
        self.revalidate()?;
        if u64::try_from(bytes.len()).map_err(|_| UpscalingError::Integrity)? > MAX_DLL_BYTES {
            return Err(UpscalingError::Integrity);
        }
        let digest = Sha256Digest::of_bytes(bytes);
        match linux::openat(
            &self.objects.fd,
            digest.as_str(),
            CREATE,
            Mode::from_raw_mode(0o600),
        ) {
            Ok(fd) => {
                private_file(&fd, self.objects.owner)?;
                let mut file = File::from(fd);
                #[cfg(test)]
                self.objects.checkpoint(DurableBoundary::Write)?;
                file.write_all(bytes)?;
                #[cfg(test)]
                self.objects.checkpoint(DurableBoundary::FileSync)?;
                file.sync_all()?;
                #[cfg(test)]
                self.objects.checkpoint(DurableBoundary::DirectorySync)?;
                linux::fsync(&self.objects.fd).map_err(io)?;
            }
            Err(Errno::EXIST) => {
                if self.read_object(&digest)? != bytes {
                    return Err(UpscalingError::Integrity);
                }
                let fd = linux::openat(&self.objects.fd, digest.as_str(), READ, Mode::empty())
                    .map_err(io)?;
                private_file(&fd, self.objects.owner)?;
                linux::fsync(&fd).map_err(io)?;
                linux::fsync(&self.objects.fd).map_err(io)?;
            }
            Err(error) => return Err(io(error)),
        }
        if self.read_object(&digest)? != bytes {
            return Err(UpscalingError::Integrity);
        }
        Ok(digest)
    }

    pub fn read_object(&self, digest: &Sha256Digest) -> Result<Vec<u8>> {
        self.revalidate()?;
        let (bytes, _) = self
            .objects
            .read(digest.as_str(), MAX_DLL_BYTES)?
            .ok_or(UpscalingError::Integrity)?;
        if Sha256Digest::of_bytes(&bytes) != *digest {
            return Err(UpscalingError::Integrity);
        }
        Ok(bytes)
    }

    pub(super) fn verify_resources(&self, resources: &[TransactionResource]) -> Result<()> {
        if resources.is_empty() || resources.len() > MAX_ARCHIVE_ENTRIES {
            return Err(UpscalingError::InvalidResource);
        }
        let mut keys = std::collections::HashSet::new();
        for resource in resources {
            match resource {
                TransactionResource::GameEntry {
                    authority,
                    original,
                    before,
                    after,
                    ..
                } => {
                    if authority.relative_path.as_bytes().len() > 4096
                        || !keys.insert(authority.relative_path.as_bytes().to_vec())
                    {
                        return Err(UpscalingError::InvalidResource);
                    }
                    for snapshot in [original, before, after] {
                        if let Some(digest) = snapshot_object(snapshot)? {
                            self.read_object(digest)?;
                            let fd = linux::openat(
                                &self.objects.fd,
                                digest.as_str(),
                                READ,
                                Mode::empty(),
                            )
                            .map_err(io)?;
                            private_file(&fd, self.objects.owner)?;
                            linux::fsync(&fd).map_err(io)?;
                            linux::fsync(&self.objects.fd).map_err(io)?;
                            self.read_object(digest)?;
                        }
                    }
                }
                TransactionResource::OwnedWineRule { steam_user, .. } => {
                    if steam_user.is_empty()
                        || steam_user.len() > 32
                        || !steam_user.bytes().all(|byte| byte.is_ascii_digit())
                    {
                        return Err(UpscalingError::InvalidResource);
                    }
                }
            }
        }
        Ok(())
    }
}
