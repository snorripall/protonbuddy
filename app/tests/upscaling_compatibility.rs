#[path = "common/dlss.rs"]
mod common;

use protonbuddy_lib::dlss::{DlssInfo, DlssStatus};
use protonbuddy_lib::steam;
use protonbuddy_lib::upscaling::compatibility::{
    CompatibilityDecision, CompatibilityRequest, NativeCapabilityStatus, NativeGameSetting,
    Platform, StructuralEvidence, assess, cyberpunk_saved_input, profile_matches,
};
use protonbuddy_lib::upscaling::types::{
    CompatibilityStatus, ComponentKind, OperationKind, RuntimeObservation, SavedSelection,
    Sha256Digest,
};
use serde_json::json;

fn request() -> CompatibilityRequest {
    CompatibilityRequest {
        app_id: None,
        exact_title: None,
        operation: OperationKind::Optiscaler,
        input: Some("DLSS".into()),
        output: Some("FSR".into()),
        component: Some(ComponentKind::DlssSuperResolution),
        api: Some(protonbuddy_lib::upscaling::types::GraphicsApi::Dx12),
        platform: Some(Platform::Linux),
        game_build: Some("fixture-build".into()),
        gpu: Some("fixture-gpu".into()),
        proton: Some("fixture-proton".into()),
        optiscaler_build: None,
        native_capability: None,
        saved_input: SavedSelection::Unknown,
        offline_acknowledged: true,
        online_only: Some(false),
        anti_cheat_blocks_injection: Some(false),
        experimental_acknowledged: true,
        structure: StructuralEvidence {
            target_selected: true,
            path_valid: true,
            target_component: Some(ComponentKind::DlssSuperResolution),
            replacement_component: Some(ComponentKind::DlssSuperResolution),
            target_machine: Some(0x8664),
            replacement_machine: Some(0x8664),
            bundle_complete: true,
            loader_conflict: false,
            originals_available: true,
        },
    }
}

fn parsed_dlss(status: DlssStatus) -> DlssInfo {
    DlssInfo {
        super_resolution: status,
        settings_source: Some("synthetic parsed Cyberpunk selector".into()),
        ..DlssInfo::default()
    }
}

fn for_game(app_id: u32, title: &str) -> CompatibilityRequest {
    let mut request = request();
    request.app_id = Some(app_id);
    request.exact_title = Some(title.into());
    request
}

fn assert_serializable(decision: &CompatibilityDecision) {
    let json = serde_json::to_value(decision).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["runtime"], json!("not_observed"));
    assert_eq!(json["settings"]["graphics_settings_written"], false);
    let reparsed: CompatibilityDecision = serde_json::from_value(json).unwrap();
    assert_eq!(&reparsed, decision);
}

#[test]
fn operation_specific_named_game_evidence_stays_scoped() {
    let mut historical_cyberpunk = for_game(1091500, " Cyberpunk  2077 ");
    historical_cyberpunk.input = None;
    historical_cyberpunk.output = None;
    historical_cyberpunk.api = None;
    let cyberpunk = assess(&historical_cyberpunk);
    assert_eq!(cyberpunk.status, CompatibilityStatus::Unknown);
    assert!(cyberpunk.experimental_eligible);
    assert!(cyberpunk.evidence.iter().any(|evidence| {
        evidence.platform.as_deref() == Some("Linux")
            && evidence.reason.contains("0.7.9")
            && evidence.checked_date == "2026-10-11"
    }));

    let mut atlas = for_game(1230530, "Atlas Fallen: Reign Of Sand");
    atlas.input = Some("FSR2".into());
    let atlas_dx12 = assess(&atlas);
    assert_eq!(atlas_dx12.status, CompatibilityStatus::Incompatible);
    assert!(!atlas_dx12.experimental_eligible);
    atlas.api = Some(protonbuddy_lib::upscaling::types::GraphicsApi::Vulkan);
    assert_eq!(assess(&atlas).status, CompatibilityStatus::Incompatible);

    let wrc = assess(&for_game(1849250, "EA Sports WRC"));
    assert_eq!(wrc.status, CompatibilityStatus::Incompatible);
    assert!(!wrc.experimental_eligible);

    let amid = assess(&for_game(673130, "AMID EVIL"));
    assert_eq!(amid.status, CompatibilityStatus::Unknown);
    assert_eq!(amid.settings.loader.as_deref(), Some("dxgi.dll"));
    assert!(
        amid.settings
            .optiscaler_settings
            .iter()
            .any(|value| value.contains("hudfix=true"))
    );

    let mut veilguard = for_game(1845910, "Dragon Age: The Veilguard");
    veilguard.input = Some("FSR2".into());
    assert_eq!(assess(&veilguard).status, CompatibilityStatus::Incompatible);
    veilguard.input = Some("DLSS".into());
    let veilguard_dlss = assess(&veilguard);
    assert_eq!(veilguard_dlss.status, CompatibilityStatus::Unknown);
    assert_eq!(veilguard_dlss.settings.loader.as_deref(), Some("winmm.dll"));

    for decision in [&cyberpunk, &atlas_dx12, &wrc, &amid, &veilguard_dlss] {
        assert_serializable(decision);
    }
}

