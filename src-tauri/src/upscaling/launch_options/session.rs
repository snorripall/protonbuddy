use super::*;

impl ConfigSession {
    /// Reopen the selected parent, keeping account/path identity across exchanges.
    /// # Errors
    /// Refuses a replaced parent, absent config, or unsupported file kind.
    pub fn open(selected: &SelectedConfig) -> Result<Self> {
        let (root, name) = AnchoredRoot::open_config(&selected.path)?;
        if root.identity().filesystem != selected.parent {
            return Err(UpscalingError::StalePlan.into());
        }
        regular(&root.preflight(&name)?)?;
        Ok(Self {
            root,
            name,
            selected: selected.clone(),
        })
    }

    pub(super) fn require_lock(&self, locks: &LockSet) -> Result<()> {
        let key = format!(
            "config-{}",
            Sha256Digest::of_bytes(self.selected.path.as_bytes()).as_str()
        );
        if !locks.keys().contains(&key) {
            return Err(UpscalingError::MissingMutationAuthority.into());
        }
        locks.revalidate()?;
        self.root.revalidate()?;
        let steam = AnchoredRoot::open(
            0,
            Path::new(OsStr::from_bytes(
                self.selected.steam.resolved_root.as_bytes(),
            )),
        )?;
        if steam.identity() != &self.selected.steam {
            return Err(UpscalingError::StalePlan.into());
        }
        Ok(())
    }

    pub(super) fn check_record(&self, record: &OwnedRuleRecord) -> Result<()> {
        match &record.resource {
            TransactionResource::OwnedWineRule {
                config_path,
                steam_user,
                app_id,
                loader,
                before,
                after,
                ..
            } if config_path == &self.selected.path
                && steam_user == &self.selected.steam_user
                && *app_id == self.selected.app_id
                && loader == &record.delta.loader
                && before == &record.delta.before
                && *after == Some(record.delta.after)
                && record.parent == self.selected.parent =>
            {
                Ok(())
            }
            TransactionResource::OwnedWineRule { .. } | TransactionResource::GameEntry { .. } => {
                Err(UpscalingError::InvalidResource.into())
            }
        }
    }
}
