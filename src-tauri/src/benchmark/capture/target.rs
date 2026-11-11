use super::*;
use crate::{
    benchmark::context::{SnapshotInput, snapshot},
    steam::{
        context::{AccountId, InstallationId, InstalledGame, SteamContext},
        prefix::PrefixRequest,
    },
    upscaling::{
        launch_options::{LaunchRevision, read_launch},
        paths::AnchoredRoot,
        types::{FilesystemIdentity, InstallationIdentity},
    },
};
use std::{
    fs,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
};

/// A fixed installation/account/library/game, not the UI's mutable selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureTarget {
    installation: InstallationId,
    account: String,
    app: u32,
    library: PathBuf,
    game: InstallationIdentity,
    parent: FilesystemIdentity,
}
impl CaptureTarget {
    /// # Errors
    /// Refuses foreign, ambiguous or unavailable account/game authority.
    pub fn select(steam: &SteamContext, account: &AccountId, game: &InstalledGame) -> Result<Self> {
        let app = game.game.id.parse().map_err(io)?;
        let revision = read_launch(steam, app, Some(account)).map_err(|_| stale())?;
        let parent = Path::new(std::ffi::OsStr::from_bytes(
            revision.selected().path().as_bytes(),
        ));
        let metadata = fs::metadata(parent.parent().ok_or_else(stale)?).map_err(io)?;
        let target = Self {
            installation: steam.installation.clone(),
            account: account.user_id.clone(),
            app,
            library: game.library.root.clone(),
            game: AnchoredRoot::open(app, Path::new(&game.game.path))
                .map_err(|_| stale())?
                .identity()
                .clone(),
            parent: FilesystemIdentity {
                device: metadata.dev(),
                inode: metadata.ino(),
            },
        };
        target.current()?;
        Ok(target)
    }
    pub(super) fn current(&self) -> Result<(SteamContext, AccountId, InstalledGame)> {
        let steam = SteamContext::open(self.installation.root()).map_err(|_| stale())?;
        if steam.installation != self.installation {
            return Err(stale());
        }
        let account = steam
            .accounts
            .iter()
            .find(|id| id.user_id == self.account)
            .cloned()
            .ok_or_else(stale)?;
        let scan = steam.scan(Some(&account)).map_err(|_| stale())?;
        let mut candidates = scan.games.into_iter().filter(|game| {
            game.game.id == self.app.to_string() && game.library.root == self.library
        });
        let game = candidates.next().ok_or_else(stale)?;
        if candidates.next().is_some()
            || AnchoredRoot::open(self.app, Path::new(&game.game.path))
                .map_err(|_| stale())?
                .identity()
                != &self.game
        {
            return Err(stale());
        }
        let config = self
            .installation
            .root()
            .join(format!("userdata/{}/config", self.account));
        let meta = fs::symlink_metadata(config).map_err(|_| stale())?;
        if meta.file_type().is_symlink()
            || meta.dev() != self.parent.device
            || meta.ino() != self.parent.inode
        {
            return Err(stale());
        }
        Ok((scan.context, account, game))
    }
    pub(super) fn revision(&self) -> Result<LaunchRevision> {
        let (steam, account, _) = self.current()?;
        read_launch(&steam, self.app, Some(&account)).map_err(|_| stale())
    }
    pub(super) fn game_identity(&self) -> &InstallationIdentity {
        &self.game
    }
    pub(super) fn launch_target(&self) -> Result<crate::models::LaunchTarget> {
        crate::models::LaunchTarget::new(self.installation.root(), &self.account, self.app)
            .map_err(io)
    }
    pub(super) fn snapshot(&self, id: &str, source: &str) -> Result<BenchmarkContext> {
        let (steam, account, mut game) = self.current()?;
        // Launch metadata uses the same anchored selected-account read as publication.
        game.game.launch_options = Some(
            read_launch(&steam, self.app, Some(&account))
                .map_err(|_| stale())?
                .text()
                .to_owned(),
        );
        let prefix = steam
            .prefix_context(
                PrefixRequest {
                    library: &game.library,
                    app_id: &game.game.id,
                    account: Some(&account),
                },
                &Default::default(),
            )
            .map_err(|_| stale())?;
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io)?;
        let mut context = snapshot(SnapshotInput {
            context_id: super::super::types::ContextId(id.to_owned()),
            steam: &steam,
            game: &game,
            prefix: Some(&prefix),
            observed_at_unix_ms: Some(u64::try_from(time.as_millis()).map_err(io)?),
        })
        .map_err(|_| stale())?;
        context.observed.source = Some(source.to_owned());
        Ok(context)
    }
}
fn stale() -> CaptureError {
    CaptureError::new(CaptureStage::Observe, CaptureIssue::ChangedIdentity)
}