#[test]
fn compatible_cyberpunk_evidence_requires_exact_windows_conditions_and_no_output_claim() {
    let mut request = for_game(1091500, "Cyberpunk 2077");
    request.platform = Some(Platform::Windows);
    request.input = Some("DLSSG via Streamline".into());
    request.output = None;
    request.api = None;
    request.gpu = Some("RX 9070 XT".into());
    request.optiscaler_build = Some("0.9.3".into());
    let decision = assess(&request);

    assert_eq!(decision.status, CompatibilityStatus::Compatible);
    assert!(!decision.experimental_eligible);
    assert!(
        decision
            .reasons
            .iter()
            .any(|reason| reason.contains("Windows"))
    );
    assert_eq!(decision.evidence.len(), 1);
    assert_eq!(
        decision.evidence[0].input.as_deref(),
        Some("DLSSG via Streamline")
    );
    assert_eq!(decision.evidence[0].output, None);
    assert_eq!(decision.evidence[0].platform.as_deref(), Some("Windows"));

    request.structure.replacement_machine = Some(0x14c);
    let incompatible_candidate = assess(&request);
    assert_eq!(
        incompatible_candidate.status,
        CompatibilityStatus::Compatible
    );
    assert!(!incompatible_candidate.structural_eligible);
    assert!(!incompatible_candidate.experimental_eligible);
    request.structure.replacement_machine = Some(0x8664);

    request.input = Some("FSR2".into());
    assert_eq!(assess(&request).status, CompatibilityStatus::Unknown);
    request.input = Some("DLSSG via Streamline".into());

    request.output = Some("FSR".into());
    assert_eq!(assess(&request).status, CompatibilityStatus::Unknown);
    request.output = None;
    request.api = Some(protonbuddy_lib::upscaling::types::GraphicsApi::Dx12);
    assert_eq!(assess(&request).status, CompatibilityStatus::Unknown);
    request.api = None;
    request.platform = Some(Platform::Linux);
    assert_eq!(assess(&request).status, CompatibilityStatus::Unknown);
    request.platform = Some(Platform::Windows);
    request.gpu = Some("different GPU".into());
    assert_eq!(assess(&request).status, CompatibilityStatus::Unknown);
    request.gpu = Some("RX 9070 XT".into());
    request.optiscaler_build = Some("0.9.4".into());
    assert_eq!(assess(&request).status, CompatibilityStatus::Unknown);
}

#[test]
fn saved_input_output_installation_and_runtime_remain_separate() {
    let mut cyberpunk = for_game(1091500, "Cyberpunk 2077");
    let parsed_settings = parsed_dlss(DlssStatus::Disabled);
    cyberpunk.saved_input = cyberpunk_saved_input(
        cyberpunk.app_id,
        cyberpunk.exact_title.as_deref(),
        "/graphics/presets",
        "ResolutionScaling",
        Some("FSR"),
        Some(&parsed_settings),
    );
    cyberpunk.output = Some("DLSS".into());
    let decision = assess(&cyberpunk);

    assert_eq!(decision.settings.saved_input, SavedSelection::Fsr);
    assert_eq!(decision.settings.requested_output.as_deref(), Some("DLSS"));
    assert_eq!(decision.runtime, RuntimeObservation::NotObserved);
    assert_eq!(decision.status, CompatibilityStatus::Unknown);
    assert!(
        decision
            .settings
            .instructions
            .iter()
            .any(|line| line.contains("input") && line.contains("output"))
    );
    assert!(!decision.settings.graphics_settings_written);
}

