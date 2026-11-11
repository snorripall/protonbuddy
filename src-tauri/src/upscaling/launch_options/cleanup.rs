use super::*;

impl ConfigSession {
    /// Recovery inspection trusts the fresh rule, not a journal completion bit.
    /// # Errors
    /// Refuses unsafe namespace authority and malformed fresh configuration.
    pub fn reconcile(&self, record: &OwnedRuleRecord, locks: &LockSet) -> Result<RuleState> {
        self.require_lock(locks)?;
        self.check_record(record)?;
        let entry = self.root.preflight(&self.name)?;
        regular(&entry)?;
        let field = launch_field(&entry.before().bytes, self.selected.app_id)?;
        let current = match field.token {
            Some(token) => owned_rule(&token.text, &record.delta.loader)?,
            None => None,
        };
        Ok(if current == Some(record.delta.after) {
            RuleState::Installed
        } else if current == record.delta.before {
            RuleState::Before
        } else {
            RuleState::Conflict
        })
    }

    /// Remove only an exact operation-owned transient. A foreign replacement
    /// refuses without deletion; a race into retirement is retained for recovery.
    /// This is also usable after reopening from serialized identifiers.
    /// # Errors
    /// Refuses path/identity/hash mismatch, lock loss, or replaced parent.
    pub fn remove_transient(&self, transient: &TransientConfig, locks: &LockSet) -> Result<()> {
        use rustix::fs::{self, AtFlags, Mode, OFlags, RenameFlags};
        self.require_lock(locks)?;
        let name = format!(
            ".protonbuddy-{}-{}.stage",
            transient.operation.as_str(),
            transient.index
        );
        let parent = Path::new(OsStr::from_bytes(self.selected.path.as_bytes()))
            .parent()
            .ok_or(UpscalingError::UnsafePath)?;
        if transient.path != absolute(&parent.join(&name))? {
            return Err(UpscalingError::UnsafePath.into());
        }
        let retired = format!("{name}.retired");
        let stage_entry = self.root.preflight(&relative(name.as_bytes())?)?;
        let retired_entry = self.root.preflight(&relative(retired.as_bytes())?)?;
        let (candidate, already_retired) = match (
            &stage_entry.before().snapshot,
            &retired_entry.before().snapshot,
        ) {
            (EntrySnapshot::Absent, EntrySnapshot::Absent) => return Ok(()),
            (EntrySnapshot::Absent, EntrySnapshot::RegularFile { .. }) => (retired_entry, true),
            (EntrySnapshot::RegularFile { .. }, EntrySnapshot::Absent) => (stage_entry, false),
            (EntrySnapshot::Absent, EntrySnapshot::Symlink { .. })
            | (EntrySnapshot::Symlink { .. }, _)
            | (EntrySnapshot::RegularFile { .. }, EntrySnapshot::RegularFile { .. })
            | (EntrySnapshot::RegularFile { .. }, EntrySnapshot::Symlink { .. }) => {
                return Err(UpscalingError::Conflict.into());
            }
        };
        if candidate.before().identity.as_ref() != Some(&transient.identity)
            || Sha256Digest::of_bytes(&candidate.before().bytes) != transient.sha256
            || !matches!(
                candidate.before().snapshot,
                EntrySnapshot::RegularFile { .. }
            )
        {
            return Err(UpscalingError::Conflict.into());
        }
        // Pin the already validated parent, then verify it against the shared
        // descriptor authority before any descriptor-relative namespace change.
        let directory = fs::open(
            parent,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|error| UpscalingError::Io(error.into()))?;
        let stat = fs::fstat(&directory).map_err(|error| UpscalingError::Io(error.into()))?;
        if (FilesystemIdentity {
            device: stat.st_dev,
            inode: stat.st_ino,
        }) != self.selected.parent
        {
            return Err(UpscalingError::StalePlan.into());
        }
        self.require_lock(locks)?;
        candidate.revalidate()?;
        if !already_retired {
            fs::renameat_with(
                &directory,
                name.as_str(),
                &directory,
                retired.as_str(),
                RenameFlags::NOREPLACE,
            )
            .map_err(|error| UpscalingError::Io(error.into()))?;
        }
        let captured = self.root.preflight(&relative(retired.as_bytes())?)?;
        if captured.before().identity.as_ref() != Some(&transient.identity)
            || Sha256Digest::of_bytes(&captured.before().bytes) != transient.sha256
        {
            return Err(UpscalingError::RecoveryNeeded.into());
        }
        captured.revalidate()?;
        fs::unlinkat(&directory, retired.as_str(), AtFlags::empty())
            .map_err(|error| UpscalingError::Io(error.into()))?;
        fs::fsync(&directory).map_err(|error| UpscalingError::Io(error.into()))?;
        #[cfg(test)]
        {
            let stage = self.root.preflight(&relative(name.as_bytes())?)?;
            let retired = self.root.preflight(&relative(retired.as_bytes())?)?;
            assert_eq!(stage.before().snapshot, EntrySnapshot::Absent);
            assert_eq!(retired.before().snapshot, EntrySnapshot::Absent);
            println!(
                "TASK7_LAUNCH_TRANSIENT_CLEANED {}",
                serde_json::json!({
                    "registration": "T7-launch",
                    "path": Path::new(OsStr::from_bytes(transient.path.as_bytes())),
                    "retired_path": parent.join(format!("{name}.retired")),
                    "absence": "ENOENT", "retired_absence": "ENOENT",
                    "owned_identity_verified": true
                })
            );
        }
        Ok(())
    }
}
