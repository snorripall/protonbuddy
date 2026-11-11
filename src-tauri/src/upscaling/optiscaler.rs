//! Read-only, fixed-release conversion planning. No game or launch text is executed.
use super::artifacts::ValidatedPackage;
use super::compatibility::{CompatibilityDecision, CompatibilityRequest};
use super::launch_options::LaunchRevision;
use super::paths::AnchoredRoot;
use super::types::*;
use crate::steam::context::{AccountId, LibraryId, SteamContext};
use std::collections::BTreeMap;

mod bundle;
mod configuration;
mod planning;
mod validation;

pub use bundle::{ARCHIVE_SHA256, PACKAGE_ID, REVISION, verify_bundle_configuration};
pub use configuration::effective_configuration;
pub use planning::{inspect_prerequisites, plan};

/// Native FSR FG input is distinct from synthesizing FG from upscaling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameGeneration {
    Disabled,
    ExistingFsr,
}

/// Explicit conversion selections, not evidence of runtime activation.
#[derive(Debug, Clone)]
pub struct RecipeRequest {
    pub executable: RelativePathBytes,
    pub input: Upscaler,
    pub native_input: RelativePathBytes,
    pub frame_generation: FrameGeneration,
    pub fg_input: Option<RelativePathBytes>,
    pub output: Upscaler,
    pub api: GraphicsApi,
    pub backend: Backend,
    /// User-selected real game process, not an automatically guessed launcher.
    pub real_game_executable_acknowledged: bool,
    pub conditions: CompatibilityRequest,
}

/// Requested effects remain separate from any runtime observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecipeSelection {
    pub input: Upscaler,
    pub output: Upscaler,
    pub api: GraphicsApi,
    pub backend: Backend,
    pub frame_generation: FrameGeneration,
}

/// Fresh installation-qualified game and account selection.
pub struct GameSelection<'a> {
    pub steam: &'a SteamContext,
    pub library: &'a LibraryId,
    pub account: Option<&'a AccountId>,
}

/// Immutable planned payload; publication belongs to the shared lifecycle.
#[derive(Debug)]
pub struct RecipeFile {
    pub relative_path: RelativePathBytes,
    pub role: GameEntryRole,
    pub bytes: Vec<u8>,
}

#[derive(Debug)]
struct Binding {
    authority: EntryAuthority,
    snapshot: EntrySnapshot,
}

/// A local plan retains real authority; its public values are previews only.
pub struct RecipePlan {
    installation: InstallationIdentity,
    selection: RecipeSelection,
    files: Vec<RecipeFile>,
    directories: Vec<RelativePathBytes>,
    bindings: Vec<Binding>,
    launch: LaunchRevision,
    loader: LoaderName,
    wine_before: Option<WineLoadOrder>,
    decision: CompatibilityDecision,
    effective: BTreeMap<String, BTreeMap<String, String>>,
}

impl RecipePlan {
    pub const fn selection(&self) -> RecipeSelection {
        self.selection
    }
    pub fn files(&self) -> &[RecipeFile] {
        &self.files
    }
    pub fn directories(&self) -> &[RelativePathBytes] {
        &self.directories
    }
    pub fn launch(&self) -> &LaunchRevision {
        &self.launch
    }
    pub fn loader(&self) -> &LoaderName {
        &self.loader
    }
    pub const fn wine_after(&self) -> WineLoadOrder {
        WineLoadOrder::NativeThenBuiltin
    }
    pub const fn wine_before(&self) -> Option<WineLoadOrder> {
        self.wine_before
    }
    pub fn compatibility(&self) -> &CompatibilityDecision {
        &self.decision
    }
    pub fn effective(&self) -> &BTreeMap<String, BTreeMap<String, String>> {
        &self.effective
    }
    pub const fn runtime(&self) -> RuntimeObservation {
        RuntimeObservation::NotObserved
    }
    pub const fn fallback_uncertainty(&self) -> &'static str {
        "Pinned provider indices request an effect; runtime selection, fallback and activation remain unobserved."
    }

    /// Check every read/absence and the selected account again before preparation.
    /// # Errors
    /// Refuses changed inode/content, replaced roots, occupied destinations or stale VDF.
    pub fn revalidate(
        &self,
        root: &AnchoredRoot,
        selection: &GameSelection<'_>,
    ) -> Result<(), UpscalingError> {
        if root.identity() != &self.installation {
            return Err(UpscalingError::StalePlan);
        }
        validation::registered_game(root, selection)?;
        for binding in &self.bindings {
            let fresh = root.preflight(&binding.authority.relative_path)?;
            if fresh.authority() != &binding.authority
                || fresh.before().snapshot != binding.snapshot
            {
                return Err(UpscalingError::StalePlan);
            }
        }
        let launch = super::launch_options::read_launch(
            selection.steam,
            self.installation.app_id,
            selection.account,
        )
        .map_err(|_| UpscalingError::StalePlan)?;
        if launch.selected() != self.launch.selected()
            || launch.revision() != self.launch.revision()
        {
            return Err(UpscalingError::StalePlan);
        }
        Ok(())
    }
}