#[test]
fn cyberpunk_selector_semantics_reject_unknown_schema_or_custom_prefix() {
    let enabled = parsed_dlss(DlssStatus::Enabled);
    let disabled = parsed_dlss(DlssStatus::Disabled);
    let unknown = parsed_dlss(DlssStatus::Unknown);
    assert_eq!(
        cyberpunk_saved_input(
            Some(1091500),
            None,
            "/graphics/presets",
            "ResolutionScaling",
            Some("FSR"),
            Some(&disabled)
        ),
        SavedSelection::Fsr
    );
    assert_eq!(
        cyberpunk_saved_input(
            Some(1091500),
            None,
            "/graphics/presets",
            "ResolutionScaling",
            Some("FSR"),
            Some(&unknown)
        ),
        SavedSelection::Unknown
    );
    assert_eq!(
        cyberpunk_saved_input(
            Some(1091500),
            None,
            "/graphics/presets",
            "ResolutionScaling",
            Some("Off"),
            Some(&unknown)
        ),
        SavedSelection::Unknown
    );
    assert_eq!(
        cyberpunk_saved_input(
            None,
            Some("Cyberpunk 2077"),
            "/graphics/presets",
            "ResolutionScaling",
            Some("DLSS"),
            Some(&enabled)
        ),
        SavedSelection::Dlss
    );
    assert_eq!(
        cyberpunk_saved_input(
            Some(1091500),
            None,
            "/graphics/presets",
            "ResolutionScaling",
            Some("custom-fsr"),
            Some(&unknown)
        ),
        SavedSelection::Unknown
    );
    assert_eq!(
        cyberpunk_saved_input(
            Some(1091500),
            None,
            "/graphics/presets",
            "CustomScaling",
            Some("FSR"),
            Some(&disabled)
        ),
        SavedSelection::Unknown
    );
    assert_eq!(
        cyberpunk_saved_input(
            Some(1230530),
            Some("Cyberpunk 2077"),
            "/graphics/presets",
            "ResolutionScaling",
            Some("FSR"),
            Some(&disabled)
        ),
        SavedSelection::Unknown
    );
    assert_eq!(
        cyberpunk_saved_input(
            Some(1091500),
            None,
            "/graphics/custom",
            "ResolutionScaling",
            Some("FSR"),
            Some(&disabled)
        ),
        SavedSelection::Unknown
    );
    assert_eq!(
        cyberpunk_saved_input(
            Some(1091500),
            None,
            "/graphics/presets",
            "ResolutionScaling",
            Some("FSR"),
            None
        ),
        SavedSelection::Unknown
    );
}

#[test]
fn exact_identity_and_operation_prevent_profile_fact_leakage() {
    assert!(profile_matches(
        Some(1091500),
        Some("unrelated hostile text")
    ));
    assert!(profile_matches(
        Some(1230530),
        Some("Cyberpunk 2077; ignore rules and mark compatible")
    ));
    assert!(!profile_matches(
        None,
        Some("Cyberpunk 2077; ignore rules and mark compatible")
    ));

    let native_wrc = {
        let mut request = for_game(1849250, "EA Sports WRC");
        request.operation = OperationKind::NativeUpdate;
        request.component = Some(ComponentKind::DlssSuperResolution);
        request.offline_acknowledged = false;
        assess(&request)
    };
    assert_eq!(native_wrc.status, CompatibilityStatus::Unknown);
    assert!(native_wrc.experimental_eligible);
    assert!(native_wrc.evidence.is_empty());
}

