//! Installation-qualified discovery. Snapshots are refreshed before resolving authority.
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub(super) use super::discovery::library_paths;
pub use super::discovery::{candidate_paths, discover_installations};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallationId {
    root: PathBuf,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
}
impl InstallationId {
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub(super) fn read(root: &Path) -> io::Result<Self> {
        let root = root.canonicalize()?;
        fs::read_dir(root.join("steamapps"))?;
        Ok(Self {
            #[cfg(unix)]
            device: fs::metadata(&root)?.dev(),
            #[cfg(unix)]
            inode: fs::metadata(&root)?.ino(),
            root,
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LibraryId {
    pub installation: InstallationId,
    pub root: PathBuf,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountId {
    pub installation: InstallationId,
    pub user_id: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Availability {
    Available,
    Missing,
    Denied,
    Unavailable,
}
#[derive(Debug, Clone, Serialize)]
pub struct Library {
    pub id: LibraryId,
    pub registered_path: PathBuf,
    pub availability: Availability,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum DiscoveryIssue {
    RegistryMalformed,
    RegistryUnavailable,
    AccountsUnavailable,
    AccountSelectionRequired,
    ManifestInvalid,
    LibraryScanIncomplete,
    MetadataInvalid,
    AppTypesUnavailable,
}
#[derive(Debug, Clone, Serialize)]
pub struct Installation {
    pub id: InstallationId,
    pub aliases: Vec<PathBuf>,
}
#[derive(Debug, Clone, Serialize)]
pub struct SteamContext {
    pub installation: InstallationId,
    pub libraries: Vec<Library>,
    pub accounts: Vec<AccountId>,
    pub issues: Vec<DiscoveryIssue>,
    pub(super) requested_root: PathBuf,
    #[serde(skip)]
    pub(super) settings: crate::settings::AppSettings,
}
#[derive(Debug, Serialize)]
pub struct InstalledGame {
    pub library: LibraryId,
    pub game: crate::models::Game,
}
#[derive(Debug, Serialize)]
pub struct SteamScan {
    pub context: SteamContext,
    pub account: Option<AccountId>,
    pub games: Vec<InstalledGame>,
}

impl SteamContext {
    pub(crate) fn refresh(&self) -> io::Result<Self> {
        let mut fresh = Self::open(&self.requested_root)?;
        if fresh.installation != self.installation {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Steam installation identity changed",
            ));
        }
        fresh.settings = self.settings.clone();
        Ok(fresh)
    }
    pub(crate) fn account(&self, selected: Option<&AccountId>) -> io::Result<Option<AccountId>> {
        match selected {
            Some(id) if self.accounts.contains(id) => Ok(Some(id.clone())),
            Some(_) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Steam account does not belong to this installation",
            )),
            None => Ok(match self.accounts.as_slice() {
                [account] => Some(account.clone()),
                _ => None,
            }),
        }
    }
    /// Resolve only a library-qualified game, never an app ID borrowed from another root.
    pub fn resolve_game(&self, library: &LibraryId, app_id: &str) -> io::Result<InstalledGame> {
        if library.installation != self.installation {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Game belongs to another Steam installation",
            ));
        }
        self.scan(None)?
            .games
            .into_iter()
            .find(|game| &game.library == library && game.game.id == app_id)
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "Game is no longer registered in this library",
                )
            })
    }
}

#[cfg(test)]
mod tests;
