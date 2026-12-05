//! Consent-first GitHub Releases update discovery and AppImage apply.
//!
//! Network I/O is injectable via [`UpdateHttp`]. Callers must never auto-apply:
//! [`check_for_update`] only reports an offer; [`apply_appimage_update`] runs after
//! explicit consent. Feature-gated behind `auto-update` (pulled in by `gpui-app`).

mod apply;
mod channel;
mod check;
mod download;
mod http;

pub use apply::{apply_appimage_update, apply_verified_appimage};
pub use channel::{InstallChannel, detect_channel, detect_channel_with};
pub use check::{
    DEFAULT_RELEASES_LATEST_URL, UpdateOffer, check_for_update, check_for_update_at,
    parse_github_release_json, parse_release_offer, versioned_appimage_name, AssetRef,
    ParsedRelease,
};
pub use download::{
    download_and_verify, parse_sha256_sidecar, updates_cache_dir, validate_cache_path,
};
pub use http::{UpdateError, UpdateHttp};

#[cfg(any(
    feature = "gpui-app",
    feature = "telemetry",
    feature = "upscaler-downloads"
))]
pub use http::AttohttpcUpdateHttp;

#[cfg(test)]
mod tests;
