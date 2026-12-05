//! Local compositor / session context for fact matching.
//!
//! Detection is **local-only**. Values live on [`crate::models::SystemInfo`] for
//! in-app warnings; they are not added to anonymous telemetry payloads.
//!
//! # How context is supplied
//!
//! 1. **Auto (default):** [`detect_compositor`] reads, in order:
//!    - `PROTONBUDDY_COMPOSITOR` (explicit override for tests / debugging)
//!    - `XDG_CURRENT_DESKTOP` (colon-separated list; first known token wins)
//!    - `XDG_SESSION_DESKTOP`
//!    - `DESKTOP_SESSION`
//! 2. **Structured:** callers pass [`HostContext`] built from `SystemInfo`
//!    (`compositor`, `gpu_vendor`, `distro`) into matching APIs.
//! 3. **Tests / policy:** construct `HostContext` directly without touching env.

use crate::models::SystemInfo;

const KNOWN_COMPOSITORS: &[&str] = &[
    "niri",
    "hyprland",
    "sway",
    "kwin",
    "gnome",
    "gnome-shell",
    "plasma",
    "wayland",
    "x11",
    "i3",
    "river",
    "cosmic",
    "labwc",
    "wayfire",
];

/// Host dimensions used to match curated facts. All fields are optional.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostContext {
    pub compositor: Option<String>,
    pub desktop: Option<String>,
    pub gpu: Option<String>,
    pub distro: Option<String>,
}

impl HostContext {
    pub fn from_system(info: &SystemInfo) -> Self {
        Self {
            compositor: info.compositor.clone(),
            desktop: info.compositor.clone(),
            gpu: info
                .gpu_vendor
                .as_ref()
                .map(|v| normalize_token(v)),
            distro: Some(normalize_token(&info.distro)),
        }
    }
}

/// Detect the active compositor token for local fact matching.
pub fn detect_compositor() -> Option<String> {
    if let Ok(override_value) = std::env::var("PROTONBUDDY_COMPOSITOR") {
        let token = normalize_token(&override_value);
        if !token.is_empty() {
            return Some(token);
        }
    }
    for key in ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP", "DESKTOP_SESSION"] {
        if let Ok(raw) = std::env::var(key)
            && let Some(token) = first_known_token(&raw)
        {
            return Some(token);
        }
    }
    // Fall back to the first colon/comma segment even if unknown.
    for key in ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP", "DESKTOP_SESSION"] {
        if let Ok(raw) = std::env::var(key) {
            let token = normalize_token(raw.split([':', ',', ';']).next().unwrap_or(""));
            if !token.is_empty() {
                return Some(token);
            }
        }
    }
    None
}

fn first_known_token(raw: &str) -> Option<String> {
    for part in raw.split([':', ',', ';']) {
        let token = normalize_token(part);
        if KNOWN_COMPOSITORS.iter().any(|known| *known == token) {
            return Some(token);
        }
    }
    None
}

pub(crate) fn normalize_token(value: &str) -> String {
    value
        .trim()
        .to_ascii_lowercase()
        .replace([' ', '_'], "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_folds_case_and_separators() {
        assert_eq!(normalize_token(" Hypr Land "), "hypr-land");
        assert_eq!(normalize_token("NVIDIA"), "nvidia");
    }

    #[test]
    fn known_token_picked_from_colon_list() {
        assert_eq!(
            first_known_token("ubuntu:GNOME").as_deref(),
            Some("gnome")
        );
        assert_eq!(first_known_token("niri").as_deref(), Some("niri"));
    }
}
