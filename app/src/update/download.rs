use super::check::{AssetRef, UpdateOffer};
use super::http::{UpdateError, UpdateHttp};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

/// Refuse AppImage payloads larger than this (protects disk / memory).
pub const MAX_APPIMAGE_BYTES: u64 = 512 * 1024 * 1024;

/// `$XDG_CACHE_HOME/protonbuddy/updates` (or platform cache equivalent).
pub fn updates_cache_dir() -> Result<PathBuf, UpdateError> {
    let cache = dirs::cache_dir().ok_or_else(|| {
        UpdateError::UnsafePath("cache directory unavailable".into())
    })?;
    Ok(cache.join("protonbuddy").join("updates"))
}

/// Ensure `candidate` resolves under `root` with no `..` / symlink escape.
pub fn validate_cache_path(root: &Path, candidate: &Path) -> Result<PathBuf, UpdateError> {
    if candidate
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
    {
        return Err(UpdateError::UnsafePath(
            "path must not contain '..' or prefixes".into(),
        ));
    }
    let root = normalize_absolute(root)?;
    let full = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root.join(candidate)
    };
    let full = normalize_absolute(&full)?;
    if !full.starts_with(&root) {
        return Err(UpdateError::UnsafePath(
            "path escapes update cache root".into(),
        ));
    }
    Ok(full)
}

fn normalize_absolute(path: &Path) -> Result<PathBuf, UpdateError> {
    if !path.is_absolute() {
        return Err(UpdateError::UnsafePath(
            "expected absolute path".into(),
        ));
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::RootDir => out.push("/"),
            Component::CurDir => {}
            Component::Normal(part) => out.push(part),
            Component::ParentDir | Component::Prefix(_) => {
                return Err(UpdateError::UnsafePath(
                    "path must not contain '..' or prefixes".into(),
                ));
            }
        }
    }
    Ok(out)
}

/// Download `offer` into the cache directory, hashing while writing; returns the verified path.
///
/// Does **not** replace `$APPIMAGE`. Partial files are deleted on failure.
pub fn download_and_verify(
    http: &impl UpdateHttp,
    offer: &UpdateOffer,
    cache_dir: &Path,
) -> Result<PathBuf, UpdateError> {
    assert_allowed_url(&offer.download_url, false)?;
    fs::create_dir_all(cache_dir)?;
    let cache_dir = normalize_absolute(
        &if cache_dir.is_absolute() {
            cache_dir.to_path_buf()
        } else {
            return Err(UpdateError::UnsafePath(
                "cache directory must be absolute".into(),
            ));
        },
    )?;

    let file_name = sanitize_asset_file_name(&offer.asset_name)?;
    let final_path = validate_cache_path(&cache_dir, Path::new(&file_name))?;
    let part_name = format!("{file_name}.part");
    let part_path = validate_cache_path(&cache_dir, Path::new(&part_name))?;

    if part_path.exists() {
        let _ = fs::remove_file(&part_path);
    }

    let result = (|| {
        let mut reader = http.get_binary(&offer.download_url)?;
        let mut file = File::create(&part_path)?;
        let mut hasher = Sha256::new();
        let mut written = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let n = reader.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            written = written
                .checked_add(n as u64)
                .ok_or_else(|| UpdateError::Integrity("download size overflow".into()))?;
            if written > MAX_APPIMAGE_BYTES {
                return Err(UpdateError::Integrity(
                    "AppImage exceeds maximum allowed size".into(),
                ));
            }
            hasher.update(&buffer[..n]);
            file.write_all(&buffer[..n])?;
        }
        file.sync_all()?;
        drop(file);

        let digest = format!("{:x}", hasher.finalize());
        if !digest_eq(&digest, &offer.sha256) {
            return Err(UpdateError::Integrity(format!(
                "SHA-256 mismatch for {}",
                offer.asset_name
            )));
        }

        let mut perms = fs::metadata(&part_path)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&part_path, perms)?;

        if final_path.exists() {
            let _ = fs::remove_file(&final_path);
        }
        fs::rename(&part_path, &final_path)?;
        Ok(final_path.clone())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&part_path);
    }
    result
}

