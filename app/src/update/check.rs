use super::channel::InstallChannel;
use super::download::{parse_sha256_sidecar, prefer_asset};
use super::http::{UpdateError, UpdateHttp};
use semver::Version;
use serde::Deserialize;

/// Default GitHub Releases latest endpoint (public repo; no auth).
pub const DEFAULT_RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/snorripall/protonbuddy/releases/latest";

const GITHUB_ACCEPT: &str = "application/vnd.github+json";

/// A newer release the caller may choose to download/apply (never auto-applied).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateOffer {
    pub current: Version,
    pub latest: Version,
    pub tag: String,
    pub asset_name: String,
    pub download_url: String,
    pub sha256: String,
    pub sha256_url: String,
    pub release_url: String,
    pub channel: InstallChannel,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    #[allow(dead_code)]
    prerelease: bool,
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

/// Minimal asset descriptor shared by live JSON and fixtures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetRef {
    pub name: String,
    pub download_url: String,
}

/// Fixture-friendly release view (no network).
#[derive(Debug, Clone)]
pub struct ParsedRelease {
    pub tag_name: String,
    pub html_url: String,
    pub draft: bool,
    pub assets: Vec<AssetRef>,
}

/// Compare `current` (usually `env!("CARGO_PKG_VERSION")`) to GitHub `releases/latest`.
///
/// Returns `Ok(None)` when already up to date or the remote tag is not newer.
/// Callers should treat `Err` as soft-fail (log + no dialog).
pub fn check_for_update(
    http: &impl UpdateHttp,
    current: &str,
    channel: InstallChannel,
) -> Result<Option<UpdateOffer>, UpdateError> {
    check_for_update_at(http, DEFAULT_RELEASES_LATEST_URL, current, channel)
}

/// Same as [`check_for_update`] with an injectable releases URL (tests / mirrors).
pub fn check_for_update_at(
    http: &impl UpdateHttp,
    releases_url: &str,
    current: &str,
    channel: InstallChannel,
) -> Result<Option<UpdateOffer>, UpdateError> {
    let body = http.get_text(releases_url, GITHUB_ACCEPT)?;
    let release = parse_github_release_json(&body)?;
    parse_release_offer(&release, current, channel, |url| {
        http.get_text(url, "text/plain")
    })
}

/// Parse GitHub release JSON into a [`ParsedRelease`] (no network).
pub fn parse_github_release_json(body: &str) -> Result<ParsedRelease, UpdateError> {
    let release: GithubRelease = serde_json::from_str(body)
        .map_err(|err| UpdateError::Parse(format!("release JSON: {err}")))?;
    Ok(ParsedRelease {
        tag_name: release.tag_name,
        html_url: release.html_url,
        draft: release.draft,
        assets: release
            .assets
            .into_iter()
            .map(|a| AssetRef {
                name: a.name,
                download_url: a.browser_download_url,
            })
            .collect(),
    })
}

/// Build an [`UpdateOffer`] from a parsed release + checksum fetch callback.
pub fn parse_release_offer<F>(
    release: &ParsedRelease,
    current: &str,
    channel: InstallChannel,
    mut fetch_checksum: F,
) -> Result<Option<UpdateOffer>, UpdateError>
where
    F: FnMut(&str) -> Result<String, UpdateError>,
{
    if release.draft {
        return Ok(None);
    }

    let current = parse_version(current)?;
    let tag = release.tag_name.clone();
    let latest = parse_tag_version(&tag)?;

    if latest <= current {
        return Ok(None);
    }

    let asset_name = versioned_appimage_name(&latest);
    let asset = prefer_asset(&release.assets, &asset_name).ok_or_else(|| {
        UpdateError::Parse(format!("missing versioned AppImage asset `{asset_name}`"))
    })?;

    let sha_name = format!("{asset_name}.sha256");
    let (sha256, sha256_url) = if let Some(sidecar) = prefer_asset(&release.assets, &sha_name) {
        let text = fetch_checksum(&sidecar.download_url)?;
        let digest = parse_sha256_sidecar(&text, &asset_name)?;
        (digest, sidecar.download_url.clone())
    } else if let Some(sums) = prefer_asset(&release.assets, "SHA256SUMS") {
        let text = fetch_checksum(&sums.download_url)?;
        let digest = parse_sha256_sidecar(&text, &asset_name)?;
        (digest, sums.download_url.clone())
    } else {
        return Err(UpdateError::Parse(
            "release is missing AppImage .sha256 sidecar and SHA256SUMS".into(),
        ));
    };

    Ok(Some(UpdateOffer {
        current,
        latest,
        tag,
        asset_name,
        download_url: asset.download_url.clone(),
        sha256,
        sha256_url,
        release_url: release.html_url.clone(),
        channel,
    }))
}

/// Versioned AppImage name matching the Linux release contract.
pub fn versioned_appimage_name(version: &Version) -> String {
    format!("ProtonBuddy-{version}-x86_64.AppImage")
}

pub(crate) fn parse_version(raw: &str) -> Result<Version, UpdateError> {
    Version::parse(raw.trim()).map_err(|err| UpdateError::Parse(format!("version `{raw}`: {err}")))
}

pub(crate) fn parse_tag_version(tag: &str) -> Result<Version, UpdateError> {
    let trimmed = tag.trim();
    let without_v = trimmed.strip_prefix('v').unwrap_or(trimmed);
    parse_version(without_v)
}
