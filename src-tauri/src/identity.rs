//! Silent person-anonymous v2 contributor enrollment and 0600 token storage.
//!
//! Enrollment runs only when a consented upload first needs a Bearer token.
//! There is no account UI; lost tokens re-enroll.

use crate::logging::{data_dir, write_restricted};
use crate::settings::AppSettings;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::PathBuf;

const POLICY_VERSION: &str = "ingest-v1";
const SCHEMA_VERSION: u8 = 1;

/// Credentials persisted for the local install.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContributorCredentials {
    pub contributor_id: String,
    pub upload_token: String,
    pub consent_grant_id: String,
    /// Client-generated deletion capability (saved before a future DELETE).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deletion_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deletion_secret: Option<String>,
}

/// Minimal HTTP surface used by enrollment (and shared with telemetry/bugreport).
pub trait IdentityTransport {
    fn post_json_response(
        &self,
        url: &str,
        body: &serde_json::Value,
    ) -> Result<serde_json::Value, String>;
}

pub fn credentials_path() -> PathBuf {
    data_dir().join("contributor.json")
}

/// True when any feature consent allows a consented upload.
pub fn any_upload_consent(settings: &AppSettings) -> bool {
    settings.telemetry_enabled() || settings.crash_report_enabled()
}

/// Load stored credentials, or `None` when missing/unreadable.
pub fn load_credentials() -> Option<ContributorCredentials> {
    let path = credentials_path();
    let bytes = fs::read(&path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save_credentials(creds: &ContributorCredentials) -> Result<(), String> {
    let path = credentials_path();
    let bytes = serde_json::to_vec_pretty(creds).map_err(|e| e.to_string())?;
    write_restricted(&path, &bytes)
}

/// Return a usable upload token, silently enrolling when needed.
///
/// Refuses to enroll when no feature consent is granted.
pub fn ensure_upload_token<T: IdentityTransport>(
    transport: &T,
    settings: &AppSettings,
) -> Result<ContributorCredentials, String> {
    if !any_upload_consent(settings) {
        return Err("refusing enrollment without feature consent".to_string());
    }
    ensure_upload_token_for_consented_upload(transport, settings)
}

/// Like [`ensure_upload_token`], but the caller already asserted this upload is
/// consented (e.g. an explicit one-shot "Send report" while the toggle is off).
pub fn ensure_upload_token_for_consented_upload<T: IdentityTransport>(
    transport: &T,
    settings: &AppSettings,
) -> Result<ContributorCredentials, String> {
    if let Some(existing) = load_credentials() {
        if !existing.upload_token.is_empty() {
            return Ok(existing);
        }
    }
    enroll(transport, settings)
}

fn enroll<T: IdentityTransport>(
    transport: &T,
    settings: &AppSettings,
) -> Result<ContributorCredentials, String> {
    let base = settings.api_base();
    let url = format!("{base}/v2/contributors");
    let client_version = format!("protonbuddy-gpui/{}", env!("CARGO_PKG_VERSION"));
    let body = serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "client_version": client_version,
        "consent": {
            "policy_version": POLICY_VERSION,
            "granted": true
        }
    });
    let response = transport.post_json_response(&url, &body)?;
    let contributor_id = response
        .get("contributor_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "enrollment response missing contributor_id".to_string())?
        .to_string();
    let upload_token = response
        .get("upload_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "enrollment response missing upload_token".to_string())?
        .to_string();
    let consent_grant_id = response
        .get("consent_grant_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "enrollment response missing consent_grant_id".to_string())?
        .to_string();

    let (deletion_id, deletion_secret) = generate_deletion_capability()?;
    let creds = ContributorCredentials {
        contributor_id,
        upload_token,
        consent_grant_id,
        deletion_id: Some(deletion_id),
        deletion_secret: Some(deletion_secret),
    };
    save_credentials(&creds)?;
    Ok(creds)
}

fn generate_deletion_capability() -> Result<(String, String), String> {
    let mut id_bytes = [0u8; 16];
    let mut secret_bytes = [0u8; 32];
    fill_random(&mut id_bytes)?;
    fill_random(&mut secret_bytes)?;
    // UUID-like hex for deletion_id (version nibble set to 4).
    id_bytes[6] = (id_bytes[6] & 0x0f) | 0x40;
    id_bytes[8] = (id_bytes[8] & 0x3f) | 0x80;
    let deletion_id = format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        id_bytes[0],
        id_bytes[1],
        id_bytes[2],
        id_bytes[3],
        id_bytes[4],
        id_bytes[5],
        id_bytes[6],
        id_bytes[7],
        id_bytes[8],
        id_bytes[9],
        id_bytes[10],
        id_bytes[11],
        id_bytes[12],
        id_bytes[13],
        id_bytes[14],
        id_bytes[15]
    );
    let deletion_secret = base64url_nopad(&secret_bytes);
    Ok((deletion_id, deletion_secret))
}

fn fill_random(buf: &mut [u8]) -> Result<(), String> {
    let mut urandom = std::fs::File::open("/dev/urandom")
        .map_err(|e| format!("open /dev/urandom: {e}"))?;
    urandom
        .read_exact(buf)
        .map_err(|e| format!("read /dev/urandom: {e}"))
}

fn base64url_nopad(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | (bytes[i + 2] as u32);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push(TABLE[(n & 63) as usize] as char);
        i += 3;
    }
    if i < bytes.len() {
        let rem = bytes.len() - i;
        let mut n = (bytes[i] as u32) << 16;
        if rem == 2 {
            n |= (bytes[i + 1] as u32) << 8;
        }
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if rem == 2 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        }
    }
    out
}

