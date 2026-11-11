//! One explicitly selected DLSS DLL, with an immutable original and durable intent.
//! Every call is blocking: native UI callers must use their background executor.
//! Plans are process-local authority, not deserializable UI/display data.
use crate::models::Game;
#[cfg(any(feature = "upscaler-downloads", test))]
use crate::upscaling::artifacts::{self, ValidatedPackage};
use crate::upscaling::paths::{AnchoredRoot, LockSet, PublicationStatus};
use crate::upscaling::types::{
    AbsolutePathBytes, CandidateId, ComponentKind, EntryAuthority, EntrySnapshot,
    FilesystemIdentity, InspectionEvidence, InstallationIdentity, Inventory, LibraryComponent,
    MAX_DLL_BYTES, RelativePathBytes, ScanCompleteness, SchemaVersion, Sha256Digest,
    UpscalingError,
};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

#[path = "swap_feature.rs"]
mod feature;
#[path = "swap_journal.rs"]
mod journal;
#[path = "swap_mutation.rs"]
mod mutation;
#[path = "swap_store.rs"]
mod store;
#[path = "swap_validate.rs"]
mod validate;
pub use feature::FeatureOperationError;
use store::Store;
type Result<T> = std::result::Result<T, UpscalingError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwapState {
    Unmanaged,
    Managed,
    Restored,
    RecoveryNeeded,
    Conflict,
}

#[derive(Debug, Clone)]
pub struct CandidateManagement {
    pub candidate: CandidateId,
    pub state: SwapState,
    pub original_version: Option<String>,
}

#[derive(Debug)]
pub struct SwapInspection {
    pub inventory: Inventory,
    pub management: Vec<CandidateManagement>,
    pub dlss: crate::dlss::DlssInfo,
}

#[derive(Debug, Clone)]
pub struct SwitchSummary {
    pub candidate: CandidateId,
    pub component: ComponentKind,
    pub relative_display_path: String,
    pub from_version: Option<String>,
    pub to_version: Option<String>,
    pub from_sha256: Sha256Digest,
    pub to_sha256: Sha256Digest,
    pub package_id: String,
}

#[derive(Debug)]
pub struct SwitchPlan {
    root: AnchoredRoot,
    source_path: String,
    authority: EntryAuthority,
    before: EntrySnapshot,
    bytes: Vec<u8>,
    summary: SwitchSummary,
}

