#![cfg(feature = "telemetry")]

use protonbuddy_lib::identity::IdentityTransport;
use protonbuddy_lib::models::SystemInfo;
use protonbuddy_lib::params::export_whitelist;
use protonbuddy_lib::settings::AppSettings;
use protonbuddy_lib::telemetry::{
    build_submission, fetch_recommendations, submit, HttpTransport,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use tempfile::TempDir;

/// Local mock transport visible to integration tests. The `MockTransport` inside
/// `telemetry.rs` is `#[cfg(test)]` and therefore not exported from the lib crate,
/// so this suite defines its own counting implementation of `HttpTransport`.
struct CountingTransport {
    posts: Mutex<Vec<(String, Option<String>, serde_json::Value)>>,
    gets: Mutex<Vec<String>>,
    get_response: Mutex<Option<Result<serde_json::Value, String>>>,
    post_count: AtomicUsize,
    get_count: AtomicUsize,
}

impl CountingTransport {
    fn new() -> Self {
        Self {
            posts: Mutex::new(Vec::new()),
            gets: Mutex::new(Vec::new()),
            get_response: Mutex::new(None),
            post_count: AtomicUsize::new(0),
            get_count: AtomicUsize::new(0),
        }
    }

    fn set_get_response(&self, response: Result<serde_json::Value, String>) {
        *self.get_response.lock().unwrap() = Some(response);
    }
}

impl HttpTransport for CountingTransport {
    fn post_json(&self, url: &str, body: &serde_json::Value) -> Result<(), String> {
        self.post_count.fetch_add(1, Ordering::SeqCst);
        self.posts
            .lock()
            .unwrap()
            .push((url.to_string(), None, body.clone()));
        Ok(())
    }

    fn post_json_response(
        &self,
        url: &str,
        body: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        self.post_count.fetch_add(1, Ordering::SeqCst);
        self.posts
            .lock()
            .unwrap()
            .push((url.to_string(), None, body.clone()));
        Ok(json!({
            "contributor_id": "11111111-1111-4111-8111-111111111111",
            "upload_token": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "consent_grant_id": "22222222-2222-4222-8222-222222222222"
        }))
    }

    fn post_json_bearer(
        &self,
        url: &str,
        token: &str,
        body: &serde_json::Value,
    ) -> Result<(), String> {
        self.post_count.fetch_add(1, Ordering::SeqCst);
        self.posts.lock().unwrap().push((
            url.to_string(),
            Some(token.to_string()),
            body.clone(),
        ));
        Ok(())
    }

    fn put_json_bearer(
        &self,
        url: &str,
        token: &str,
        body: &serde_json::Value,
    ) -> Result<(), String> {
        self.post_json_bearer(url, token, body)
    }

    fn get_json(&self, url: &str) -> Result<serde_json::Value, String> {
        self.get_count.fetch_add(1, Ordering::SeqCst);
        self.gets.lock().unwrap().push(url.to_string());
        self.get_response
            .lock()
            .unwrap()
            .take()
            .unwrap_or_else(|| Ok(json!({})))
    }

    fn get_json_bearer(
        &self,
        url: &str,
        token: &str,
    ) -> Result<serde_json::Value, String> {
        let _ = token;
        self.get_json(url)
    }
}

impl IdentityTransport for CountingTransport {
    fn post_json_response(
        &self,
        url: &str,
        body: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        HttpTransport::post_json_response(self, url, body)
    }
}

fn fixed_salt_setup() -> &'static (PathBuf, String) {
    static SETUP: OnceLock<(PathBuf, String)> = OnceLock::new();
    SETUP.get_or_init(|| {
        let tmp = TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let salt_dir = data_dir.join("protonbuddy");
        fs::create_dir_all(&salt_dir).unwrap();
        let salt_path = salt_dir.join("install_salt");
        let salt = "0123456789abcdef0123456789abcdef".to_string();
        fs::write(&salt_path, salt.as_bytes()).unwrap();
        // Leak the TempDir so the fixed salt file remains reachable for the
        // lifetime of the test process.
        let _ = Box::leak(Box::new(tmp));
        unsafe {
            env::set_var("XDG_DATA_HOME", &data_dir);
        }
        (data_dir, salt)
    })
}

