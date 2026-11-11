use super::*;

impl Vault {
    /// Binds the full shared installation identity and takes its nonblocking
    /// store lock. Relocation/reinstall gets another store, never app-ID lookup.
    pub fn installation(
        &self,
        installation: &InstallationIdentity,
    ) -> Result<InstallationVault<'_>> {
        self.revalidate()?;
        match linux::statat(
            &self.installations.fd,
            installation.id().as_str(),
            AtFlags::SYMLINK_NOFOLLOW,
        ) {
            Err(Errno::NOENT) => {
                let root = AnchoredRoot::open(
                    installation.app_id,
                    path(installation.resolved_root.as_bytes()),
                )?;
                if root.identity() != installation {
                    return Err(UpscalingError::StalePlan);
                }
            }
            Ok(_) => {}
            Err(error) => return Err(io(error)),
        }
        let directory = self.installations.child(installation.id().as_str())?;
        let lock = match linux::openat(&directory.fd, "lock", CREATE, Mode::from_raw_mode(0o600)) {
            Ok(fd) => {
                linux::fsync(&fd).map_err(io)?;
                linux::fsync(&directory.fd).map_err(io)?;
                fd
            }
            Err(Errno::EXIST) => {
                linux::openat(&directory.fd, "lock", READ, Mode::empty()).map_err(io)?
            }
            Err(error) => return Err(io(error)),
        };
        let lock_identity = identity(&private_file(&lock, directory.owner)?);
        linux::flock(&lock, FlockOperation::NonBlockingLockExclusive).map_err(|error| {
            if error == Errno::WOULDBLOCK {
                UpscalingError::Conflict
            } else {
                io(error)
            }
        })?;
        let operations = directory.child("operations")?;
        let handle = InstallationVault {
            vault: self,
            installation: installation.clone(),
            directory,
            operations,
            lock,
            lock_identity,
        };
        handle.revalidate()?;
        if let Some(manifest) = handle.manifest()? {
            handle.validate_manifest(&manifest)?;
        }
        Ok(handle)
    }
}

impl InstallationVault<'_> {
    pub(super) fn revalidate(&self) -> Result<()> {
        self.vault.revalidate()?;
        self.directory.revalidate()?;
        self.operations.revalidate()?;
        let held = private_file(&self.lock, self.directory.owner)?;
        let current =
            linux::statat(&self.directory.fd, "lock", AtFlags::SYMLINK_NOFOLLOW).map_err(io)?;
        if identity(&held) != self.lock_identity || identity(&current) != self.lock_identity {
            return Err(UpscalingError::Conflict);
        }
        Ok(())
    }

    pub fn manifest(&self) -> Result<Option<InstallationManifest>> {
        self.revalidate()?;
        let manifest = self
            .directory
            .json::<InstallationManifest>("manifest.json")?;
        if let Some(manifest) = &manifest {
            self.validate_manifest(manifest)?;
        }
        Ok(manifest)
    }

    pub(super) fn validate_manifest(&self, manifest: &InstallationManifest) -> Result<()> {
        if manifest.installation != self.installation {
            return Err(UpscalingError::Conflict);
        }
        if manifest.originals.is_empty() || manifest.originals.len() > MAX_ARCHIVE_ENTRIES {
            return Err(UpscalingError::Integrity);
        }
        let mut ids = std::collections::HashSet::new();
        for generation in &manifest.originals {
            if !ids.insert(generation.snapshot_id.as_str())
                || generation.snapshot_id != Self::generation_id(generation)?
            {
                return Err(UpscalingError::Integrity);
            }
            self.vault.verify_resources(&generation.resources)?;
        }
        Ok(())
    }

    pub(super) fn generation_id(generation: &OriginalGeneration) -> Result<Sha256Digest> {
        Ok(Sha256Digest::of_bytes(&encode(&(
            generation.build_id,
            &generation.resources,
        ))?))
    }
}
