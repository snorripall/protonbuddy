use super::apply::apply_appimage_update;
use super::channel::InstallChannel;
use super::check::{
    self, parse_github_release_json, parse_release_offer, versioned_appimage_name, UpdateOffer,
};
use super::download::{assert_allowed_url, parse_sha256_sidecar, validate_cache_path};
use super::http::{UpdateError, UpdateHttp};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Cursor;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

struct MockHttp {
    text: Mutex<HashMap<String, String>>,
    binary: Mutex<HashMap<String, Vec<u8>>>,
}

impl MockHttp {
    fn new() -> Self {
        Self {
            text: Mutex::new(HashMap::new()),
            binary: Mutex::new(HashMap::new()),
        }
    }

    fn with_text(self, url: &str, body: &str) -> Self {
        self.text.lock().unwrap().insert(url.to_string(), body.to_string());
        self
    }

    fn with_binary(self, url: &str, body: &[u8]) -> Self {
        self.binary
            .lock()
            .unwrap()
            .insert(url.to_string(), body.to_vec());
        self
    }
}

impl UpdateHttp for MockHttp {
    fn get_text(&self, url: &str, _accept: &str) -> Result<String, UpdateError> {
        self.text
            .lock()
            .unwrap()
            .get(url)
            .cloned()
            .ok_or_else(|| UpdateError::Network(format!("missing text fixture for {url}")))
    }

    fn get_binary(&self, url: &str) -> Result<Box<dyn std::io::Read + Send>, UpdateError> {
        let bytes = self
            .binary
            .lock()
            .unwrap()
            .get(url)
            .cloned()
            .ok_or_else(|| UpdateError::Network(format!("missing binary fixture for {url}")))?;
        Ok(Box::new(Cursor::new(bytes)))
    }
}

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/update")
        .join(name);
    std::fs::read_to_string(path).expect("fixture")
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn parses_newer_release_and_prefers_versioned_asset() {
    let release = parse_github_release_json(&fixture("release_latest.json")).unwrap();
    let checksum = fixture("appimage.sha256");
    let offer = parse_release_offer(
        &release,
        "0.1.0",
        InstallChannel::Bare {
            path: PathBuf::from("/tmp/protonbuddy"),
        },
        |_| Ok(checksum.clone()),
    )
    .unwrap()
    .expect("offer");

    assert_eq!(offer.latest.to_string(), "0.2.0");
    assert_eq!(offer.current.to_string(), "0.1.0");
    assert_eq!(offer.asset_name, "ProtonBuddy-0.2.0-x86_64.AppImage");
    assert!(
        offer
            .download_url
            .contains("ProtonBuddy-0.2.0-x86_64.AppImage")
    );
    assert!(!offer.download_url.contains("ProtonBuddy-x86_64.AppImage?"));
    assert_eq!(
        offer.sha256,
        "2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae"
    );
    assert!(!offer.channel.can_self_update());
}

#[test]
fn no_offer_when_already_current() {
    let release = parse_github_release_json(&fixture("release_same.json")).unwrap();
    let offer = parse_release_offer(
        &release,
        "0.1.0",
        InstallChannel::SystemPackage,
        |_| unreachable!("checksum should not be fetched"),
    )
    .unwrap();
    assert!(offer.is_none());
}

#[test]
fn no_offer_when_current_is_newer() {
    let release = parse_github_release_json(&fixture("release_latest.json")).unwrap();
    let offer = parse_release_offer(
        &release,
        "0.3.0",
        InstallChannel::SystemPackage,
        |_| unreachable!("checksum should not be fetched"),
    )
    .unwrap();
    assert!(offer.is_none());
}

#[test]
fn check_for_update_uses_http_mock() {
    let release_url = "https://api.github.com/repos/snorripall/protonbuddy/releases/latest";
    let sha_url = "https://github.com/snorripall/protonbuddy/releases/download/v0.2.0/ProtonBuddy-0.2.0-x86_64.AppImage.sha256";
    let http = MockHttp::new()
        .with_text(release_url, &fixture("release_latest.json"))
        .with_text(sha_url, &fixture("appimage.sha256"));

    let offer = check::check_for_update_at(
        &http,
        release_url,
        "0.1.0",
        InstallChannel::Snap,
    )
    .unwrap()
    .expect("offer");
    assert_eq!(offer.tag, "v0.2.0");
    assert_eq!(offer.channel, InstallChannel::Snap);
}

#[test]
fn falls_back_to_sha256sums_when_sidecar_missing() {
    let mut release = parse_github_release_json(&fixture("release_latest.json")).unwrap();
    release
        .assets
        .retain(|a| !a.name.ends_with(".sha256"));
    let sums = fixture("SHA256SUMS");
    let offer = parse_release_offer(&release, "0.1.0", InstallChannel::Flatpak, |_| {
        Ok(sums.clone())
    })
    .unwrap()
    .expect("offer");
    assert_eq!(
        offer.sha256,
        "2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae"
    );
}

#[test]
fn parse_sha256_sidecar_formats() {
    let name = "ProtonBuddy-0.2.0-x86_64.AppImage";
    let hex = "2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae";
    assert_eq!(
        parse_sha256_sidecar(&format!("{hex}  {name}\n"), name).unwrap(),
        hex
    );
    assert_eq!(
        parse_sha256_sidecar(&format!("{hex} *{name}\n"), name).unwrap(),
        hex
    );
    assert_eq!(parse_sha256_sidecar(hex, name).unwrap(), hex);
}