fn fake_system_info() -> SystemInfo {
    SystemInfo {
        has_gamemode: true,
        has_mangohud: true,
        cpu_brand: "AMD Ryzen 9 3900XT 12-Core Processor".to_string(),
        ram_total_bytes: 33_664_311_296,
        distro: "cachyos".to_string(),
        kernel_version: "7.1.5-1-cachyos".to_string(),
        gpu: Some("10de:1e84".to_string()),
        gpu_vendor: Some("nvidia".to_string()),
        gpu_driver: Some("nvidia".to_string()),
        gpu_driver_version: Some("580.76.05".to_string()),
        compositor: None,
    }
}

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn expected_fingerprint(hw: &SystemInfo, salt: &str) -> String {
    let gpu = hw.gpu.as_deref().unwrap_or("");
    sha256_hex(&format!(
        "{}|{}|{}|{}|{}",
        hw.cpu_brand, gpu, hw.ram_total_bytes, hw.distro, salt
    ))
}

fn expected_bucket(hw: &SystemInfo) -> String {
    let gpu = hw.gpu.as_deref().unwrap_or("");
    let ram_class = hw.ram_total_bytes / (4 * 1024 * 1024 * 1024);
    sha256_hex(&format!("{}|{}|{}|{}", hw.cpu_brand, gpu, ram_class, hw.distro))
}

#[test]
fn consent_off_performs_zero_transport_calls() {
    let _ = fixed_salt_setup();
    let transport = CountingTransport::new();
    let settings_none = AppSettings {
        telemetry_consent: None,
        ..AppSettings::default()
    };
    let settings_false = AppSettings {
        telemetry_consent: Some(false),
        ..AppSettings::default()
    };

    let submission = build_submission(
        &fake_system_info(),
        "2379780".to_string(),
        "gamemoderun mangohud DXVK_ASYNC=1 %command%".to_string(),
        Some(87.5),
    )
    .unwrap();

    submit(&transport, &settings_none, &submission).unwrap();
    submit(&transport, &settings_false, &submission).unwrap();
    let recs_none = fetch_recommendations(&transport, &settings_none, "2379780", "bucket123");
    let recs_false = fetch_recommendations(&transport, &settings_false, "2379780", "bucket123");

    assert_eq!(transport.post_count.load(Ordering::SeqCst), 0);
    assert_eq!(transport.get_count.load(Ordering::SeqCst), 0);
    assert!(recs_none.is_empty());
    assert!(recs_false.is_empty());
}

#[test]
fn consent_true_valid_options_payload_matches_contract() {
    let (_, salt) = fixed_salt_setup();
    let hw = fake_system_info();
    let transport = CountingTransport::new();
    let settings = AppSettings {
        telemetry_consent: Some(true),
        api_endpoint: "https://api.example.com".to_string(),
        ..AppSettings::default()
    };

    let submission = build_submission(
        &hw,
        "2379780".to_string(),
        "gamemoderun mangohud DXVK_ASYNC=1 %command%".to_string(),
        Some(87.5),
    )
    .unwrap();

    submit(&transport, &settings, &submission).unwrap();

    let posts = transport.posts.lock().unwrap();
    assert!(
        posts
            .iter()
            .any(|(url, bearer, _)| url.ends_with("/v2/contributors") && bearer.is_none())
    );
    let donation = posts
        .iter()
        .find(|(url, bearer, _)| url.ends_with("/v2/submissions") && bearer.is_some())
        .expect("bearer donation");
    assert_eq!(
        donation.0,
        "https://api.example.com/v2/submissions"
    );
    assert!(
        !posts
            .iter()
            .any(|(url, bearer, _)| url.contains("/v1/submissions") && bearer.is_none())
    );

    let body = &donation.2;
    let submitted_at = body["submitted_at"].as_i64().unwrap();
    assert!(submitted_at > 1_700_000_000);

    let expected = json!({
        "fingerprint": expected_fingerprint(&hw, salt),
        "bucket": expected_bucket(&hw),
        "app_version": env!("CARGO_PKG_VERSION"),
        "hardware": {
            "cpu_brand": "AMD Ryzen 9 3900XT 12-Core Processor",
            "gpu": "10de:1e84",
            "ram_bytes": 33_664_311_296u64,
            "distro": "cachyos",
            "kernel_version": "7.1.5-1-cachyos",
            "gpu_driver": "nvidia",
            "gpu_driver_version": "580.76.05"
        },
        "game_id": "2379780",
        "launch_options": "gamemoderun mangohud DXVK_ASYNC=1 %command%",
        "fps_avg": 87.5,
        "submitted_at": submitted_at
    });

    assert_eq!(body, &expected);
    assert!(
        body["hardware"].get("gpu_vendor").is_none(),
        "gpu_vendor must not be sent to the server"
    );
}

