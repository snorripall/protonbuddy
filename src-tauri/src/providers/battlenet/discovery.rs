//! Locate Battle.net Proton prefixes and index installed games.

use super::PROVIDER_ID;
use super::product_db::{parse_product_db, resolve_windows_path};
use super::products::{product_meta, resolve_exe};
use crate::providers::ExternalGame;
use crate::steam::context::SteamContext;
use std::fs;
use std::path::{Path, PathBuf};

const PRODUCT_DB_REL: &str = "pfx/drive_c/ProgramData/Battle.net/Agent/product.db";

pub fn discover(override_compat: Option<&Path>) -> Vec<ExternalGame> {
    let Ok(Some(context)) = SteamContext::current() else {
        return match override_compat {
            Some(compat) => games_from_compat(compat, None),
            None => Vec::new(),
        };
    };

    let mut candidates: Vec<(PathBuf, Option<String>)> = Vec::new();
    if let Some(compat) = override_compat {
        candidates.push((compat.to_path_buf(), None));
    }

    let shortcut_appids = battle_net_shortcut_appids(&context);
    for app_id in &shortcut_appids {
        let compat = context
            .installation
            .root()
            .join("steamapps/compatdata")
            .join(app_id);
        if compat.join("pfx").is_dir() {
            candidates.push((compat, Some(app_id.clone())));
        }
    }

    for library in &context.libraries {
        let compat_root = library.id.root.join("steamapps/compatdata");
        let Ok(entries) = fs::read_dir(&compat_root) else {
            continue;
        };
        for entry in entries.flatten() {
            let compat = entry.path();
            let db = compat.join(PRODUCT_DB_REL);
            if db.is_file() {
                let app_id = entry.file_name().to_string_lossy().into_owned();
                candidates.push((compat, Some(app_id)));
            }
        }
    }

    // Prefer shortcut-linked prefixes, then first that yields games.
    candidates.sort_by(|a, b| {
        let a_linked = a.1.as_ref().is_some_and(|id| shortcut_appids.contains(id));
        let b_linked = b.1.as_ref().is_some_and(|id| shortcut_appids.contains(id));
        b_linked.cmp(&a_linked).then_with(|| a.0.cmp(&b.0))
    });

    let mut seen = std::collections::BTreeSet::new();
    let mut games = Vec::new();
    for (compat, app_id) in candidates {
        if !seen.insert(compat.clone()) {
            continue;
        }
        for game in games_from_compat(&compat, app_id.as_deref()) {
            if games
                .iter()
                .any(|existing: &ExternalGame| existing.id == game.id)
            {
                continue;
            }
            games.push(game);
        }
        // Once we have at least one launchable game from a preferred prefix, keep
        // scanning other prefixes only for UIDs we have not seen yet (already handled).
    }
    games
}

fn games_from_compat(compat: &Path, prefix_app_id: Option<&str>) -> Vec<ExternalGame> {
    let db_path = compat.join(PRODUCT_DB_REL);
    let Ok(bytes) = fs::read(&db_path) else {
        return Vec::new();
    };
    let Ok(installs) = parse_product_db(&bytes) else {
        return Vec::new();
    };
    let pfx = compat.join("pfx");
    let mut games = Vec::new();
    for install in installs {
        let Some(meta) = product_meta(&install.uid) else {
            continue;
        };
        let Some(root) = resolve_windows_path(&pfx, &install.install_path) else {
            continue;
        };
        if !root.is_dir() {
            continue;
        }
        let Some(exe) = resolve_exe(&root, install.flavor.as_deref(), &meta) else {
            continue;
        };
        games.push(ExternalGame {
            id: format!("{PROVIDER_ID}:{}", install.uid.to_ascii_lowercase()),
            provider: PROVIDER_ID.to_string(),
            name: meta.display_name.to_string(),
            install_path: root,
            exe_path: exe,
            uid: install.uid.to_ascii_lowercase(),
            prefix_steam_app_id: prefix_app_id.map(str::to_owned),
            compat_data: compat.to_path_buf(),
        });
    }
    games
}

/// Read-only scan of binary `shortcuts.vdf` for Battle.net Launcher entries.
fn battle_net_shortcut_appids(context: &SteamContext) -> Vec<String> {
    let userdata = context.installation.root().join("userdata");
    let Ok(users) = fs::read_dir(&userdata) else {
        return Vec::new();
    };
    let mut appids = Vec::new();
    for user in users.flatten() {
        let shortcuts = user.path().join("config/shortcuts.vdf");
        let Ok(bytes) = fs::read(&shortcuts) else {
            continue;
        };
        for app_id in appids_for_battle_net_launcher(&bytes) {
            if !appids.contains(&app_id) {
                appids.push(app_id);
            }
        }
    }
    appids
}

fn appids_for_battle_net_launcher(bytes: &[u8]) -> Vec<String> {
    // Binary VDF maps: \x02appid\x00<u32 LE> … \x01Exe\x00"<path>"\x00
    let mut appids = Vec::new();
    let mut cursor = 0;
    while cursor + 10 < bytes.len() {
        let Some(rel) = find_subslice(&bytes[cursor..], b"\x02appid\x00") else {
            break;
        };
        let appid_at = cursor + rel;
        let value_at = appid_at + 7;
        if value_at + 4 > bytes.len() {
            break;
        }
        let app_id = u32::from_le_bytes([
            bytes[value_at],
            bytes[value_at + 1],
            bytes[value_at + 2],
            bytes[value_at + 3],
        ]);
        // Look ahead within this shortcut entry for Exe string.
        let search_end = (value_at + 512).min(bytes.len());
        let region = &bytes[value_at..search_end];
        if let Some(exe_rel) = find_subslice(region, b"\x01Exe\x00") {
            let exe_start = exe_rel + 5;
            if let Some(end) = region[exe_start..].iter().position(|&b| b == 0) {
                let exe =
                    String::from_utf8_lossy(&region[exe_start..exe_start + end]).to_lowercase();
                if exe.contains("battle.net launcher.exe") {
                    appids.push(app_id.to_string());
                }
            }
        }
        cursor = value_at + 4;
    }
    appids
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_battle_net_appid_from_shortcuts_blob() {
        // Minimal binary VDF fragment matching Steam's shortcuts layout.
        // Paths are synthetic fixture placeholders — never real host install roots.
        const FAKE_APPID: u32 = 4_242_424_242;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"\x00shortcuts\x00");
        bytes.extend_from_slice(b"\x000\x00");
        bytes.extend_from_slice(b"\x02appid\x00");
        bytes.extend_from_slice(&FAKE_APPID.to_le_bytes());
        bytes.extend_from_slice(b"\x01AppName\x00Battle.net\x00");
        bytes.extend_from_slice(
            b"\x01Exe\x00\"/tmp/fixtures/battlenet/Battle.net/Battle.net Launcher.exe\"\x00",
        );
        bytes.extend_from_slice(b"\x08\x08");
        let ids = appids_for_battle_net_launcher(&bytes);
        assert_eq!(ids, vec![FAKE_APPID.to_string()]);
    }
}
