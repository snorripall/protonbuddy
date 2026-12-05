use super::AppSettings;
use serde::Serialize;
use std::{
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum SettingsError {
    DataDirectoryUnavailable,
    InvalidPath,
    InvalidSelectedRoot,
    InvalidOverride,
    InvalidEndpoint,
    InvalidSkippedUpdateVersion,
    MalformedJson,
    Io { kind: String },
}
impl std::fmt::Display for SettingsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::DataDirectoryUnavailable => "No absolute user data directory is available.",
            Self::InvalidPath => "Choose an absolute settings file without links or traversal.",
            Self::InvalidSelectedRoot => "Select an available Steam installation.",
            Self::InvalidOverride => "Choose a registered game and its readable pfx directory.",
            Self::InvalidEndpoint => {
                "Use an HTTPS endpoint, or HTTP on loopback, without credentials."
            }
            Self::InvalidSkippedUpdateVersion => {
                "Skipped update version must be a non-empty semver-like label without a leading v."
            }
            Self::MalformedJson => "Settings JSON is malformed; the existing file was retained.",
            Self::Io { .. } => "Settings could not be read or saved. Check directory permissions.",
        })
    }
}
impl std::error::Error for SettingsError {}
impl From<io::Error> for SettingsError {
    fn from(error: io::Error) -> Self {
        Self::Io {
            kind: format!("{:?}", error.kind()),
        }
    }
}

/// Publication succeeded even when the following directory sync failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum SaveOutcome {
    Saved,
    PublishedButUnsynced { kind: String },
}

pub fn settings_path() -> Result<PathBuf, SettingsError> {
    dirs::data_dir()
        .filter(|path| absolute_path(path))
        .map(|dir| dir.join("protonbuddy/settings.json"))
        .ok_or(SettingsError::DataDirectoryUnavailable)
}

pub(crate) fn absolute_path(path: &Path) -> bool {
    path.is_absolute()
        && !path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
}

/// Missing means defaults; malformed/unreadable is an explicit retained-file error.
pub fn load_checked(path: &Path) -> Result<AppSettings, SettingsError> {
    if !absolute_path(path) {
        return Err(SettingsError::InvalidPath);
    }
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| SettingsError::MalformedJson),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(AppSettings::default()),
        Err(error) => Err(error.into()),
    }
}

/// Compatibility reader. Callers needing save authority use `load_checked`.
pub fn load_from(path: &Path) -> AppSettings {
    match load_checked(path) {
        Ok(settings) => settings,
        Err(error) => {
            tracing::warn!(%error, "Settings unavailable; using read-only defaults");
            AppSettings::default()
        }
    }
}

pub fn load() -> AppSettings {
    match settings_path() {
        Ok(path) => load_from(&path),
        Err(error) => {
            tracing::warn!(%error, "Settings directory unavailable; using defaults");
            AppSettings::default()
        }
    }
}

/// Validate before staging; failure before rename leaves the old document intact.
pub fn save_to(path: &Path, settings: &AppSettings) -> Result<SaveOutcome, SettingsError> {
    if !absolute_path(path) || path.file_name().is_none() {
        return Err(SettingsError::InvalidPath);
    }
    match fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() => return Err(SettingsError::InvalidPath),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let previous = load_checked(path)?;
    super::validation::validate_changes(settings, Some(&previous))?;
    let parent = path.parent().ok_or(SettingsError::InvalidPath)?;
    fs::create_dir_all(parent)?;
    let directory = fs::File::open(parent)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(&mut staged, settings)
        .map_err(|_| SettingsError::MalformedJson)?;
    staged.flush()?;
    staged.as_file().sync_all()?;
    staged
        .persist(path)
        .map_err(|error| SettingsError::from(error.error))?;
    Ok(match directory.sync_all() {
        Ok(()) => SaveOutcome::Saved,
        Err(error) => SaveOutcome::PublishedButUnsynced {
            kind: format!("{:?}", error.kind()),
        },
    })
}

pub fn save(settings: &AppSettings) -> Result<SaveOutcome, SettingsError> {
    save_to(&settings_path()?, settings)
}