#[test]
fn hostile_options_rejected_before_transport() {
    let _ = fixed_salt_setup();
    let hw = fake_system_info();
    let transport = CountingTransport::new();

    let oversized = "gamemoderun mangohud %command% ".to_string() + &"x".repeat(512);
    let cases: Vec<(&str, &str)> = vec![
        ("; rm -rf / ; %command%", "forbidden character"),
        ("gamemoderun evil_token %command%", "unknown launch option token"),
        (&oversized, "512 characters"),
        ("gamemoderun mangohud", "%command%"),
        (
            "gamemoderun MANGOHUD_LOG_FILE=/tmp/log %command%",
            "path separator",
        ),
    ];

    for (options, needle) in cases {
        let err = build_submission(&hw, "2379780".to_string(), options.to_string(), None)
            .unwrap_err();
        assert!(
            err.contains(needle),
            "options={options:?} err={err} needle={needle}"
        );
    }
    assert_eq!(transport.post_count.load(Ordering::SeqCst), 0);
}

#[test]
fn fetch_poisoned_response_drops_bad_keeps_good() {
    let _ = fixed_salt_setup();
    let transport = CountingTransport::new();
    transport.set_get_response(Ok(json!({
        "game_id": "2379780",
        "bucket": "bucket123",
        "recommendations": [
            { "launch_options": "gamemoderun %command%", "submissions": 10, "fps_avg": 60.0 },
            { "launch_options": "bad; rm -rf %command%", "submissions": 1, "fps_avg": 0.0 },
            { "launch_options": "gamemoderun mangohud %command%", "submissions": 5, "fps_avg": 55.0 }
        ]
    })));
    let settings = AppSettings {
        telemetry_consent: Some(true),
        api_endpoint: "https://api.example.com".to_string(),
        ..AppSettings::default()
    };

    let recs = fetch_recommendations(&transport, &settings, "2379780", "bucket123");

    assert_eq!(transport.get_count.load(Ordering::SeqCst), 1);
    assert_eq!(recs.len(), 2);
    assert_eq!(recs[0].launch_options, "gamemoderun %command%");
    assert_eq!(recs[0].submissions, 10);
    assert_eq!(recs[0].fps_avg, Some(60.0));
    assert_eq!(recs[1].launch_options, "gamemoderun mangohud %command%");
    assert_eq!(recs[1].submissions, 5);
    assert_eq!(recs[1].fps_avg, Some(55.0));
}

#[test]
fn whitelist_export_matches_validation_struct() {
    let exported = export_whitelist();
    let json = serde_json::to_value(&exported).unwrap();
    // Parse the exported JSON back into the same field types the telemetry
    // validator uses, without requiring a Deserialize impl on WhitelistExport.
    let parsed_version = json["version"].as_u64().unwrap() as u32;
    let parsed_wrappers: Vec<String> =
        serde_json::from_value(json["wrappers"].clone()).unwrap();
    let parsed_env_vars: Vec<String> =
        serde_json::from_value(json["env_vars"].clone()).unwrap();
    let parsed_prefixes: Vec<String> =
        serde_json::from_value(json["args_allowlist_prefixes"].clone()).unwrap();
    let parsed_max_args = json["max_args"].as_u64().unwrap() as usize;

    assert_eq!(exported.version, parsed_version);
    assert_eq!(exported.wrappers, parsed_wrappers);
    assert_eq!(exported.env_vars, parsed_env_vars);
    assert_eq!(exported.args_allowlist_prefixes, parsed_prefixes);
    assert_eq!(exported.max_args, parsed_max_args);

    // Required entries from the §3.1/§8 contract.
    assert!(exported.wrappers.contains(&"gamemoderun".to_string()));
    assert!(exported.env_vars.contains(&"DXVK_ASYNC".to_string()));

    // JSON surface assertions.
    let wrappers = json["wrappers"].as_array().unwrap();
    let env_vars = json["env_vars"].as_array().unwrap();
    assert!(wrappers.iter().any(|v| v == "gamemoderun"));
    assert!(env_vars.iter().any(|v| v == "DXVK_ASYNC"));
    assert!(env_vars.iter().any(|v| v == "PROTON_FORCE_LARGE_ADDRESS_AWARE"));
}

#[test]
fn recommendations_fetch_uses_api_base_v1_read_path() {
    let _ = fixed_salt_setup();
    let transport = CountingTransport::new();
    transport.set_get_response(Ok(json!({
        "recommendations": [
            { "launch_options": "gamemoderun %command%", "submissions": 10, "fps_avg": 60.0 }
        ]
    })));
    let settings = AppSettings {
        telemetry_consent: Some(true),
        api_endpoint: "https://api.example.com".to_string(),
        ..AppSettings::default()
    };
    let recs = fetch_recommendations(&transport, &settings, "2379780", "bucket123");
    assert_eq!(recs.len(), 1);
    let gets = transport.gets.lock().unwrap();
    assert_eq!(
        gets[0],
        "https://api.example.com/v1/recommendations?game_id=2379780&bucket=bucket123"
    );
}