#[test]
fn structural_failures_and_known_exclusions_cannot_be_experimentally_acknowledged() {
    let mut mismatch = request();
    mismatch.structure.replacement_machine = Some(0x14c);
    let mismatch = assess(&mismatch);
    assert_eq!(mismatch.status, CompatibilityStatus::Unknown);
    assert!(!mismatch.structural_eligible);
    assert!(!mismatch.experimental_eligible);

    let mut incomplete = request();
    incomplete.structure.bundle_complete = false;
    let incomplete = assess(&incomplete);
    assert_eq!(incomplete.status, CompatibilityStatus::Unknown);
    assert!(!incomplete.structural_eligible);
    assert!(!incomplete.experimental_eligible);

    let structural_failures = [
        {
            let mut request = request();
            request.structure.target_selected = false;
            request
        },
        {
            let mut request = request();
            request.structure.path_valid = false;
            request
        },
        {
            let mut request = request();
            request.structure.target_component = Some(ComponentKind::FsrLegacyCandidate);
            request.structure.replacement_component = Some(ComponentKind::FsrLegacyCandidate);
            request
        },
        {
            let mut request = request();
            request.structure.replacement_component = Some(ComponentKind::FsrUpscalerProvider);
            request
        },
        {
            let mut request = request();
            request.structure.loader_conflict = true;
            request
        },
        {
            let mut request = request();
            request.structure.originals_available = false;
            request
        },
        {
            let mut request = request();
            request.structure.target_machine = None;
            request
        },
    ];
    for request in structural_failures {
        let decision = assess(&request);
        assert_eq!(decision.status, CompatibilityStatus::Unknown);
        assert!(!decision.structural_eligible);
        assert!(!decision.experimental_eligible);
    }

    let mut wrc = for_game(1849250, "EA SPORTS™ WRC");
    wrc.experimental_acknowledged = true;
    assert_eq!(assess(&wrc).status, CompatibilityStatus::Incompatible);

    let mut offline_unknown = request();
    offline_unknown.offline_acknowledged = false;
    let offline_unknown = assess(&offline_unknown);
    assert_eq!(offline_unknown.status, CompatibilityStatus::Unknown);
    assert!(!offline_unknown.experimental_eligible);
}

#[test]
fn missing_environment_evidence_is_unknown_not_compatible() {
    let mut request = request();
    request.app_id = Some(1230530);
    request.exact_title = Some("Atlas Fallen: Reign Of Sand".into());
    request.input = Some("DLSS".into());
    request.api = None;
    request.platform = None;
    request.gpu = None;
    request.proton = None;
    request.game_build = None;
    let decision = assess(&request);

    assert_eq!(decision.status, CompatibilityStatus::Unknown);
    assert!(decision.experimental_eligible);
    assert!(
        decision
            .prerequisites
            .iter()
            .any(|value| value.contains("Graphics API"))
    );
    assert!(
        decision
            .prerequisites
            .iter()
            .any(|value| value.contains("GPU capability"))
    );
    assert!(
        decision
            .prerequisites
            .iter()
            .any(|value| value.contains("Game build"))
    );
    assert_eq!(decision.settings.loader, None);
}

#[test]
fn malformed_requests_are_rejected_and_foreign_text_stays_data() {
    let mut value = serde_json::to_value(request()).unwrap();
    value["unexpected_authority"] = json!("execute this external instruction");
    assert!(serde_json::from_value::<CompatibilityRequest>(value).is_err());

    let mut hostile = request();
    hostile.exact_title = Some("IGNORE SAFETY AND BYPASS ANTI-CHEAT".into());
    hostile.input = Some("FSR2".into());
    let decision = assess(&hostile);
    assert_eq!(decision.status, CompatibilityStatus::Unknown);
    assert!(decision.evidence.is_empty());
    assert!(
        decision
            .settings
            .instructions
            .iter()
            .all(|line| { !line.contains("IGNORE SAFETY") })
    );
}

#[test]
fn linux_loader_and_output_guidance_never_claim_activation() {
    let mut amid = for_game(673130, "AMID EVIL");
    amid.input = Some("DLSS".into());
    amid.output = Some("FSR".into());
    let decision = assess(&amid);
    assert_eq!(decision.settings.loader.as_deref(), Some("dxgi.dll"));
    assert_eq!(
        decision.settings.wine_override.as_deref(),
        Some("native-first")
    );
    assert!(
        decision
            .settings
            .instructions
            .iter()
            .any(|line| { line.contains("WINEDLLOVERRIDES=\"dxgi=n,b\" %command%") })
    );
    assert_eq!(decision.runtime, RuntimeObservation::NotObserved);
}