/// Clear stored credentials (e.g. after auth rejection so the next upload re-enrolls).
pub fn clear_credentials() -> Result<(), String> {
    let path = credentials_path();
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logging::TEST_XDG_LOCK;
    use std::sync::Mutex;

    struct MockIdentity {
        response: serde_json::Value,
        posts: Mutex<Vec<(String, serde_json::Value)>>,
    }

    impl IdentityTransport for MockIdentity {
        fn post_json_response(
            &self,
            url: &str,
            body: &serde_json::Value,
        ) -> Result<serde_json::Value, String> {
            self.posts.lock().unwrap().push((url.to_string(), body.clone()));
            Ok(self.response.clone())
        }
    }

    #[test]
    fn refuses_enrollment_without_consent() {
        let transport = MockIdentity {
            response: serde_json::json!({}),
            posts: Mutex::new(Vec::new()),
        };
        let settings = AppSettings::default();
        let err = ensure_upload_token(&transport, &settings).unwrap_err();
        assert!(err.contains("without feature consent"));
        assert!(transport.posts.lock().unwrap().is_empty());
    }

    #[test]
    fn enrolls_once_and_reuses_store() {
        let _guard = TEST_XDG_LOCK.lock().unwrap();
        let tmp = tempfile::TempDir::new().unwrap();
        unsafe {
            std::env::set_var("XDG_DATA_HOME", tmp.path());
        }
        let transport = MockIdentity {
            response: serde_json::json!({
                "contributor_id": "11111111-1111-4111-8111-111111111111",
                "upload_token": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
                "consent_grant_id": "22222222-2222-4222-8222-222222222222"
            }),
            posts: Mutex::new(Vec::new()),
        };
        let settings = AppSettings {
            crash_report_consent: Some(true),
            api_endpoint: "https://api.example.com".to_string(),
            ..AppSettings::default()
        };

        let first = ensure_upload_token(&transport, &settings).unwrap();
        let second = ensure_upload_token(&transport, &settings).unwrap();
        assert_eq!(first, second);
        assert_eq!(transport.posts.lock().unwrap().len(), 1);
        assert_eq!(
            transport.posts.lock().unwrap()[0].0,
            "https://api.example.com/v2/contributors"
        );
        assert_eq!(first.upload_token.len(), 43);

        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(credentials_path())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);

        unsafe {
            std::env::remove_var("XDG_DATA_HOME");
        }
    }
}