impl SwitchPlan {
    pub const fn summary(&self) -> &SwitchSummary {
        &self.summary
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwapOutcome {
    pub state: SwapState,
}

#[derive(Debug)]
pub struct SwapManager {
    data: Store,
    cache: Store,
    locks: Store,
    #[cfg(any(feature = "upscaler-downloads", test))]
    releases: std::sync::Mutex<Vec<(String, ValidatedPackage)>>,
}

impl SwapManager {
    /// Resolve private XDG data/cache roots; does not inspect or mutate games.
    ///
    /// # Errors
    /// Refuses unavailable directories, symlink ancestors or nonprivate roots.
    pub fn new() -> Result<Self> {
        let data = dirs::data_dir().ok_or(UpscalingError::DataDirectoryUnavailable)?;
        let cache = dirs::cache_dir().ok_or(UpscalingError::DataDirectoryUnavailable)?;
        Self::with_roots(
            &data.join("protonbuddy/dlss-switch"),
            &cache.join("protonbuddy/dlss-switch"),
        )
    }

    /// Explicit private application roots, also used by deterministic tests.
    ///
    /// # Errors
    /// Refuses relative, linked, replaced or nonprivate storage directories.
    pub fn with_roots(data: &Path, cache: &Path) -> Result<Self> {
        let data = Store::open(data, true)?;
        let cache = Store::open(cache, true)?;
        let locks = data.required_child("locks")?;
        Ok(Self {
            data,
            cache,
            locks,
            #[cfg(any(feature = "upscaler-downloads", test))]
            releases: std::sync::Mutex::new(Vec::new()),
        })
    }

    /// Load a fresh inventory and per-candidate management state.
    ///
    /// # Errors
    /// Refuses invalid game authority, busy installations or damaged local state.
    pub fn inspect(&self, game: &Game) -> Result<SwapInspection> {
        let root = validate::root(game)?;
        let _locks = self.lock(&root)?;
        let inspection = crate::upscaling::inspect::scan(Path::new(&game.path));
        root.revalidate()?;
        let mut management = Vec::new();
        for library in &inspection.inventory.libraries {
            if validate::filename(library.component).is_err() {
                continue;
            }
            let candidate = inspection
                .candidate(&library.id)
                .ok_or(UpscalingError::StalePlan)?;
            let entry = root.preflight(&candidate.authority.relative_path)?;
            if *entry.authority() != candidate.authority {
                return Err(UpscalingError::StalePlan);
            }
            let (state, original_version) =
                self.management(&root, &candidate.authority, entry.before())?;
            management.push(CandidateManagement {
                candidate: library.id.clone(),
                state,
                original_version,
            });
        }
        let dlss = inspection.dlss();
        Ok(SwapInspection {
            inventory: inspection.inventory,
            management,
            dlss,
        })
    }

    /// Download one shipped, verified and licensed package and prepare its review.
    /// The game must be stopped before confirmation; no runtime safety is inferred.
    ///
    /// # Errors
    /// Refuses stale scans, wrong components, unresolved recovery or untrusted packages.
    #[cfg(feature = "upscaler-downloads")]
    pub fn prepare(
        &self,
        game: &Game,
        candidate: &CandidateId,
        package_id: &str,
    ) -> Result<SwitchPlan> {
        let root = validate::root(game)?;
        let (_, library, _, _) = validate::selected(game, candidate, &root)?;
        let catalog = artifacts::catalog()?;
        let package = catalog
            .packages
            .iter()
            .find(|p| p.id == package_id)
            .ok_or(UpscalingError::InvalidInput)?;
        if package.selection_conflict.is_some()
            || package
                .members
                .iter()
                .filter(|m| m.component.is_some())
                .count()
                != 1
            || !package.members.iter().any(|m| {
                m.component == Some(library.component)
                    && m.materialize
                    && m.production
                    && m.machine == library.machine
            })
        {
            return Err(UpscalingError::InvalidComponent);
        }
        self.with_release(package_id, |package| {
            self.plan(game, candidate, package, package_id)
        })
    }

    #[cfg(not(feature = "upscaler-downloads"))]
    pub fn prepare(&self, _: &Game, _: &CandidateId, _: &str) -> Result<SwitchPlan> {
        Err(UpscalingError::InvalidInput)
    }

    /// Acquire a verified release without modifying a game. Keep this manager for
    /// subsequent installs: validated handles are reused, with payloads rechecked.
    ///
    /// # Errors
    /// Refuses unshipped IDs, unavailable downloads or invalid artifacts/cache.
    pub fn download_release(&self, package_id: &str) -> Result<()> {
        #[cfg(any(feature = "upscaler-downloads", test))]
        {
            self.with_release(package_id, |_| Ok(()))
        }
        #[cfg(not(any(feature = "upscaler-downloads", test)))]
        {
            let _ = package_id;
            Err(UpscalingError::InvalidInput)
        }
    }

    #[cfg(any(feature = "upscaler-downloads", test))]
    fn with_release<T, E: From<UpscalingError>>(
        &self,
        package_id: &str,
        use_package: impl FnOnce(&ValidatedPackage) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        self.cached_release(
            package_id,
            || {
                #[cfg(feature = "upscaler-downloads")]
                {
                    if let Some(package) =
                        artifacts::open_cached_catalog(package_id, &self.cache.path)?
                    {
                        return Ok(package);
                    }
                    let package = artifacts::download(package_id, &self.cache.path)?;
                    if package.audit().package_id.as_deref() != Some(package_id) {
                        return Err(UpscalingError::Integrity);
                    }
                    Ok(package)
                }
                #[cfg(not(feature = "upscaler-downloads"))]
                {
                    Err(UpscalingError::InvalidInput)
                }
            },
            use_package,
        )
    }

    #[cfg(any(feature = "upscaler-downloads", test))]
    fn cached_release<T, E: From<UpscalingError>>(
        &self,
        package_id: &str,
        acquire: impl FnOnce() -> Result<ValidatedPackage>,
        use_package: impl FnOnce(&ValidatedPackage) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        self.cache.revalidate()?;
        let mut releases = self
            .releases
            .lock()
            .map_err(|_| UpscalingError::Integrity)?;
        let package = match releases.iter().position(|(id, _)| id == package_id) {
            Some(index) => &releases[index].1,
            None => {
                releases.push((package_id.to_owned(), acquire()?));
                &releases.last().ok_or(UpscalingError::Integrity)?.1
            }
        };
        // Even a download-only cache hit must not report damaged payloads ready.
        for member in &package.audit().members {
            if member.materialized {
                package.read_member(&member.destination)?;
            }
        }
        use_package(package)
    }

    #[cfg(any(feature = "upscaler-downloads", test))]
    fn plan(
        &self,
        game: &Game,
        candidate: &CandidateId,
        package: &ValidatedPackage,
        package_id: &str,
    ) -> Result<SwitchPlan> {
        let root = validate::root(game)?;
        let _locks = self.lock(&root)?;
        let (_, library, authority, before) = validate::selected(game, candidate, &root)?;
        let entry = root.preflight(&authority.relative_path)?;
        let (state, _) = self.management(&root, &authority, entry.before())?;
        match state {
            SwapState::Unmanaged | SwapState::Restored | SwapState::Managed => {}
            SwapState::Conflict => return Err(UpscalingError::Conflict),
            SwapState::RecoveryNeeded => return Err(UpscalingError::RecoveryNeeded),
        }
        if !package.audit().conflicts.is_empty() || !package.audit().missing_notices.is_empty() {
            return Err(UpscalingError::Integrity);
        }
        let members = package
            .audit()
            .members
            .iter()
            .filter(|m| m.component.is_some())
            .collect::<Vec<_>>();
        let [member] = members.as_slice() else {
            return Err(UpscalingError::InvalidComponent);
        };
        if member.component != Some(library.component)
            || !member.production
            || !member.materialized
            || member.machine != library.machine
        {
            return Err(UpscalingError::InvalidComponent);
        }
        let bytes = package.read_member(&member.destination)?;
        let metadata = validate::pe(&bytes, library.component)?;
        if metadata.machine != library.machine || metadata.file_version != member.file_version {
            return Err(UpscalingError::Integrity);
        }
        let summary = SwitchSummary {
            candidate: candidate.clone(),
            component: library.component,
            relative_display_path: library.relative_display_path,
            from_version: library.file_version,
            to_version: metadata.file_version,
            from_sha256: validate::regular(&before)?.0.clone(),
            to_sha256: member.sha256.clone(),
            package_id: package_id.to_owned(),
        };
        entry.revalidate()?;
        Ok(SwitchPlan {
            root,
            source_path: game.path.clone(),
            authority,
            before,
            bytes,
            summary,
        })
    }

    fn lock(&self, root: &AnchoredRoot) -> Result<LockSet> {
        self.data.revalidate()?;
        self.cache.revalidate()?;
        self.locks.revalidate()?;
        LockSet::try_acquire(&self.locks.path, root.identity(), &[])
    }
}

#[cfg(test)]
#[path = "swap_test_support.rs"]
mod support;

#[cfg(test)]
#[path = "../../../tests/dlss_swap.rs"]
mod tests;
