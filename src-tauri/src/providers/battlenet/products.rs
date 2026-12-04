//! Known Battle.net product UIDs → display name and exe candidates.

#[derive(Debug, Clone, Copy)]
pub struct ProductMeta {
    pub display_name: &'static str,
    /// Relative candidates under the install root, tried in order.
    /// `{flavor}` is replaced with the Agent flavor when present.
    pub exe_candidates: &'static [&'static str],
}

pub fn product_meta(uid: &str) -> Option<ProductMeta> {
    Some(match uid {
        "wowf" => ProductMeta {
            display_name: "World of Warcraft Forever",
            exe_candidates: &["{flavor}/Wow.exe", "_forever_/Wow.exe"],
        },
        "wow" => ProductMeta {
            display_name: "World of Warcraft",
            exe_candidates: &["{flavor}/Wow.exe", "_retail_/Wow.exe"],
        },
        "wow_classic" | "wow_classic_era" | "wowe1" => ProductMeta {
            display_name: "World of Warcraft Classic Era",
            exe_candidates: &["{flavor}/WowClassic.exe", "_classic_era_/WowClassic.exe"],
        },
        "wow_classic_ptr" | "wow_classic_beta" => ProductMeta {
            display_name: "World of Warcraft Classic Beta",
            exe_candidates: &["{flavor}/WowClassic.exe", "_classic_beta_/WowClassic.exe"],
        },
        "wow_anniversary" | "wowc" => ProductMeta {
            display_name: "World of Warcraft Classic Anniversary",
            exe_candidates: &["{flavor}/WowClassic.exe", "_anniversary_/WowClassic.exe"],
        },
        "d3" | "diablo3" => ProductMeta {
            display_name: "Diablo III",
            exe_candidates: &["Diablo III.exe", "x64/Diablo III.exe"],
        },
        "osi" | "diablo4" | "fen" => ProductMeta {
            display_name: "Diablo IV",
            exe_candidates: &["Diablo IV.exe"],
        },
        "hsb" | "hearthstone" => ProductMeta {
            display_name: "Hearthstone",
            exe_candidates: &["Hearthstone.exe"],
        },
        "pro" | "overwatch" | "prometheus" => ProductMeta {
            display_name: "Overwatch",
            exe_candidates: &["Overwatch.exe", "_retail_/Overwatch.exe"],
        },
        "s2" | "sc2" => ProductMeta {
            display_name: "StarCraft II",
            exe_candidates: &["StarCraft II.exe", "Support64/SC2Switcher_x64.exe"],
        },
        // Launcher / tooling — never treated as games.
        "agent" | "bna" | "battle.net" | "bdko" => return None,
        _ => return None,
    })
}

pub fn resolve_exe(
    install_root: &std::path::Path,
    flavor: Option<&str>,
    meta: &ProductMeta,
) -> Option<std::path::PathBuf> {
    for candidate in meta.exe_candidates {
        let relative = match flavor {
            Some(flavor) if candidate.contains("{flavor}") => {
                candidate.replace("{flavor}", flavor.trim_matches(|c| c == '/' || c == '\\'))
            }
            _ if candidate.contains("{flavor}") => continue,
            _ => candidate.to_string(),
        };
        let path = install_root.join(relative.replace('\\', "/"));
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn forever_prefers_flavor_exe() {
        let dir = tempdir().unwrap();
        let forever = dir.path().join("_forever_");
        fs::create_dir_all(&forever).unwrap();
        let exe = forever.join("Wow.exe");
        fs::write(&exe, b"mz").unwrap();
        let meta = product_meta("wowf").unwrap();
        assert_eq!(resolve_exe(dir.path(), Some("_forever_"), &meta), Some(exe));
    }
}
