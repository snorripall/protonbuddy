use super::StoreError;
use std::{
    fs::{self, DirBuilder, OpenOptions},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Component, Path, PathBuf},
};

/// Explicit XDG inputs make path policy testable without process-global changes.
/// # Errors
/// Refuses relative/traversing data roots; missing roots never fall back to cwd.
pub fn database_path(home: Option<&Path>, data_home: Option<&Path>) -> Result<PathBuf, StoreError> {
    let root = match data_home {
        Some(path) => path.to_owned(),
        None => home
            .ok_or(StoreError::DataDirectoryUnavailable)?
            .join(".local/share"),
    };
    if !normalized(&root) {
        return Err(StoreError::InvalidPath);
    }
    Ok(root.join("protonbuddy/protonbuddy.db"))
}

fn normalized(path: &Path) -> bool {
    path.is_absolute()
        && !path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
}

pub(super) fn prepare(path: &Path) -> Result<PathBuf, StoreError> {
    if !normalized(path) || path.file_name().is_none() {
        return Err(StoreError::InvalidPath);
    }
    let path: PathBuf = path.components().collect();
    // Check each component before creating anything. Never follow an existing link.
    let mut cursor = PathBuf::new();
    for part in path.components() {
        cursor.push(part);
        match fs::symlink_metadata(&cursor) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(StoreError::InvalidPath),
            Ok(meta) if cursor != path && !meta.is_dir() => return Err(StoreError::InvalidPath),
            Ok(meta) if cursor == path && !meta.is_file() => return Err(StoreError::InvalidPath),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    let parent = path.parent().ok_or(StoreError::InvalidPath)?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(parent)?;
    if fs::metadata(parent)?.permissions().mode() & 0o700 == 0o700 {
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(
            i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits())
                .map_err(|_| StoreError::InvalidPath)?,
        )
        .open(&path)?;
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    Ok(path)
}
