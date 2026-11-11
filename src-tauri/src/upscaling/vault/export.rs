use super::*;

impl InstallationVault<'_> {
    /// Export a retained original generation or operation before-snapshot into
    /// an explicitly NEW directory.
    /// Each entry has independent `payload` bytes with its original mode, and
    /// symlinks have a `link-text` representation (raw bytes, never followed).
    /// The shared manifest preserves absence/path/link/owned-rule metadata.
    /// This portable archive does not create links back into a relocated game.
    pub fn export_generation(&self, snapshot: &Sha256Digest, output: &Path) -> Result<()> {
        self.revalidate()?;
        let manifest = self.manifest()?.ok_or(UpscalingError::Integrity)?;
        let generation = if let Some(generation) = manifest
            .originals
            .iter()
            .find(|g| &g.snapshot_id == snapshot)
        {
            generation.clone()
        } else {
            let mut selected = None;
            for operation in &manifest.operations {
                let journal = self.journal(operation)?;
                if &journal.before_snapshot == snapshot {
                    let build_id = journal.plan.authority().build_id;
                    let resources = journal
                        .plan
                        .resources
                        .into_iter()
                        .map(|mut resource| {
                            match &mut resource {
                                TransactionResource::GameEntry {
                                    original,
                                    before,
                                    after,
                                    ..
                                } => {
                                    *original = before.clone();
                                    *after = before.clone();
                                }
                                TransactionResource::OwnedWineRule { before, after, .. } => {
                                    *after = *before;
                                }
                            }
                            resource
                        })
                        .collect();
                    selected = Some(OriginalGeneration {
                        snapshot_id: snapshot.clone(),
                        build_id,
                        resources,
                    });
                    break;
                }
            }
            selected.ok_or(UpscalingError::InvalidInput)?
        };
        self.vault.verify_resources(&generation.resources)?;
        AbsolutePathBytes::try_from(output.as_os_str().as_bytes().to_vec())?;
        let parent_path = output.parent().ok_or(UpscalingError::UnsafePath)?;
        let name = output.file_name().ok_or(UpscalingError::UnsafePath)?;
        let parent = Directory::home(parent_path, self.directory.owner)?;
        linux::mkdirat(&parent.fd, name, Mode::from_raw_mode(0o700)).map_err(|error| {
            if error == Errno::EXIST {
                UpscalingError::Conflict
            } else {
                io(error)
            }
        })?;
        linux::fsync(&parent.fd).map_err(io)?;
        let export = Directory::open(output, self.directory.owner)?;
        for (index, resource) in generation.resources.iter().enumerate() {
            if let TransactionResource::GameEntry { original, .. } = resource {
                let entry = export.child(&index.to_string())?;
                match original {
                    EntrySnapshot::Absent => {}
                    EntrySnapshot::RegularFile { object, mode } => {
                        export_payload(&entry, "payload", &self.vault.read_object(object)?, *mode)?;
                    }
                    EntrySnapshot::Symlink {
                        raw_link_text,
                        referent_object,
                        mode,
                        ..
                    } => {
                        export_payload(
                            &entry,
                            "payload",
                            &self.vault.read_object(referent_object)?,
                            *mode,
                        )?;
                        export_payload(&entry, "link-text", raw_link_text, 0o600)?;
                    }
                }
            }
        }
        export.publish("manifest.json", &encode(&generation)?, None)?;
        self.revalidate()?;
        linux::fsync(&export.fd).map_err(io)?;
        linux::fsync(&parent.fd).map_err(io)
    }
}

fn export_payload(directory: &Directory, name: &str, bytes: &[u8], mode: u32) -> Result<()> {
    directory.revalidate()?;
    if mode & !0o777 != 0 {
        return Err(UpscalingError::UnsafePath);
    }
    let fd = linux::openat(&directory.fd, name, CREATE, Mode::from_raw_mode(0o600)).map_err(io)?;
    let owned = identity(&private_file(&fd, directory.owner)?);
    let mut file = File::from(fd);
    file.write_all(bytes)?;
    linux::fchmod(&file, Mode::from_raw_mode(mode)).map_err(io)?;
    file.sync_all()?;
    file.seek(SeekFrom::Start(0))?;
    let mut actual = Vec::new();
    Read::by_ref(&mut file)
        .take(MAX_DLL_BYTES + 1)
        .read_to_end(&mut actual)?;
    let stat = linux::fstat(&file).map_err(io)?;
    let current = linux::statat(&directory.fd, name, AtFlags::SYMLINK_NOFOLLOW).map_err(io)?;
    if actual != bytes
        || identity(&current) != owned
        || stat.st_nlink != 1
        || stat.st_mode & 0o7777 != mode
        || u64::try_from(stat.st_size).map_err(|_| UpscalingError::Integrity)?
            != u64::try_from(bytes.len()).map_err(|_| UpscalingError::Integrity)?
    {
        return Err(UpscalingError::Integrity);
    }
    linux::fsync(&directory.fd).map_err(io)?;
    directory.revalidate()
}
