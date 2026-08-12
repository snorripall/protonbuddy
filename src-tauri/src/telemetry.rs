use crate::fingerprint::{hardware_bucket, install_identity};
use crate::models::SystemInfo;
use crate::params::{export_whitelist, parse_launch_options, ARGS_ALLOWLIST_PREFIXES, MAX_ARGS};
use crate::settings::AppSettings;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

const METACHARACTERS: &str = ";&|$\\`<>(){}[]";
const MAX_LAUNCH_OPTIONS_LEN: usize = 512;
const FPS_MIN: f64 = 0.0;
const FPS_MAX: f64 = 10_000.0;
const FALLBACK_GPU: &str = "0000:0000";
const FALLBACK_GPU_DRIVER: &str = "unknown";

/// Abstraction over HTTP transport so tests never hit the network.
pub trait HttpTransport {
    fn post_json(&self, url: &str, body: &serde_json::Value) -> Result<(), String>;
    fn get_json(&self, url: &str) -> Result<serde_json::Value, String>;
}

/// Production transport backed by `attohttpc`.
pub struct AttohttpcTransport;

impl HttpTransport for AttohttpcTransport {
    fn post_json(&self, url: &str, body: &serde_json::Value) -> Result<(), String> {
        let body_bytes = serde_json::to_vec(body)
            .map_err(|e| format!("failed to serialize request body: {}", e))?;
        attohttpc::post(url)
            .header("Content-Type", "application/json")
            .bytes(body_bytes)
            .send()
            .map_err(|e| format!("POST request failed: {}", e))?
            .error_for_status()
            .map_err(|e| format!("POST request returned error status: {}", e))?;
        Ok(())
    }

