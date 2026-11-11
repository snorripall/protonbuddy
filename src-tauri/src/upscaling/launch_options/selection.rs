use super::*;

impl SelectedConfig {
    pub fn path(&self) -> &AbsolutePathBytes {
        &self.path
    }
    pub fn identity(&self) -> &FilesystemIdentity {
        &self.identity
    }
    pub fn steam_user(&self) -> &str {
        &self.steam_user
    }

    /// The same path-stable config lock is shared with every installation.
    /// # Errors
    /// Refuses unsafe lock metadata, contention, and replaced authority.
    pub fn lock(&self, lock_root: &Path, installation: &InstallationIdentity) -> Result<LockSet> {
        Ok(LockSet::try_acquire(
            lock_root,
            installation,
            std::slice::from_ref(&self.path),
        )?)
    }
}

fn account_id(user: &str) -> bool {
    !user.is_empty() && user.bytes().all(|byte| byte.is_ascii_digit())
}
pub(super) fn absolute(path: &Path) -> Result<AbsolutePathBytes> {
    Ok(AbsolutePathBytes::try_from(
        path.as_os_str().as_bytes().to_vec(),
    )?)
}
pub(super) fn relative(bytes: &[u8]) -> Result<RelativePathBytes> {
    Ok(RelativePathBytes::try_from(bytes.to_vec())?)
}
pub(super) fn regular(entry: &AnchoredEntry<'_>) -> Result<(FilesystemIdentity, u32)> {
    let mode = match &entry.before().snapshot {
        EntrySnapshot::RegularFile { mode, .. } => *mode,
        EntrySnapshot::Absent | EntrySnapshot::Symlink { .. } => {
            return Err(UpscalingError::UnsafePath.into());
        }
    };
    let identity = entry
        .before()
        .identity
        .clone()
        .ok_or(UpscalingError::UnsafePath)?;
    Ok((identity, mode))
}

/// Resolve account configs from this explicit Steam root, not scan/cache text.
/// Only accounts with a unique selected app block are candidates.
/// # Errors
/// Ambiguous accounts require selection; malformed/symlinked configs refuse.
pub fn select_config(steam_root: &Path, app_id: u32, user: Option<&str>) -> Result<SelectedConfig> {
    if app_id == 0 || user.is_some_and(|user| !account_id(user)) {
        return Err(UpscalingError::InvalidInput.into());
    }
    let steam = AnchoredRoot::open(0, steam_root)?;
    let root = Path::new(OsStr::from_bytes(steam.identity().resolved_root.as_bytes()));
    let accounts = match user {
        Some(user) => vec![user.to_owned()],
        None => {
            // Enumeration proposes names only; rooted no-follow preflight
            // supplies all authority before reading any proposed config.
            let mut accounts = Vec::new();
            for entry in std::fs::read_dir(root.join("userdata"))? {
                let name = entry?.file_name();
                if let Some(user) = name.to_str().filter(|user| account_id(user)) {
                    accounts.push(user.to_owned());
                }
            }
            accounts
        }
    };
    let mut candidates = Vec::new();
    for account in accounts {
        let path = relative(format!("userdata/{account}/config/localconfig.vdf").as_bytes())?;
        let proposed = root.join(OsStr::from_bytes(path.as_bytes()));
        // A userdata account need not have a local config yet. This existence
        // probe only proposes candidates; no-follow preflight still authorizes
        // every read, and a dangling final symlink is not mistaken for absence.
        match std::fs::symlink_metadata(&proposed) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if user.is_none() {
                    continue;
                }
                return Err(needs(ConfigurationReason::MissingApp));
            }
            Err(error) => return Err(error.into()),
            Ok(_) => {}
        }
        let entry = steam.preflight(&path)?;
        let (identity, _) = regular(&entry)?;
        match launch_field(&entry.before().bytes, app_id) {
            Ok(_) => {}
            Err(LaunchError::NeedsConfiguration(ConfigurationReason::MissingApp))
                if user.is_none() =>
            {
                continue;
            }
            Err(error) => return Err(error),
        }
        entry.revalidate()?;
        candidates.push(SelectedConfig {
            path: absolute(&root.join(OsStr::from_bytes(path.as_bytes())))?,
            identity,
            parent: entry.authority().parent.clone(),
            steam_user: account,
            app_id,
            steam: steam.identity().clone(),
        });
    }
    if candidates.len() != 1 {
        return Err(needs(if candidates.is_empty() {
            ConfigurationReason::MissingApp
        } else {
            ConfigurationReason::AccountSelection
        }));
    }
    candidates
        .pop()
        .ok_or_else(|| needs(ConfigurationReason::AccountSelection))
}