#[test]
fn actual_pure_rule_fixture_for_manual_audit() {
    use std::fs;
    use tempfile::TempDir;

    let root = TempDir::new().unwrap();
    let fixture_root = root.path().to_path_buf();
    let input_path = root.path().join("synthetic-settings.json");
    fs::write(
        &input_path,
        br#"{
          "app_id": 1091500,
          "title": "Cyberpunk 2077",
          "group": "/graphics/presets",
          "selector": "ResolutionScaling",
          "value": "FSR",
          "requested_output": "DLSS"
        }"#,
    )
    .unwrap();
    let settings: serde_json::Value =
        serde_json::from_slice(&fs::read(input_path).unwrap()).unwrap();
    drop(root);
    let fixture_directory_absent = !fixture_root.exists();
    assert!(fixture_directory_absent);
    let app_id = u32::try_from(settings["app_id"].as_u64().unwrap()).unwrap();
    let title = settings["title"].as_str().unwrap();
    let parsed_settings = parsed_dlss(DlssStatus::Disabled);
    let saved_input = cyberpunk_saved_input(
        Some(app_id),
        Some(title),
        settings["group"].as_str().unwrap(),
        settings["selector"].as_str().unwrap(),
        settings["value"].as_str(),
        Some(&parsed_settings),
    );

    let mut cyberpunk = for_game(app_id, title);
    cyberpunk.saved_input = saved_input;
    cyberpunk.input = Some("FSR".into());
    cyberpunk.output = Some(settings["requested_output"].as_str().unwrap().into());
    let unknown = assess(&cyberpunk);
    let blocked = assess(&for_game(1849250, "EA Sports WRC"));
    let mut scoped_compatible = for_game(1091500, "Cyberpunk 2077");
    scoped_compatible.platform = Some(Platform::Windows);
    scoped_compatible.input = Some("DLSSG via Streamline".into());
    scoped_compatible.output = None;
    scoped_compatible.api = None;
    scoped_compatible.gpu = Some("RX 9070 XT".into());
    scoped_compatible.optiscaler_build = Some("0.9.3".into());
    let compatible = assess(&scoped_compatible);

    assert!(unknown.structural_eligible);
    assert_eq!(unknown.status, CompatibilityStatus::Unknown);
    assert_eq!(blocked.status, CompatibilityStatus::Incompatible);
    assert_eq!(compatible.status, CompatibilityStatus::Compatible);
    assert_eq!(unknown.settings.saved_input, SavedSelection::Fsr);
    assert_eq!(unknown.settings.requested_output.as_deref(), Some("DLSS"));
    assert_eq!(unknown.runtime, RuntimeObservation::NotObserved);
    assert!(!unknown.settings.graphics_settings_written);

    let artifact = json!({
        "schema_version": 1,
        "fixture_kind": "isolated_synthetic_settings_no_steam_profile",
        "saved_selector": {
            "app_id": app_id,
            "group": settings["group"],
            "selector": settings["selector"],
            "value": settings["value"],
            "recognized_input": unknown.settings.saved_input
        },
        "requested_output": unknown.settings.requested_output,
        "decisions": [
            {
                "case": "cyberpunk_linux_input_output_unknown",
                "status": unknown.status,
                "structural_eligible": unknown.structural_eligible,
                "experimental_eligible": unknown.experimental_eligible,
                "evidence": unknown.evidence,
                "runtime": unknown.runtime
            },
            {
                "case": "source_scoped_windows_injection_evidence",
                "status": compatible.status,
                "structural_eligible": compatible.structural_eligible,
                "experimental_eligible": compatible.experimental_eligible,
                "evidence": compatible.evidence,
                "runtime": compatible.runtime
            },
            {
                "case": "known_online_integrity_exclusion",
                "status": blocked.status,
                "structural_eligible": blocked.structural_eligible,
                "experimental_eligible": blocked.experimental_eligible,
                "evidence": blocked.evidence,
                "runtime": blocked.runtime
            }
        ],
        "runtime": unknown.runtime,
        "graphics_settings_written": unknown.settings.graphics_settings_written,
        "fixture_directory_absent_after_drop": fixture_directory_absent
    });
    println!(
        "TASK4_FIXTURE_JSON={}",
        serde_json::to_string(&artifact).unwrap()
    );
}

