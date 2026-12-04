use anyhow::Result;
use keyvalues_serde::to_string;
use serde::de::DeserializeOwned;
use std::fs;
use std::path::Path;

fn tolerant_from_str<T: DeserializeOwned>(s: &str) -> Result<T, keyvalues_serde::Error> {
    let s = s.trim();
    match keyvalues_serde::from_str(s) {
        Ok(t) => Ok(t),
        Err(_) => {
            let mut s_trim = s;
            loop {
                s_trim = &s_trim[..s_trim.len().saturating_sub(1)];
                if s_trim.is_empty() {
                    return Err(keyvalues_serde::Error::TrailingTokens);
                }
                if let Ok(t) = keyvalues_serde::from_str(s_trim) {
                    return Ok(t);
                }
            }
        }
    }
}

pub fn parse_vdf<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let data = fs::read_to_string(path)?;
    Ok(tolerant_from_str(&data)?)
}

/// Write raw VDF text with the same backup/atomic semantics as `write_vdf`.
/// Needed for callers that already hold serialized VDF text (e.g. launch-option
/// string surgery) — `write_vdf` would re-serialize the String as a VDF value.
pub fn write_vdf_text(text: &str, path: &Path) -> Result<()> {
    let backup_path = path.with_extension("vdf.bak");

    if backup_path.exists() {
        let old_backup_path = path.with_extension("vdf.bak.old");
        fs::rename(&backup_path, old_backup_path)?;
    }

    if path.exists() {
        fs::copy(path, &backup_path)?;
    }

    let parent_dir = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("No parent directory"))?;
    let mut temp_file = tempfile::NamedTempFile::new_in(parent_dir)?;
    std::io::Write::write_all(&mut temp_file, text.as_bytes())?;
    temp_file.persist(path)?;

    Ok(())
}

pub fn write_vdf<T: serde::Serialize>(data: &T, path: &Path) -> Result<()> {
    let backup_path = path.with_extension("vdf.bak");

    // Handle existing backup
    if backup_path.exists() {
        let old_backup_path = path.with_extension("vdf.bak.old");
        fs::rename(&backup_path, old_backup_path)?;
    }

    // Create backup if original exists
    if path.exists() {
        fs::copy(path, &backup_path)?;
    }

    let vdf_text = to_string(data)?;

    // Atomic write using temp file
    let parent_dir = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("No parent directory"))?;
    let mut temp_file = tempfile::NamedTempFile::new_in(parent_dir)?;
    std::io::Write::write_all(&mut temp_file, vdf_text.as_bytes())?;
    temp_file.persist(path)?;

    Ok(())
}
