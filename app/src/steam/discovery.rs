//! Candidate discovery and registered installation contents.
use super::context::{
    AccountId, Availability, DiscoveryIssue, Installation, InstallationId, Library, LibraryId,
    SteamContext,
};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

/// Explicit inputs keep tests independent of process-global HOME/XDG state.
pub fn candidate_paths(home: Option<&Path>, data_home: Option<&Path>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(home) = home.filter(|path| path.is_absolute()) {
        paths.push(home.join(".steam/steam"));
        paths.push(home.join(".local/share/Steam"));
        paths.push(home.join(".var/app/com.valvesoftware.Steam/data/Steam"));
        paths.push(home.join("Library/Application Support/Steam"));
    }
    if let Some(data) = data_home.filter(|path| path.is_absolute()) {
        paths.push(data.join("Steam"));
    }
    paths.push(PathBuf::from("/snap/steam/common/.steam/steam"));
    paths
}

pub fn discover_installations(candidates: &[PathBuf]) -> io::Result<Vec<Installation>> {
    let mut installations: Vec<Installation> = Vec::new();
    for candidate in candidates {
        let id = match InstallationId::read(candidate) {
            Ok(id) => id,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        match installations
            .iter_mut()
            .find(|installation| installation.id == id)
        {
            Some(installation) => installation.aliases.push(candidate.clone()),
            None => installations.push(Installation {
                id,
                aliases: vec![candidate.clone()],
            }),
        }
    }
    Ok(installations)
}
impl SteamContext {
    /// Multiple distinct installations require an explicit previously observed identity.
    pub fn discover(
        candidates: &[PathBuf],
        selected: Option<&InstallationId>,
    ) -> io::Result<Option<Self>> {
        let installations = discover_installations(candidates)?;
        let installation = match selected {
            Some(id) => installations
                .iter()
                .find(|installation| &installation.id == id)
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Selected Steam installation changed or is unavailable",
                    )
                })?,
            None => match installations.as_slice() {
                [] => return Ok(None),
                [installation] => installation,
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Select a Steam installation",
                    ));
                }
            },
        };
        let root = installation
            .aliases
            .first()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Steam root unavailable"))?;
        let context = Self::open(root)?;
        if context.installation != installation.id {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Steam installation changed during discovery",
            ));
        }
        Ok(Some(context))
    }
    pub fn current() -> io::Result<Option<Self>> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
        let settings = match crate::settings::settings_path() {
            Ok(path) => crate::settings::load_checked(&path)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?,
            Err(_) => crate::settings::AppSettings::default(),
        };
        Self::discover_with_settings(
            &candidate_paths(home.as_deref(), data.as_deref()),
            &settings,
        )
    }
    /// Explicit selection may name an installation outside the standard candidates.
    pub fn discover_with_settings(
        candidates: &[PathBuf],
        settings: &crate::settings::AppSettings,
    ) -> io::Result<Option<Self>> {
        let context = match &settings.selected_steam_root {
            Some(root) => {
                if !crate::settings::persistence_path_valid(root) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Invalid Steam root",
                    ));
                }
                Some(Self::open(root)?)
            }
            None => Self::discover(candidates, None)?,
        };
        Ok(context.map(|mut context| {
            context.settings = settings.clone();
            context
        }))
    }
    pub fn open(root: &Path) -> io::Result<Self> {
        let installation = InstallationId::read(root)?;
        let mut issues = Vec::new();
        let paths = match library_paths(root) {
            Ok(paths) => paths,
            Err(error) => {
                issues.push(if error.kind() == io::ErrorKind::InvalidData {
                    DiscoveryIssue::RegistryMalformed
                } else {
                    DiscoveryIssue::RegistryUnavailable
                });
                vec![root.to_path_buf()]
            }
        };
        let mut libraries: Vec<Library> = Vec::new();
        for path in paths {
            let resolved = path.canonicalize().unwrap_or_else(|_| path.clone());
            let id = LibraryId {
                installation: installation.clone(),
                root: resolved,
            };
            if libraries.iter().any(|library| library.id == id) {
                continue;
            }
            let availability = match fs::read_dir(path.join("steamapps")) {
                Ok(_) => Availability::Available,
                Err(error) => match error.kind() {
                    io::ErrorKind::NotFound => Availability::Missing,
                    io::ErrorKind::PermissionDenied => Availability::Denied,
                    _ => Availability::Unavailable,
                },
            };
            libraries.push(Library {
                id,
                registered_path: path,
                availability,
            });
        }
        let mut accounts = Vec::new();
        match super::find_localconfig_files(installation.root()) {
            Ok(files) => {
                for file in files {
                    let Some(user) = file
                        .parent()
                        .and_then(Path::parent)
                        .and_then(Path::file_name)
                    else {
                        continue;
                    };
                    let Some(user) = user.to_str().filter(|user| {
                        !user.is_empty() && user.bytes().all(|b| b.is_ascii_digit())
                    }) else {
                        continue;
                    };
                    match file.canonicalize() {
                        Ok(path) if path.starts_with(installation.root().join("userdata")) => {
                            accounts.push(AccountId {
                                installation: installation.clone(),
                                user_id: user.to_owned(),
                            })
                        }
                        Ok(_) | Err(_) => issues.push(DiscoveryIssue::AccountsUnavailable),
                    }
                }
            }
            Err(_) => issues.push(DiscoveryIssue::AccountsUnavailable),
        }
        accounts.sort_by(|a, b| a.user_id.cmp(&b.user_id));
        if accounts.len() > 1 {
            issues.push(DiscoveryIssue::AccountSelectionRequired);
        }
        Ok(Self {
            installation,
            libraries,
            accounts,
            issues,
            requested_root: root.to_path_buf(),
            settings: crate::settings::AppSettings::default(),
        })
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LibraryEntry {
    Folder { path: PathBuf },
    Value(String),
}
pub(super) fn library_paths(root: &Path) -> io::Result<Vec<PathBuf>> {
    let content = match fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
        Ok(content) => content,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(vec![root.to_path_buf()]);
        }
        Err(error) => return Err(error),
    };
    let entries: BTreeMap<String, LibraryEntry> = keyvalues_serde::from_str(&content)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let mut paths = vec![root.to_path_buf()];
    for (key, value) in entries {
        if key.parse::<u32>().is_err() {
            continue;
        }
        let path = match value {
            LibraryEntry::Folder { path } => path,
            LibraryEntry::Value(path) => PathBuf::from(path),
        };
        if !path.is_absolute()
            || path
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Steam library path must be absolute without parent traversal",
            ));
        }
        let resolved = path.canonicalize().unwrap_or_else(|_| path.clone());
        if !paths
            .iter()
            .any(|old| old.canonicalize().unwrap_or_else(|_| old.clone()) == resolved)
        {
            paths.push(path);
        }
    }
    Ok(paths)
}