#[test]
fn validate_cache_path_rejects_traversal() {
    let root = PathBuf::from("/tmp/protonbuddy-cache/updates");
    assert!(validate_cache_path(&root, Path::new("../escape")).is_err());
    assert!(validate_cache_path(&root, Path::new("/etc/passwd")).is_err());
    let ok = validate_cache_path(&root, Path::new("ProtonBuddy-0.2.0-x86_64.AppImage")).unwrap();
    assert_eq!(
        ok,
        PathBuf::from("/tmp/protonbuddy-cache/updates/ProtonBuddy-0.2.0-x86_64.AppImage")
    );
}

#[test]
fn url_allowlist() {
    assert!(assert_allowed_url(
        "https://api.github.com/repos/snorripall/protonbuddy/releases/latest",
        false
    )
    .is_ok());
    assert!(assert_allowed_url(
        "https://github.com/snorripall/protonbuddy/releases/download/v0.2.0/ProtonBuddy-0.2.0-x86_64.AppImage",
        false
    )
    .is_ok());
    assert!(assert_allowed_url("https://evil.example/payload", false).is_err());
    assert!(assert_allowed_url(
        "https://api.github.com/repos/other/repo/releases/latest",
        false
    )
    .is_err());
}

#[test]
fn download_verify_and_apply_appimage() {
    let payload = b"foo";
    assert_eq!(
        sha256_hex(payload),
        "2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae"
    );

    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let appimage = tmp.path().join("ProtonBuddy.AppImage");
    std::fs::write(&appimage, b"old-bytes").unwrap();
    let mut perms = std::fs::metadata(&appimage).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&appimage, perms).unwrap();

    let download_url = "https://github.com/snorripall/protonbuddy/releases/download/v0.2.0/ProtonBuddy-0.2.0-x86_64.AppImage";
    let sha_url = "https://github.com/snorripall/protonbuddy/releases/download/v0.2.0/ProtonBuddy-0.2.0-x86_64.AppImage.sha256";
    let release_url = "https://api.github.com/repos/snorripall/protonbuddy/releases/latest";

    let http = MockHttp::new()
        .with_text(release_url, &fixture("release_latest.json"))
        .with_text(sha_url, &fixture("appimage.sha256"))
        .with_binary(download_url, payload);

    let channel = InstallChannel::AppImage {
        path: appimage.clone(),
    };
    assert!(channel.can_self_update());

    let offer = check::check_for_update_at(&http, release_url, "0.1.0", channel)
        .unwrap()
        .expect("offer");

    apply_appimage_update(&http, &offer, &appimage, &cache).unwrap();
    assert_eq!(std::fs::read(&appimage).unwrap(), payload);

    let mode = std::fs::metadata(&appimage).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o755);
}

#[test]
fn apply_refuses_non_appimage_channel() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let appimage = tmp.path().join("ProtonBuddy.AppImage");
    std::fs::write(&appimage, b"old").unwrap();

    let offer = UpdateOffer {
        current: semver::Version::parse("0.1.0").unwrap(),
        latest: semver::Version::parse("0.2.0").unwrap(),
        tag: "v0.2.0".into(),
        asset_name: "ProtonBuddy-0.2.0-x86_64.AppImage".into(),
        download_url: "https://github.com/snorripall/protonbuddy/releases/download/v0.2.0/ProtonBuddy-0.2.0-x86_64.AppImage".into(),
        sha256: "2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae".into(),
        sha256_url: "https://github.com/snorripall/protonbuddy/releases/download/v0.2.0/x.sha256".into(),
        release_url: "https://github.com/snorripall/protonbuddy/releases/tag/v0.2.0".into(),
        channel: InstallChannel::SystemPackage,
    };
    let http = MockHttp::new();
    let err = apply_appimage_update(&http, &offer, &appimage, &cache).unwrap_err();
    assert!(matches!(err, UpdateError::NotApplicable(_)));
}

#[test]
fn corrupt_digest_does_not_replace() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    let appimage = tmp.path().join("ProtonBuddy.AppImage");
    std::fs::write(&appimage, b"old-bytes").unwrap();
    let mut perms = std::fs::metadata(&appimage).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&appimage, perms).unwrap();

    let download_url = "https://github.com/snorripall/protonbuddy/releases/download/v0.2.0/ProtonBuddy-0.2.0-x86_64.AppImage";
    let http = MockHttp::new().with_binary(download_url, b"not-foo");

    let offer = UpdateOffer {
        current: semver::Version::parse("0.1.0").unwrap(),
        latest: semver::Version::parse("0.2.0").unwrap(),
        tag: "v0.2.0".into(),
        asset_name: "ProtonBuddy-0.2.0-x86_64.AppImage".into(),
        download_url: download_url.into(),
        sha256: "2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae".into(),
        sha256_url: "https://github.com/snorripall/protonbuddy/releases/download/v0.2.0/x.sha256".into(),
        release_url: "https://github.com/snorripall/protonbuddy/releases/tag/v0.2.0".into(),
        channel: InstallChannel::AppImage {
            path: appimage.clone(),
        },
    };

    let err = apply_appimage_update(&http, &offer, &appimage, &cache).unwrap_err();
    assert!(matches!(err, UpdateError::Integrity(_)));
    assert_eq!(std::fs::read(&appimage).unwrap(), b"old-bytes");
}

#[test]
fn versioned_name_matches_contract() {
    let v = semver::Version::parse("0.1.0-alpha.1").unwrap();
    assert_eq!(
        versioned_appimage_name(&v),
        "ProtonBuddy-0.1.0-alpha.1-x86_64.AppImage"
    );
}