    fn get_json(&self, url: &str) -> Result<serde_json::Value, String> {
        let text = attohttpc::get(url)
            .send()
            .map_err(|e| format!("GET request failed: {}", e))?
            .text()
            .map_err(|e| format!("failed to read response body: {}", e))?;
        serde_json::from_str(&text)
            .map_err(|e| format!("failed to parse JSON response: {}", e))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Hardware {
    pub cpu_brand: String,
    pub gpu: String,
    pub ram_bytes: u64,
    pub distro: String,
    pub kernel_version: String,
    pub gpu_driver: String,
    pub gpu_driver_version: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Submission {
    pub fingerprint: String,
    pub bucket: String,
    pub app_version: String,
    pub hardware: Hardware,
    pub game_id: String,
    pub launch_options: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps_avg: Option<f64>,
    pub submitted_at: i64,
}

/// Builds a telemetry submission from the local system info and a launch-option string.
///
/// Validation mirrors the server-side contract: every token must be on the parameter
/// whitelist, shell metacharacters and control characters are rejected, `%command%`
/// must appear exactly once, filesystem-path tokens are rejected, and the total length
/// is capped at 512 characters.
pub fn build_submission(
    hw: &SystemInfo,
    game_id: String,
    launch_options: String,
    fps_avg: Option<f64>,
) -> Result<Submission, String> {
    validate_launch_options(&launch_options)?;

    if let Some(fps) = fps_avg {
        if !fps.is_finite() || fps < FPS_MIN || fps > FPS_MAX {
            return Err("fps_avg must be a finite float in [0, 10000]".to_string());
        }
    }

    let fingerprint = install_identity(hw);
    let bucket = hardware_bucket(hw);

    Ok(Submission {
        fingerprint,
        bucket,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        hardware: Hardware {
            cpu_brand: hw.cpu_brand.clone(),
            gpu: hw.gpu.clone().unwrap_or_else(|| FALLBACK_GPU.to_string()),
            ram_bytes: hw.ram_total_bytes,
            distro: hw.distro.clone(),
            kernel_version: hw.kernel_version.clone(),
            gpu_driver: hw
                .gpu_driver
                .clone()
                .unwrap_or_else(|| FALLBACK_GPU_DRIVER.to_string()),
            gpu_driver_version: hw
                .gpu_driver_version
                .clone()
                .unwrap_or_else(|| FALLBACK_GPU_DRIVER.to_string()),
        },
        game_id,
        launch_options,
        fps_avg,
        submitted_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| format!("system time before unix epoch: {}", e))?
            .as_secs() as i64,
    })
}

fn has_metachar_or_control(s: &str) -> bool {
    s.chars().any(|c| c.is_control() || METACHARACTERS.contains(c))
}

/// Re-validate a launch-options string against the same rules used before
/// submission: whitelist, metacharacters, 512-char cap, `%command%` exactly
/// once, and no filesystem-path tokens.
pub fn validate_launch_options(launch_options: &str) -> Result<(), String> {
    if launch_options.len() > MAX_LAUNCH_OPTIONS_LEN {
        return Err("launch_options exceeds 512 characters".to_string());
    }

    let whitelist = export_whitelist();
    let wrappers: HashSet<String> = whitelist.wrappers.into_iter().collect();
    let env_vars: HashSet<String> = whitelist.env_vars.into_iter().collect();
    let arg_prefixes = ARGS_ALLOWLIST_PREFIXES;

    let tokens = parse_launch_options(launch_options);
    if tokens.len() > MAX_ARGS {
        return Err(format!("launch_options has more than {} tokens", MAX_ARGS));
    }

    let mut command_count = 0usize;
    for token in &tokens {
        if token == "%command%" {
            command_count += 1;
            continue;
        }

        if has_metachar_or_control(token) {
            return Err(format!("token contains forbidden character: {}", token));
        }
        if token.contains('/') {
            return Err(format!("token contains path separator '/': {}", token));
        }

        let is_whitelisted = wrappers.contains(token)
            || env_vars.iter().any(|name| {
                token.starts_with(name)
                    && token.chars().nth(name.len()) == Some('=')
            })
            || arg_prefixes.iter().any(|prefix| token.starts_with(prefix));

        if !is_whitelisted {
            return Err(format!("unknown launch option token: {}", token));
        }
    }

    if command_count != 1 {
        return Err(format!(
            "launch_options must contain %command% exactly once, found {}",
            command_count
        ));
    }

    Ok(())
}

/// A community-sourced launch-option set returned by the recommendations
/// endpoint. Display-only: never auto-applied.
#[derive(Debug, Clone, Deserialize)]
pub struct CommunityRecommendation {
    pub launch_options: String,
    pub submissions: u64,
    #[serde(default)]
    pub fps_avg: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
struct RecommendationsResponse {
    #[serde(default)]
    recommendations: Vec<CommunityRecommendation>,
}

/// Fetch community recommendations for the given game and hardware bucket.
///
/// Returns an empty vector when telemetry is disabled, when the server cannot
/// be reached, or when the response cannot be parsed. Every returned row is
/// re-validated against the whitelist; poisoned rows are dropped and logged.
pub fn fetch_recommendations<T: HttpTransport>(
    transport: &T,
    settings: &AppSettings,
    game_id: &str,
    bucket: &str,
) -> Vec<CommunityRecommendation> {
    if !settings.telemetry_enabled() {
        return Vec::new();
    }

    let endpoint = settings.telemetry_endpoint.trim_end_matches('/');
    let url = format!("{}/recommendations?game_id={}&bucket={}", endpoint, game_id, bucket);

    let response = match transport.get_json(&url) {
        Ok(v) => v,
        Err(e) => {
            tracing::info!("Failed to fetch community recommendations: {}", e);
            return Vec::new();
        }
    };

    let parsed: RecommendationsResponse = match serde_json::from_value(response) {
        Ok(r) => r,
        Err(e) => {
            tracing::info!("Failed to parse community recommendations: {}", e);
            return Vec::new();
        }
    };

    let mut valid = Vec::new();
    for rec in parsed.recommendations {
        if let Err(e) = validate_launch_options(&rec.launch_options) {
            tracing::warn!("Dropping poisoned community recommendation: {}", e);
            continue;
        }
        valid.push(rec);
    }
    valid
}

/// Posts a submission to `{endpoint}/submissions` only when telemetry is enabled.
pub fn submit<T: HttpTransport>(
    transport: &T,
    settings: &AppSettings,
    submission: &Submission,
) -> Result<(), String> {
    if !settings.telemetry_enabled() {
        return Ok(());
    }
    let endpoint = settings.telemetry_endpoint.trim_end_matches('/');
    let url = format!("{}/submissions", endpoint);
    let body = serde_json::to_value(submission).map_err(|e| e.to_string())?;
    transport.post_json(&url, &body)
}

#[cfg(test)]
pub struct MockTransport {
    pub posts: std::sync::Mutex<Vec<(String, serde_json::Value)>>,
    pub get_response: std::sync::Mutex<Option<Result<serde_json::Value, String>>>,
}

#[cfg(test)]
impl MockTransport {
    pub fn new() -> Self {
        Self {
            posts: std::sync::Mutex::new(Vec::new()),
            get_response: std::sync::Mutex::new(None),
        }
    }

    pub fn set_get_response(&self, response: Result<serde_json::Value, String>) {
        *self.get_response.lock().unwrap() = Some(response);
    }
}

#[cfg(test)]
impl HttpTransport for MockTransport {
    fn post_json(&self, url: &str, body: &serde_json::Value) -> Result<(), String> {
        self.posts.lock().unwrap().push((url.to_string(), body.clone()));
        Ok(())
    }

    fn get_json(&self, _url: &str) -> Result<serde_json::Value, String> {
        self.get_response
            .lock()
            .unwrap()
            .take()
            .unwrap_or_else(|| Ok(serde_json::json!({})))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_system_info() -> SystemInfo {
        SystemInfo {
            has_gamemode: true,
            has_mangohud: true,
            cpu_brand: "AMD Ryzen 9 3900XT 12-Core Processor".to_string(),
            ram_total_bytes: 33_664_311_296,
            distro: "cachyos".to_string(),
            kernel_version: "7.1.5-1-cachyos".to_string(),
            gpu: Some("10de:1e84".to_string()),
            gpu_vendor: Some("NVIDIA".to_string()),
            gpu_driver: Some("nvidia".to_string()),
            gpu_driver_version: Some("580.76.05".to_string()),
        }
    }

    #[test]
    fn telemetry_submit_skipped_when_consent_off() {
        let transport = MockTransport::new();
        let settings = AppSettings {
            telemetry_consent: Some(false),
            telemetry_endpoint: "https://telemetry.example.com/v1".to_string(),
            ..AppSettings::default()
        };
        let submission = build_submission(
            &fake_system_info(),
            "2379780".to_string(),
            "gamemoderun mangohud %command%".to_string(),
            Some(87.5),
        )
        .unwrap();

        submit(&transport, &settings, &submission).unwrap();
        assert!(transport.posts.lock().unwrap().is_empty());
    }

    #[test]
    fn telemetry_submit_posts_expected_json_when_enabled() {
        let transport = MockTransport::new();
        let settings = AppSettings {
            telemetry_consent: Some(true),
            telemetry_endpoint: "https://telemetry.example.com/v1".to_string(),
            ..AppSettings::default()
        };
        let submission = build_submission(
            &fake_system_info(),
            "2379780".to_string(),
            "gamemoderun mangohud DXVK_ASYNC=1 %command%".to_string(),
            Some(87.5),
        )
        .unwrap();

        submit(&transport, &settings, &submission).unwrap();

        let posts = transport.posts.lock().unwrap();
        assert_eq!(posts.len(), 1);
        let (url, body) = &posts[0];
        assert_eq!(url, "https://telemetry.example.com/v1/submissions");

        assert_eq!(body["fingerprint"], submission.fingerprint);
        assert_eq!(body["bucket"], submission.bucket);
        assert_eq!(body["app_version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(body["hardware"]["cpu_brand"], "AMD Ryzen 9 3900XT 12-Core Processor");
        assert_eq!(body["hardware"]["gpu"], "10de:1e84");
        assert_eq!(body["hardware"]["ram_bytes"], 33_664_311_296u64);
        assert_eq!(body["hardware"]["distro"], "cachyos");
        assert_eq!(body["hardware"]["kernel_version"], "7.1.5-1-cachyos");
        assert_eq!(body["hardware"]["gpu_driver"], "nvidia");
        assert_eq!(body["hardware"]["gpu_driver_version"], "580.76.05");
        assert!(body["hardware"].get("gpu_vendor").is_none());
        assert_eq!(body["game_id"], "2379780");
        assert_eq!(body["launch_options"], "gamemoderun mangohud DXVK_ASYNC=1 %command%");
        assert_eq!(body["fps_avg"], 87.5);
        assert!(body["submitted_at"].as_i64().unwrap() > 1_700_000_000);
    }

    #[test]
    fn telemetry_build_rejects_shell_chain() {
        let err = build_submission(
            &fake_system_info(),
            "2379780".to_string(),
            "; rm -rf / ; %command%".to_string(),
            None,
        )
        .unwrap_err();
        assert!(err.contains("forbidden character"), "unexpected error: {}", err);
    }

    #[test]
    fn telemetry_build_rejects_unknown_token() {
        let err = build_submission(
            &fake_system_info(),
            "2379780".to_string(),
            "gamemoderun evil_token %command%".to_string(),
            None,
        )
        .unwrap_err();
        assert!(err.contains("unknown launch option token"), "unexpected error: {}", err);
    }

    #[test]
    fn telemetry_build_rejects_missing_command() {
        let err = build_submission(
            &fake_system_info(),
            "2379780".to_string(),
            "gamemoderun mangohud".to_string(),
            None,
        )
        .unwrap_err();
        assert!(err.contains("%command%"), "unexpected error: {}", err);
    }

    #[test]
    fn telemetry_build_rejects_doubled_command() {
        let err = build_submission(
            &fake_system_info(),
            "2379780".to_string(),
            "%command% %command%".to_string(),
            None,
        )
        .unwrap_err();
        assert!(err.contains("%command%"), "unexpected error: {}", err);
    }

    #[test]
    fn telemetry_build_rejects_path_token() {
        let err = build_submission(
            &fake_system_info(),
            "2379780".to_string(),
            "gamemoderun MANGOHUD_LOG_FILE=/tmp/log %command%".to_string(),
            None,
        )
        .unwrap_err();
        assert!(err.contains("path separator"), "unexpected error: {}", err);
    }

    #[test]
    fn telemetry_build_rejects_oversized_options() {
        let big = "gamemoderun ".to_string()
            + &"x".repeat(512)
            + " %command%";
        let err = build_submission(
            &fake_system_info(),
            "2379780".to_string(),
            big,
            None,
        )
        .unwrap_err();
        assert!(err.contains("512 characters"), "unexpected error: {}", err);
    }

    #[test]
    fn telemetry_fetch_consent_off_returns_empty_vec() {
        let transport = MockTransport::new();
        let settings = AppSettings {
            telemetry_consent: Some(false),
            telemetry_endpoint: "https://telemetry.example.com/v1".to_string(),
            ..AppSettings::default()
        };
        let recs = fetch_recommendations(&transport, &settings, "2379780", "bucket123");
        assert!(recs.is_empty());
    }

    #[test]
    fn telemetry_fetch_transport_error_returns_empty_vec() {
        let transport = MockTransport::new();
        transport.set_get_response(Err("network timeout".to_string()));
        let settings = AppSettings {
            telemetry_consent: Some(true),
            telemetry_endpoint: "https://telemetry.example.com/v1".to_string(),
            ..AppSettings::default()
        };
        let recs = fetch_recommendations(&transport, &settings, "2379780", "bucket123");
        assert!(recs.is_empty());
    }

    #[test]
    fn telemetry_fetch_two_valid_rows_surfaced_in_order() {
        let transport = MockTransport::new();
        transport.set_get_response(Ok(serde_json::json!({
            "game_id": "2379780",
            "bucket": "bucket123",
            "recommendations": [
                { "launch_options": "gamemoderun %command%", "submissions": 312, "fps_avg": 91.2 },
                { "launch_options": "gamemoderun mangohud %command%", "submissions": 44, "fps_avg": 88.0 }
            ]
        })));
        let settings = AppSettings {
            telemetry_consent: Some(true),
            telemetry_endpoint: "https://telemetry.example.com/v1".to_string(),
            ..AppSettings::default()
        };
        let recs = fetch_recommendations(&transport, &settings, "2379780", "bucket123");
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].launch_options, "gamemoderun %command%");
        assert_eq!(recs[0].submissions, 312);
        assert_eq!(recs[0].fps_avg, Some(91.2));
        assert_eq!(recs[1].launch_options, "gamemoderun mangohud %command%");
        assert_eq!(recs[1].submissions, 44);
        assert_eq!(recs[1].fps_avg, Some(88.0));
    }

    #[test]
    fn telemetry_fetch_poisoned_row_dropped_valid_row_kept() {
        let transport = MockTransport::new();
        transport.set_get_response(Ok(serde_json::json!({
            "recommendations": [
                { "launch_options": "gamemoderun %command%", "submissions": 10, "fps_avg": 60.0 },
                { "launch_options": "bad; rm -rf %command%", "submissions": 1, "fps_avg": 0.0 }
            ]
        })));
        let settings = AppSettings {
            telemetry_consent: Some(true),
            telemetry_endpoint: "https://telemetry.example.com/v1".to_string(),
            ..AppSettings::default()
        };
        let recs = fetch_recommendations(&transport, &settings, "2379780", "bucket123");
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].launch_options, "gamemoderun %command%");
        assert_eq!(recs[0].submissions, 10);
    }

    #[test]
    fn telemetry_fetch_garbage_json_returns_empty_vec() {
        let transport = MockTransport::new();
        transport.set_get_response(Ok(serde_json::json!({
            "unexpected_field": 42
        })));
        let settings = AppSettings {
            telemetry_consent: Some(true),
            telemetry_endpoint: "https://telemetry.example.com/v1".to_string(),
            ..AppSettings::default()
        };
        let recs = fetch_recommendations(&transport, &settings, "2379780", "bucket123");
        assert!(recs.is_empty());
    }
}
