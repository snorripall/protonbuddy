//! Minimal Agent `product.db` protobuf reader (only fields needed for indexing).

use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductInstall {
    pub uid: String,
    pub family: Option<String>,
    pub install_path: String,
    pub flavor: Option<String>,
}

/// Parse Agent product.db bytes into product install records.
pub fn parse_product_db(bytes: &[u8]) -> Result<Vec<ProductInstall>, String> {
    let mut installs = Vec::new();
    let mut cursor = 0;
    while cursor < bytes.len() {
        let (key, next) = read_varint(bytes, cursor)?;
        cursor = next;
        let field = (key >> 3) as u32;
        let wire = (key & 0x7) as u8;
        match (field, wire) {
            (1, 2) => {
                let (len, next) = read_varint(bytes, cursor)?;
                cursor = next;
                let end = cursor
                    .checked_add(len)
                    .filter(|end| *end <= bytes.len())
                    .ok_or_else(|| "product.db truncated product message".to_string())?;
                if let Some(install) = parse_product_install(&bytes[cursor..end])? {
                    installs.push(install);
                }
                cursor = end;
            }
            (_, 0) => {
                let (_, next) = read_varint(bytes, cursor)?;
                cursor = next;
            }
            (_, 1) => {
                cursor = cursor
                    .checked_add(8)
                    .filter(|end| *end <= bytes.len())
                    .ok_or_else(|| "product.db truncated fixed64".to_string())?;
            }
            (_, 5) => {
                cursor = cursor
                    .checked_add(4)
                    .filter(|end| *end <= bytes.len())
                    .ok_or_else(|| "product.db truncated fixed32".to_string())?;
            }
            (_, 2) => {
                let (len, next) = read_varint(bytes, cursor)?;
                cursor = next
                    .checked_add(len)
                    .filter(|end| *end <= bytes.len())
                    .ok_or_else(|| "product.db truncated bytes".to_string())?;
            }
            _ => return Err(format!("unsupported product.db wire type {wire}")),
        }
    }
    Ok(installs)
}

fn parse_product_install(bytes: &[u8]) -> Result<Option<ProductInstall>, String> {
    let mut uid = None;
    let mut family = None;
    let mut install_path = None;
    let mut flavor = None;
    let mut cursor = 0;
    while cursor < bytes.len() {
        let (key, next) = read_varint(bytes, cursor)?;
        cursor = next;
        let field = (key >> 3) as u32;
        let wire = (key & 0x7) as u8;
        match (field, wire) {
            (1, 2) => {
                let (value, next) = read_string(bytes, cursor)?;
                cursor = next;
                uid = Some(value);
            }
            (2, 2) => {
                let (value, next) = read_string(bytes, cursor)?;
                cursor = next;
                family = Some(value);
            }
            (3, 2) => {
                let (len, next) = read_varint(bytes, cursor)?;
                cursor = next;
                let end = cursor
                    .checked_add(len)
                    .filter(|end| *end <= bytes.len())
                    .ok_or_else(|| "product.db truncated install settings".to_string())?;
                let (path, flav) = parse_install_settings(&bytes[cursor..end])?;
                install_path = path;
                flavor = flav;
                cursor = end;
            }
            (_, 0) => {
                let (_, next) = read_varint(bytes, cursor)?;
                cursor = next;
            }
            (_, 1) => {
                cursor = cursor
                    .checked_add(8)
                    .filter(|end| *end <= bytes.len())
                    .ok_or_else(|| "product.db truncated fixed64".to_string())?;
            }
            (_, 5) => {
                cursor = cursor
                    .checked_add(4)
                    .filter(|end| *end <= bytes.len())
                    .ok_or_else(|| "product.db truncated fixed32".to_string())?;
            }
            (_, 2) => {
                let (len, next) = read_varint(bytes, cursor)?;
                cursor = next
                    .checked_add(len)
                    .filter(|end| *end <= bytes.len())
                    .ok_or_else(|| "product.db truncated bytes".to_string())?;
            }
            _ => return Err(format!("unsupported install wire type {wire}")),
        }
    }
    let (Some(uid), Some(install_path)) = (uid, install_path) else {
        return Ok(None);
    };
    if install_path.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(ProductInstall {
        uid,
        family,
        install_path,
        flavor,
    }))
}