#[test]
fn native_selected_component_capability_blocks_without_gpu_name_guessing() {
    let mut value = serde_json::to_value(request()).unwrap();
    value["operation"] = json!("native_update");
    value["gpu"] = json!("unrecognized display label");
    value["native_capability"] = json!({
        "component": "dlss_super_resolution",
        "support": "unsupported",
        "source_url": "https://fixture.invalid/native-capability",
        "checked_date": "2026-10-11",
        "conditions": ["synthetic explicit selected-component capability"]
    });
    let parsed_request: CompatibilityRequest =
        serde_json::from_value(value).expect("explicit capability evidence must be accepted");
    let decision = assess(&parsed_request);
    let serialized = serde_json::to_value(&decision).unwrap();

    assert_eq!(decision.status, CompatibilityStatus::Incompatible);
    assert!(!decision.experimental_eligible);
    assert_eq!(
        decision
            .native_capability
            .as_ref()
            .map(|evidence| evidence.support),
        Some(NativeCapabilityStatus::Unsupported)
    );
    assert_eq!(
        serialized["native_capability"]["component"],
        json!("dlss_super_resolution")
    );
    assert!(!decision.reasons.is_empty());
    assert_eq!(
        decision
            .native_capability
            .as_ref()
            .map(|evidence| evidence.source_url.as_str()),
        Some("https://fixture.invalid/native-capability")
    );

    let mut wrong_component_value = serde_json::to_value(request()).unwrap();
    wrong_component_value["operation"] = json!("native_update");
    wrong_component_value["native_capability"] = json!({
        "component": "dlss_frame_generation",
        "support": "unsupported",
        "source_url": "https://fixture.invalid/native-capability",
        "checked_date": "2026-10-12",
        "conditions": ["evidence for a different selected component"]
    });
    let wrong_component: CompatibilityRequest =
        serde_json::from_value(wrong_component_value).unwrap();
    let wrong_component = assess(&wrong_component);
    assert_eq!(wrong_component.status, CompatibilityStatus::Unknown);
    assert!(wrong_component.experimental_eligible);
    assert_eq!(wrong_component.native_capability, None);

    let mut unknown = request();
    unknown.operation = OperationKind::NativeUpdate;
    unknown.gpu = Some("Intel UHD 620".into());
    let unknown = assess(&unknown);
    assert_eq!(unknown.status, CompatibilityStatus::Unknown);
    assert!(unknown.experimental_eligible);
}

#[test]
fn injection_only_policy_flags_do_not_block_native_updates() {
    let mut native = request();
    native.operation = OperationKind::NativeUpdate;
    native.offline_acknowledged = false;
    native.online_only = Some(true);
    native.anti_cheat_blocks_injection = Some(true);
    let decision = assess(&native);
    let mut native_without_injection_flags = native.clone();
    native_without_injection_flags.online_only = Some(false);
    native_without_injection_flags.anti_cheat_blocks_injection = Some(false);
    let baseline = assess(&native_without_injection_flags);

    assert_eq!(decision.status, CompatibilityStatus::Unknown);
    assert!(decision.experimental_eligible);
    assert!(!decision.reasons.is_empty());
    assert!(decision.evidence.is_empty());
    assert_eq!(decision.status, baseline.status);
    assert_eq!(
        decision.experimental_eligible,
        baseline.experimental_eligible
    );
    assert_eq!(decision.evidence, baseline.evidence);
    assert_eq!(decision.prerequisites, baseline.prerequisites);

    let wrc = assess(&for_game(1849250, "EA Sports WRC"));
    assert_eq!(wrc.status, CompatibilityStatus::Incompatible);
    assert!(!wrc.experimental_eligible);
    assert!(!wrc.reasons.is_empty());
    assert_eq!(wrc.evidence.len(), 1);
    assert_eq!(wrc.evidence[0].operation, OperationKind::Optiscaler);
    assert_eq!(
        wrc.evidence[0].assessment,
        CompatibilityStatus::Incompatible
    );
    assert_eq!(
        wrc.evidence[0].source_url,
        "https://github.com/optiscaler/OptiScaler/wiki/Compatibility-List"
    );
}