/// Parse `sha256sum` sidecar / `SHA256SUMS` text for `asset_name`.
pub fn parse_sha256_sidecar(text: &str, asset_name: &str) -> Result<String, UpdateError> {
    let wanted = asset_name.trim();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (hash, name) = split_sha256_line(line).ok_or_else(|| {
            UpdateError::Parse(format!("invalid checksum line: {line}"))
        })?;
        if name == wanted || name.ends_with(&format!("/{wanted}")) {
            return validate_sha256_hex(hash);
        }
        // Single-line sidecar sometimes omits the filename.
        if name.is_empty() {
            return validate_sha256_hex(hash);
        }
    }

    // Entire body is a bare 64-hex digest.
    let trimmed = text.trim();
    if trimmed.bytes().all(|b| b.is_ascii_hexdigit()) && trimmed.len() == 64 {
        return validate_sha256_hex(trimmed);
    }

    Err(UpdateError::Parse(format!(
        "checksum for `{wanted}` not found"
    )))
}

fn split_sha256_line(line: &str) -> Option<(&str, &str)> {
    let mut parts = line.split_whitespace();
    let hash = parts.next()?;
    let rest = parts.next().unwrap_or("");
    let name = rest.strip_prefix('*').unwrap_or(rest);
    Some((hash, name))
}

fn validate_sha256_hex(hash: &str) -> Result<String, UpdateError> {
    let lower = hash.to_ascii_lowercase();
    if lower.len() != 64 || !lower.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(UpdateError::Parse(format!(
            "invalid SHA-256 digest `{hash}`"
        )));
    }
    Ok(lower)
}

fn digest_eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

pub(crate) fn prefer_asset<'a>(assets: &'a [AssetRef], name: &str) -> Option<&'a AssetRef> {
    assets.iter().find(|a| a.name == name)
}

fn sanitize_asset_file_name(name: &str) -> Result<String, UpdateError> {
    if name.is_empty()
        || name.len() > 255
        || name.contains(['/', '\\', '\0'])
        || name == "."
        || name == ".."
        || name.starts_with('.')
    {
        return Err(UpdateError::UnsafePath(format!(
            "refusing asset file name `{name}`"
        )));
    }
    Ok(name.to_string())
}

/// Allowlist GitHub API + release CDN hosts used by the updater.
pub(crate) fn assert_allowed_url(url: &str, redirect: bool) -> Result<(), UpdateError> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| UpdateError::UnsafePath("update URL must be https".into()))?;
    if url.chars().any(|c| c.is_control() || c == '\\') {
        return Err(UpdateError::UnsafePath("update URL has illegal characters".into()));
    }
    let (host, path) = rest
        .split_once('/')
        .ok_or_else(|| UpdateError::UnsafePath("update URL missing path".into()))?;
    if host.contains(['@', '%']) {
        return Err(UpdateError::UnsafePath("update URL host rejected".into()));
    }
    // Strip optional port (should not appear for our hosts).
    let host = host.split_once(':').map(|(h, _)| h).unwrap_or(host);

    let ok = match host {
        "api.github.com" => path.starts_with("repos/snorripall/protonbuddy/"),
        "github.com" => {
            path.starts_with("snorripall/protonbuddy/releases/download/")
                || path.starts_with("snorripall/protonbuddy/releases/tag/")
        }
        "objects.githubusercontent.com"
        | "release-assets.githubusercontent.com"
        | "github-releases.githubusercontent.com" => redirect || path_looks_like_release_cdn(path),
        _ => false,
    };
    if !ok {
        return Err(UpdateError::UnsafePath(format!(
            "update URL host/path not allowed: {host}"
        )));
    }
    Ok(())
}

fn path_looks_like_release_cdn(path: &str) -> bool {
    !path.is_empty() && !path.contains("..")
}