fn parse_install_settings(bytes: &[u8]) -> Result<(Option<String>, Option<String>), String> {
    let mut path = None;
    let mut flavor = None;
    let mut cursor = 0;
    while cursor < bytes.len() {
        let (key, next) = read_varint(bytes, cursor)?;
        cursor = next;
        let field = (key >> 3) as u32;
        let wire = (key & 0x7) as u8;
        match (field, wire) {
            (1, 2) => {
                let (value, next) = read_string(bytes, cursor)?;
                cursor = next;
                path = Some(value);
            }
            (13, 2) => {
                let (value, next) = read_string(bytes, cursor)?;
                cursor = next;
                if !value.is_empty() {
                    flavor = Some(value);
                }
            }
            (_, 0) => {
                let (_, next) = read_varint(bytes, cursor)?;
                cursor = next;
            }
            (_, 1) => {
                cursor = cursor
                    .checked_add(8)
                    .filter(|end| *end <= bytes.len())
                    .ok_or_else(|| "product.db truncated fixed64".to_string())?;
            }
            (_, 5) => {
                cursor = cursor
                    .checked_add(4)
                    .filter(|end| *end <= bytes.len())
                    .ok_or_else(|| "product.db truncated fixed32".to_string())?;
            }
            (_, 2) => {
                let (len, next) = read_varint(bytes, cursor)?;
                cursor = next
                    .checked_add(len)
                    .filter(|end| *end <= bytes.len())
                    .ok_or_else(|| "product.db truncated bytes".to_string())?;
            }
            _ => return Err(format!("unsupported settings wire type {wire}")),
        }
    }
    Ok((path, flavor))
}

fn read_string(bytes: &[u8], cursor: usize) -> Result<(String, usize), String> {
    let (len, next) = read_varint(bytes, cursor)?;
    let end = next
        .checked_add(len)
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| "product.db truncated string".to_string())?;
    let text = std::str::from_utf8(&bytes[next..end])
        .map_err(|_| "product.db string was not utf-8".to_string())?
        .to_string();
    Ok((text, end))
}

fn read_varint(bytes: &[u8], mut cursor: usize) -> Result<(usize, usize), String> {
    let mut value = 0usize;
    let mut shift = 0;
    loop {
        let byte = *bytes
            .get(cursor)
            .ok_or_else(|| "product.db truncated varint".to_string())?;
        cursor += 1;
        value |= ((byte & 0x7f) as usize) << shift;
        if byte & 0x80 == 0 {
            return Ok((value, cursor));
        }
        shift += 7;
        if shift > 63 {
            return Err("product.db varint overflow".to_string());
        }
    }
}

/// Map a Wine/Windows path through a Proton prefix `dosdevices` directory.
pub fn resolve_windows_path(prefix_pfx: &Path, windows_path: &str) -> Option<PathBuf> {
    let trimmed = windows_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = trimmed.replace('\\', "/");
    let (drive, rest) = match normalized.split_once(':') {
        Some((drive, rest)) if drive.len() == 1 => {
            (drive.to_ascii_lowercase(), rest.trim_start_matches('/'))
        }
        _ => return sanitize_absolute(PathBuf::from(normalized)),
    };
    let dos = prefix_pfx.join("dosdevices").join(format!("{drive}:"));
    let target = std::fs::read_link(&dos)
        .or_else(|_| Ok::<_, std::io::Error>(dos.clone()))
        .ok()?;
    let base = if target.is_absolute() {
        target
    } else {
        prefix_pfx.join("dosdevices").join(target)
    };
    let resolved = if rest.is_empty() {
        base
    } else {
        base.join(rest)
    };
    sanitize_absolute(resolved)
}

fn sanitize_absolute(path: PathBuf) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    if path
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return None;
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parses_fixture_product_db() {
        let bytes = fs::read("tests/fixtures/battlenet/product.db").expect("fixture");
        let installs = parse_product_db(&bytes).expect("parse");
        let wowf = installs.iter().find(|p| p.uid == "wowf").expect("wowf");
        assert_eq!(wowf.install_path, "Z:/pb_fx/World of Warcraft");
        assert_eq!(wowf.flavor.as_deref(), Some("_forever_"));
        assert!(installs.iter().any(|p| p.uid == "wow"));
        // Scrubbed fixture uses Battle.net product uid `battle.net` with family `bna`
        // (launcher uids are filtered later by `product_meta`).
        let battle = installs
            .iter()
            .find(|p| p.uid == "battle.net")
            .expect("battle.net");
        assert_eq!(battle.family.as_deref(), Some("bna"));
        assert_eq!(battle.install_path, "Z:/pb_fx/Battle.net");
    }

    #[test]
    fn maps_z_drive_through_dosdevices() {
        let dir = tempfile::tempdir().unwrap();
        let pfx = dir.path().join("pfx");
        let dos = pfx.join("dosdevices");
        fs::create_dir_all(&dos).unwrap();
        std::os::unix::fs::symlink("/", dos.join("z:")).unwrap();
        let resolved = resolve_windows_path(&pfx, "Z:/pb_fx/World of Warcraft").expect("resolve");
        assert_eq!(resolved, PathBuf::from("/pb_fx/World of Warcraft"));
    }
}