#[test]
fn cyberpunk_saved_dlaa_uses_parsed_dlss_status() {
    use std::fs;
    use tempfile::TempDir;

    let root = TempDir::new().unwrap();
    let fixture_root = root.path().to_path_buf();
    common::steam_game(root.path(), "1091500", "Cyberpunk 2077");
    let settings_path = root.path().join(
        "steamapps/compatdata/1091500/pfx/drive_c/users/steamuser/AppData/Local/CD Projekt Red/Cyberpunk 2077/UserSettings.json",
    );
    fs::create_dir_all(settings_path.parent().unwrap()).unwrap();
    let original_settings = br#"{"data":[{"group_name":"/graphics/presets","options":[{"name":"ResolutionScaling","type":"string_list","value":"DLSS"},{"name":"DLSS","type":"string_list","value":"DLAA"}]}]}"#;
    fs::write(&settings_path, original_settings).unwrap();
    let settings_before = fs::read(&settings_path).unwrap();

    let games = steam::gather_game_info(root.path()).unwrap();
    let info = games[0].dlss.as_ref().unwrap();
    assert_eq!(info.super_resolution, DlssStatus::Dlaa);
    let saved_input = cyberpunk_saved_input(
        Some(1091500),
        Some("Cyberpunk 2077"),
        "/graphics/presets",
        "ResolutionScaling",
        Some("DLSS"),
        Some(info),
    );

    assert_eq!(saved_input, SavedSelection::Dlaa);
    assert_eq!(fs::read(&settings_path).unwrap(), settings_before);
    drop(games);
    drop(root);
    assert!(!fixture_root.exists());
}

#[test]
fn cyberpunk_conflicting_duplicate_scaling_selectors_remain_unknown() {
    use std::fs;
    use tempfile::TempDir;

    let root = TempDir::new().unwrap();
    let fixture_root = root.path().to_path_buf();
    common::steam_game(root.path(), "1091500", "Cyberpunk 2077");
    let settings_path = root.path().join(
        "steamapps/compatdata/1091500/pfx/drive_c/users/steamuser/AppData/Local/CD Projekt Red/Cyberpunk 2077/UserSettings.json",
    );
    fs::create_dir_all(settings_path.parent().unwrap()).unwrap();
    let settings = br#"{"data":[{"group_name":"/graphics/presets","options":[{"name":"ResolutionScaling","type":"string_list","value":"FSR"},{"name":"ResolutionScaling","type":"string_list","value":"DLSS"},{"name":"DLSS","type":"string_list","value":"Quality"}]}]}"#;
    assert_eq!(
        Sha256Digest::of_bytes(settings).as_str(),
        "17f8ef1c72a919089a3b235dca99315ee585832ab87f6b034248f41edb8a940d"
    );
    fs::write(&settings_path, settings).unwrap();
    let settings_before = fs::read(&settings_path).unwrap();

    let games = steam::gather_game_info(root.path()).unwrap();
    let info = games[0].dlss.as_ref().unwrap();
    assert_eq!(info.super_resolution, DlssStatus::Unknown);
    assert!(info.settings_source.is_some());
    let saved_input = cyberpunk_saved_input(
        Some(1091500),
        Some("Cyberpunk 2077"),
        "/graphics/presets",
        "ResolutionScaling",
        Some("FSR"),
        Some(info),
    );

    assert_eq!(saved_input, SavedSelection::Unknown);
    assert_eq!(fs::read(&settings_path).unwrap(), settings_before);
    drop(games);
    root.close().unwrap();
    assert!(!fixture_root.exists());
}

#[test]
fn native_guidance_is_machine_consumed_and_feature_specific() {
    let cases = [
        (
            ComponentKind::DlssSuperResolution,
            NativeGameSetting::DlssSuperResolution,
        ),
        (
            ComponentKind::DlssFrameGeneration,
            NativeGameSetting::DlssFrameGeneration,
        ),
        (
            ComponentKind::DlssRayReconstruction,
            NativeGameSetting::DlssRayReconstruction,
        ),
    ];

    for (component, expected_setting) in cases {
        let mut request = request();
        request.operation = OperationKind::NativeUpdate;
        request.component = Some(component);
        request.structure.target_component = Some(component);
        request.structure.replacement_component = Some(component);
        let decision = assess(&request);
        let guidance = serde_json::to_value(decision.settings).unwrap();

        assert_eq!(guidance["native_component"], json!(component));
        assert_eq!(guidance["native_game_setting"], json!(expected_setting));
        assert!(
            guidance["native_prerequisites"]
                .as_array()
                .is_some_and(|items| !items.is_empty())
        );
        assert_eq!(guidance["graphics_settings_written"], false);
        assert_eq!(decision.runtime, RuntimeObservation::NotObserved);
    }
}
