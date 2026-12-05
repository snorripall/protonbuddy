//! Opt-in crash/bug report payload builder and authenticated submit path.

use crate::identity::{self, IdentityTransport};
use crate::logging::{archive_crash, latest_crash_text, read_log_tail};
use crate::models::SystemInfo;
use crate::settings::AppSettings;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_TAIL_BYTES: u64 = 64 * 1024;
const MAX_USER_NOTE_BYTES: usize = 2 * 1024;
const MAX_ATTACHMENT_CHARS: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    Crash,
    Error,
    UserFeedback,
}

#[derive(Debug, Clone, Serialize)]
pub struct BugReportPayload {
    pub schema_version: u8,
    pub kind: ReportKind,
    pub client: ClientInfo,
    pub runtime: RuntimeInfo,
    pub hardware: HardwareInfo,
    pub incident: IncidentInfo,
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientInfo {
    pub app_version: String,
    pub client_name: String,
    pub channel: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeInfo {
    pub os: String,
    pub arch: String,
    pub distro: String,
    pub kernel_version: String,
    pub has_gamemode: bool,
    pub has_mangohud: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct HardwareInfo {
    pub cpu_brand: String,
    pub ram_total_bytes: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu_pci_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu_driver: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu_driver_version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IncidentInfo {
    pub occurred_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panic_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack_fingerprint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Attachment {
    pub name: String,
    pub content_type: String,
    pub encoding: String,
    pub body: String,
}

/// Redact home paths, Steam userdata segments, emails, and bearer-like tokens.
///
/// Newlines and indentation are preserved so panic backtraces stay readable.
pub fn redact_text(input: &str) -> String {
    let mut out = input.to_string();
    if let Some(home) = dirs::home_dir() {
        let home_s = home.to_string_lossy();
        if !home_s.is_empty() {
            out = out.replace(home_s.as_ref(), "$HOME");
        }
    }
    out = redact_userdata_account_segments(&out);
    out = regex_lite_email(&out);
    redact_secrets_preserving_whitespace(&out)
}

/// Replace `/userdata/<account-id>` with `/userdata/<redacted>`, dropping the ID.
fn redact_userdata_account_segments(input: &str) -> String {
    const MARKER: &str = "/userdata/";
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find(MARKER) {
        out.push_str(&rest[..idx]);
        out.push_str(MARKER);
        out.push_str("<redacted>");
        rest = &rest[idx + MARKER.len()..];
        let skip = rest
            .find(|c: char| c == '/' || c.is_whitespace() || c == '"' || c == '\'')
            .unwrap_or(rest.len());
        rest = &rest[skip..];
    }
    out.push_str(rest);
    out
}

fn looks_like_secret(token: &str) -> bool {
    let t = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
    t.len() >= 32
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Redact long opaque tokens without collapsing newlines or indentation.
fn redact_secrets_preserving_whitespace(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for piece in input.split_inclusive(char::is_whitespace) {
        let trimmed = piece.trim_end_matches(char::is_whitespace);
        let ws = &piece[trimmed.len()..];
        if !trimmed.is_empty() && looks_like_secret(trimmed) {
            out.push_str("<redacted-token>");
        } else {
            out.push_str(trimmed);
        }
        out.push_str(ws);
    }
    out
}

fn regex_lite_email(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for word in input.split_inclusive(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        let trimmed = word.trim_end_matches(|c: char| c.is_whitespace() || c == ',' || c == ';');
        let suffix = &word[trimmed.len()..];
        if trimmed.contains('@')
            && trimmed.contains('.')
            && trimmed.len() < 256
            && !trimmed.contains("://")
        {
            out.push_str("<redacted-email>");
            out.push_str(suffix);
        } else {
            out.push_str(word);
        }
    }
    out
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

fn sanitize_user_note(note: Option<&str>) -> Option<String> {
    let note = note?.trim();
    if note.is_empty() {
        return None;
    }
    let redacted = redact_text(note);
    let cleaned: String = redacted
        .chars()
        .map(|c| if c.is_control() && c != '\n' && c != '\t' { ' ' } else { c })
        .collect();
    Some(truncate_chars(&cleaned, MAX_USER_NOTE_BYTES))
}

fn stack_fingerprint(panic_text: &str) -> String {
    let normalized = panic_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let mut hasher = Sha256::new();
    hasher.update(normalized.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn rfc3339_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Compact UTC timestamp without pulling in chrono.
    format!("{secs}Z")
}

/// Build a report from system info plus optional crash text / user note.
pub fn build_report(
    hw: &SystemInfo,
    kind: ReportKind,
    panic_text: Option<&str>,
    user_note: Option<&str>,
) -> BugReportPayload {
    let panic_message = panic_text.map(|t| truncate_chars(&redact_text(t), MAX_ATTACHMENT_CHARS));
    let fingerprint = panic_text.map(stack_fingerprint);

    let mut attachments = Vec::new();
    let log_tail = redact_text(&read_log_tail(MAX_LOG_TAIL_BYTES));
    if !log_tail.is_empty() {
        attachments.push(Attachment {
            name: "app.log.tail".to_string(),
            content_type: "text/plain; charset=utf-8".to_string(),
            encoding: "utf8".to_string(),
            body: truncate_chars(&log_tail, MAX_ATTACHMENT_CHARS),
        });
    }
    if let Some(ref panic) = panic_message {
        attachments.push(Attachment {
            name: "panic.txt".to_string(),
            content_type: "text/plain; charset=utf-8".to_string(),
            encoding: "utf8".to_string(),
            body: panic.clone(),
        });
    }

    BugReportPayload {
        schema_version: 1,
        kind,
        client: ClientInfo {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            client_name: "protonbuddy-gpui".to_string(),
            channel: "release".to_string(),
        },
        runtime: RuntimeInfo {
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            distro: hw.distro.clone(),
            kernel_version: hw.kernel_version.clone(),
            has_gamemode: hw.has_gamemode,
            has_mangohud: hw.has_mangohud,
        },
        hardware: HardwareInfo {
            cpu_brand: hw.cpu_brand.clone(),
            ram_total_bytes: hw.ram_total_bytes.to_string(),
            gpu_pci_id: hw.gpu.clone(),
            gpu_driver: hw.gpu_driver.clone(),
            gpu_driver_version: hw.gpu_driver_version.clone(),
        },
        incident: IncidentInfo {
            occurred_at: rfc3339_now(),
            panic_message,
            stack_fingerprint: fingerprint,
            user_note: sanitize_user_note(user_note),
        },
        attachments,
    }
}

/// Transport needed to enroll and POST a report with Bearer auth.
pub trait ReportTransport: IdentityTransport {
    fn post_json_bearer(
        &self,
        url: &str,
        token: &str,
        body: &serde_json::Value,
    ) -> Result<(), String>;
}

/// Submit a bug/crash report when crash-report consent is enabled.
pub fn submit_report<T: ReportTransport>(
    transport: &T,
    settings: &AppSettings,
    payload: &BugReportPayload,
) -> Result<(), String> {
    if !settings.crash_report_enabled() {
        return Err("crash report consent is not enabled".to_string());
    }
    submit_report_consented(transport, settings, payload)
}

/// Submit after an explicit user "Send" action.
///
/// The click itself is consent for this upload only; the stored toggle is not
/// required (and must not be flipped from an explicit opt-out by callers).
pub fn submit_report_user_initiated<T: ReportTransport>(
    transport: &T,
    settings: &AppSettings,
    payload: &BugReportPayload,
) -> Result<(), String> {
    submit_report_consented(transport, settings, payload)
}

fn submit_report_consented<T: ReportTransport>(
    transport: &T,
    settings: &AppSettings,
    payload: &BugReportPayload,
) -> Result<(), String> {
    let creds = identity::ensure_upload_token_for_consented_upload(transport, settings)?;
    let url = format!("{}/v2/reports", settings.api_base());
    let body = serde_json::to_value(payload).map_err(|e| e.to_string())?;
    match transport.post_json_bearer(&url, &creds.upload_token, &body) {
        Ok(()) => Ok(()),
        Err(e) if e.contains("401") || e.to_lowercase().contains("credential") => {
            let _ = identity::clear_credentials();
            let creds = identity::ensure_upload_token_for_consented_upload(transport, settings)?;
            transport.post_json_bearer(&url, &creds.upload_token, &body)
        }
        Err(e) => Err(e),
    }
}

/// Build + submit the newest pending crash dump; archive on success.
pub fn submit_pending_crash<T: ReportTransport>(
    transport: &T,
    settings: &AppSettings,
    hw: &SystemInfo,
    user_note: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    let Some((path, text)) = latest_crash_text() else {
        return Ok(None);
    };
    let payload = build_report(hw, ReportKind::Crash, Some(&text), user_note);
    submit_report(transport, settings, &payload)?;
    archive_crash(&path)?;
    Ok(Some(path))
}

/// Build + submit a user-initiated problem report (optional note, log tail).
pub fn submit_user_report<T: ReportTransport>(
    transport: &T,
    settings: &AppSettings,
    hw: &SystemInfo,
    user_note: Option<&str>,
) -> Result<(), String> {
    let pending = latest_crash_text();
    let kind = if pending.is_some() {
        ReportKind::Crash
    } else {
        ReportKind::UserFeedback
    };
    let payload = build_report(
        hw,
        kind,
        pending.as_ref().map(|(_, t)| t.as_str()),
        user_note,
    );
    submit_report_user_initiated(transport, settings, &payload)?;
    if let Some((path, _)) = pending {
        let _ = archive_crash(&path);
    }
    Ok(())
}

/// Whether confirming "Report a problem" should persist crash consent as enabled.
///
/// Only `None` (never asked) becomes `Some(true)`. An explicit opt-out stays off.
pub fn persist_consent_on_report_problem(current: Option<bool>) -> Option<bool> {
    match current {
        None => Some(true),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::ContributorCredentials;
    use std::sync::Mutex;

    fn fake_hw() -> SystemInfo {
        SystemInfo {
            has_gamemode: true,
            has_mangohud: false,
            cpu_brand: "AMD Ryzen".to_string(),
            ram_total_bytes: 16_000_000_000,
            distro: "arch".to_string(),
            kernel_version: "6.12.0".to_string(),
            gpu: Some("1002:73ff".to_string()),
            gpu_vendor: Some("AMD".to_string()),
            gpu_driver: Some("amdgpu".to_string()),
            gpu_driver_version: Some("23.0".to_string()),
            compositor: None,
        }
    }

    #[test]
    fn redact_strips_home_email_and_steam_account_id() {
        let home = dirs::home_dir().unwrap();
        let sample = format!(
            "log path {}/Steam/userdata/12345678/config and user@example.com token {}",
            home.display(),
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"
        );
        let redacted = redact_text(&sample);
        assert!(!redacted.contains(home.to_string_lossy().as_ref()));
        assert!(redacted.contains("$HOME"));
        assert!(redacted.contains("/userdata/<redacted>/config"));
        assert!(
            !redacted.contains("12345678"),
            "Steam account id must not survive redaction: {redacted}"
        );
        assert!(redacted.contains("<redacted-email>"));
        assert!(redacted.contains("<redacted-token>"));
    }

    #[test]
    fn redact_preserves_newlines_and_indentation() {
        let panic = "thread panicked\n  at src/ui/app.rs:42\nbacktrace:\n  frame_a\n  frame_b\n";
        let redacted = redact_text(panic);
        assert!(redacted.contains('\n'));
        assert_eq!(redacted, panic);
        assert!(redacted.contains("  at src/ui/app.rs:42"));
        assert!(redacted.contains("  frame_a\n  frame_b\n"));
    }

    #[test]
    fn redact_userdata_without_home_still_drops_account_segment() {
        let redacted = redact_text("/tmp/fixtures/steam/userdata/99887766/localconfig.vdf");
        assert_eq!(
            redacted,
            "/tmp/fixtures/steam/userdata/<redacted>/localconfig.vdf"
        );
        assert!(!redacted.contains("99887766"));
    }

    #[test]
    fn persist_consent_on_report_problem_only_fills_unset() {
        assert_eq!(persist_consent_on_report_problem(None), Some(true));
        assert_eq!(persist_consent_on_report_problem(Some(false)), Some(false));
        assert_eq!(persist_consent_on_report_problem(Some(true)), Some(true));
    }

    #[test]
    fn user_initiated_submit_works_without_flipping_opt_out() {
        let _guard = crate::logging::TEST_XDG_LOCK.lock().unwrap();
        let tmp = tempfile::TempDir::new().unwrap();
        unsafe {
            std::env::set_var("XDG_DATA_HOME", tmp.path());
        }
        let transport = MockReportTransport {
            enroll: serde_json::json!({
                "contributor_id": "11111111-1111-4111-8111-111111111111",
                "upload_token": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
                "consent_grant_id": "22222222-2222-4222-8222-222222222222"
            }),
            posts: Mutex::new(Vec::new()),
        };
        let settings = AppSettings {
            crash_report_consent: Some(false),
            api_endpoint: "https://api.example.com".to_string(),
            ..AppSettings::default()
        };
        assert_eq!(
            persist_consent_on_report_problem(settings.crash_report_consent),
            Some(false)
        );
        let payload = build_report(&fake_hw(), ReportKind::UserFeedback, None, Some("hi"));
        assert!(submit_report(&transport, &settings, &payload).is_err());
        submit_report_user_initiated(&transport, &settings, &payload).unwrap();
        assert_eq!(settings.crash_report_consent, Some(false));
        unsafe {
            std::env::remove_var("XDG_DATA_HOME");
        }
    }

    #[test]
    fn build_report_caps_user_note_and_sets_kind() {
        let note = "x".repeat(MAX_USER_NOTE_BYTES + 50);
        let report = build_report(&fake_hw(), ReportKind::UserFeedback, None, Some(&note));
        assert_eq!(report.kind, ReportKind::UserFeedback);
        let user_note = report.incident.user_note.unwrap();
        assert!(user_note.len() <= MAX_USER_NOTE_BYTES + 1);
        assert_eq!(report.hardware.ram_total_bytes, "16000000000");
        assert!(report.incident.panic_message.is_none());
    }

    struct MockReportTransport {
        enroll: serde_json::Value,
        posts: Mutex<Vec<(String, Option<String>, serde_json::Value)>>,
    }

    impl IdentityTransport for MockReportTransport {
        fn post_json_response(
            &self,
            url: &str,
            body: &serde_json::Value,
        ) -> Result<serde_json::Value, String> {
            self.posts
                .lock()
                .unwrap()
                .push((url.to_string(), None, body.clone()));
            Ok(self.enroll.clone())
        }
    }

    impl ReportTransport for MockReportTransport {
        fn post_json_bearer(
            &self,
            url: &str,
            token: &str,
            body: &serde_json::Value,
        ) -> Result<(), String> {
            self.posts.lock().unwrap().push((
                url.to_string(),
                Some(token.to_string()),
                body.clone(),
            ));
            Ok(())
        }
    }

    #[test]
    fn submit_requires_consent_and_uses_bearer() {
        let _guard = crate::logging::TEST_XDG_LOCK.lock().unwrap();
        let tmp = tempfile::TempDir::new().unwrap();
        unsafe {
            std::env::set_var("XDG_DATA_HOME", tmp.path());
        }
        let transport = MockReportTransport {
            enroll: serde_json::json!({
                "contributor_id": "11111111-1111-4111-8111-111111111111",
                "upload_token": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
                "consent_grant_id": "22222222-2222-4222-8222-222222222222"
            }),
            posts: Mutex::new(Vec::new()),
        };
        let denied = AppSettings::default();
        let payload = build_report(&fake_hw(), ReportKind::Error, Some("panic"), None);
        assert!(submit_report(&transport, &denied, &payload).is_err());

        let settings = AppSettings {
            crash_report_consent: Some(true),
            api_endpoint: "https://api.example.com".to_string(),
            ..AppSettings::default()
        };
        submit_report(&transport, &settings, &payload).unwrap();
        let posts = transport.posts.lock().unwrap();
        assert!(posts.iter().any(|(u, _, _)| u.ends_with("/v2/contributors")));
        let report_post = posts
            .iter()
            .find(|(u, bearer, _)| u.ends_with("/v2/reports") && bearer.is_some())
            .expect("bearer report post");
        assert_eq!(
            report_post.1.as_deref(),
            Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA")
        );
        let stored = identity::load_credentials().unwrap();
        assert_eq!(
            stored,
            ContributorCredentials {
                contributor_id: "11111111-1111-4111-8111-111111111111".into(),
                upload_token: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".into(),
                consent_grant_id: "22222222-2222-4222-8222-222222222222".into(),
                deletion_id: stored.deletion_id.clone(),
                deletion_secret: stored.deletion_secret.clone(),
            }
        );
        unsafe {
            std::env::remove_var("XDG_DATA_HOME");
        }
    }
}
