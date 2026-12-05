use super::check::UpdateOffer;
use super::download::download_and_verify;
use super::http::{UpdateError, UpdateHttp};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Download, verify, and atomically replace `appimage_path` with the offered asset.
///
/// Call only after explicit user consent. Never invoked by [`super::check_for_update`].
pub fn apply_appimage_update(
    http: &impl UpdateHttp,
    offer: &UpdateOffer,
    appimage_path: &Path,
    cache_dir: &Path,
) -> Result<(), UpdateError> {
    if !offer.channel.can_self_update() {
        return Err(UpdateError::NotApplicable(format!(
            "install channel `{}` cannot self-update",
            offer.channel.as_str()
        )));
    }
    let Some(target) = offer.channel.apply_target() else {
        return Err(UpdateError::NotApplicable(
            "no writable AppImage apply target".into(),
        ));
    };
    if target != appimage_path {
        return Err(UpdateError::NotApplicable(
            "apply target does not match offered channel path".into(),
        ));
    }

    let verified = download_and_verify(http, offer, cache_dir)?;
    apply_verified_appimage(&verified, appimage_path)?;
    Ok(())
}

/// Replace `appimage_path` with an already-verified file via write-beside + rename.
///
/// Re-checks SHA-256 is not repeated here; caller must pass a path produced by
/// [`download_and_verify`] (or equivalent). Still refuses non-files and path tricks.
pub fn apply_verified_appimage(verified: &Path, appimage_path: &Path) -> Result<(), UpdateError> {
    if !verified.is_file() {
        return Err(UpdateError::Integrity(
            "verified AppImage path is not a regular file".into(),
        ));
    }
    if appimage_path
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(UpdateError::UnsafePath(
            "AppImage path must not contain '..'".into(),
        ));
    }
    if !appimage_path.is_absolute() {
        return Err(UpdateError::UnsafePath(
            "AppImage path must be absolute".into(),
        ));
    }

    let parent = appimage_path.parent().ok_or_else(|| {
        UpdateError::UnsafePath("AppImage path has no parent directory".into())
    })?;
    fs::create_dir_all(parent)?;

    let file_name = appimage_path
        .file_name()
        .ok_or_else(|| UpdateError::UnsafePath("AppImage path has no file name".into()))?;
    let mut staging_name = file_name.to_os_string();
    staging_name.push(".new");
    let staging = parent.join(staging_name);

    if staging.exists() {
        let _ = fs::remove_file(&staging);
    }

    // Copy verified bytes to a sibling staging file, then rename over the target.
    {
        let mut input = File::open(verified)?;
        let mut output = File::create(&staging)?;
        let mut hasher = Sha256::new();
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hasher.update(&buffer[..n]);
            output.write_all(&buffer[..n])?;
        }
        output.sync_all()?;
        // Keep the digest for a light corruption-during-copy check against verified file.
        let copied = format!("{:x}", hasher.finalize());
        let expected = file_sha256(verified)?;
        if copied != expected {
            let _ = fs::remove_file(&staging);
            return Err(UpdateError::Integrity(
                "staging copy digest mismatch".into(),
            ));
        }
    }

    let mut perms = fs::metadata(&staging)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&staging, perms)?;

    // Atomic replace on the same filesystem. Running AppImage keeps the old inode.
    match fs::rename(&staging, appimage_path) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = fs::remove_file(&staging);
            Err(UpdateError::Io(err))
        }
    }
}

fn file_sha256(path: &Path) -> Result<String, UpdateError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

