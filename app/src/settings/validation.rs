use super::{AppSettings, SettingsError, persistence::absolute_path};
use crate::steam::context::SteamContext;
use std::path::Path;

pub fn validate(settings: &AppSettings) -> Result<(), SettingsError> {
    validate_changes(settings, None)
}

pub(super) fn validate_changes(
    settings: &AppSettings,
    previous: Option<&AppSettings>,
) -> Result<(), SettingsError> {
    if !endpoint_valid(&settings.telemetry_endpoint) || !endpoint_valid(&settings.api_endpoint) {
        return Err(SettingsError::InvalidEndpoint);
    }
    if let Some(version) = &settings.skipped_update_version
        && !skipped_update_version_valid(version)
    {
        return Err(SettingsError::InvalidSkippedUpdateVersion);
    }
    if let Some(root) = &settings.selected_steam_root {
        let unchanged =
            previous.is_some_and(|saved| saved.selected_steam_root.as_ref() == Some(root));
        if !absolute_path(root) || (!unchanged && SteamContext::open(root).is_err()) {
            return Err(SettingsError::InvalidSelectedRoot);
        }
    }
    if let Some(compat) = &settings.battlenet_compat_data {
        let unchanged =
            previous.is_some_and(|saved| saved.battlenet_compat_data.as_ref() == Some(compat));
        if !absolute_path(compat) || (!unchanged && !compat.join("pfx").is_dir()) {
            return Err(SettingsError::InvalidOverride);
        }
    }
    for (index, entry) in settings.prefix_overrides.iter().enumerate() {
        if !absolute_path(entry.installation.root())
            || !absolute_path(&entry.library_root)
            || !absolute_path(&entry.pfx)
            || entry.app_id.parse::<std::num::NonZeroU32>().is_err()
            || settings.prefix_overrides[..index].iter().any(|previous| {
                previous.installation == entry.installation
                    && previous.library_root == entry.library_root
                    && previous.app_id == entry.app_id
            })
        {
            return Err(SettingsError::InvalidOverride);
        }
        // Unchanged choices are retained data, not fresh filesystem authority.
        if previous.is_some_and(|saved| saved.prefix_overrides.contains(entry)) {
            continue;
        }
        let context = SteamContext::open(entry.installation.root())
            .map_err(|_| SettingsError::InvalidOverride)?;
        if context.installation != entry.installation
            || !pfx_valid(&entry.pfx)
            || !context
                .libraries
                .iter()
                .any(|library| library.id.root == entry.library_root)
        {
            return Err(SettingsError::InvalidOverride);
        }
    }
    Ok(())
}

pub(crate) fn pfx_valid(path: &Path) -> bool {
    absolute_path(path) && std::fs::read_dir(path.join("drive_c")).is_ok()
}

/// Accept labels like `0.1.2` or `0.1.0-alpha.1` — never a leading `v`, paths, or whitespace.
fn skipped_update_version_valid(version: &str) -> bool {
    if version.is_empty()
        || version.starts_with('v')
        || version.starts_with('V')
        || !version.is_ascii()
        || version
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
        || version.contains(['/', '\\', '@', '?', '#', ':'])
    {
        return false;
    }
    version
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+' | b'_'))
}

fn endpoint_valid(endpoint: &str) -> bool {
    if !endpoint.is_ascii()
        || endpoint
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
        || endpoint.contains(['@', '\\', '?', '#'])
    {
        return false;
    }
    let (scheme, rest) = match endpoint.split_once("://") {
        Some(parts) => parts,
        None => return false,
    };
    let authority = rest.split('/').next().unwrap_or_default();
    let (host, port) = if let Some(ipv6) = authority.strip_prefix('[') {
        let (host, port) = match ipv6.split_once(']') {
            Some((host, "")) => (host, None),
            Some((host, tail)) => match tail.strip_prefix(':') {
                Some(port) => (host, Some(port)),
                None => return false,
            },
            None => return false,
        };
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return false;
        }
        (host, port)
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    if port.is_some_and(|port| port.parse::<std::num::NonZeroU16>().is_err()) {
        return false;
    }
    let ip = host.parse::<std::net::IpAddr>();
    let host_valid = ip.is_ok()
        || (!host.is_empty()
            && host.split('.').all(|label| {
                !label.is_empty()
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            }));
    host_valid
        && match scheme {
            "https" => true,
            "http" => host == "localhost" || ip.is_ok_and(|ip| ip.is_loopback()),
            _ => false,
        }
}
