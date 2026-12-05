use super::*;

#[test]
fn unknown_context_does_not_recommend_runtime_overrides() {
    // Given
    let info = test_system_info(None, false, false);
    // When
    let suggestions = suggest_optimal_params(12345, &info, "arch");
    // Then
    assert!(suggestions.is_empty(), "{suggestions:?}");
}

#[test]
fn launch_option_tokens_preserve_quotes_and_escapes() {
    // Given
    let options = concat!(
        "\t",
        r#"DXVK_CONFIG="dxgi.maxDeviceMemory = 9216" OTHER='two words' "#,
        r#"PATH=two\ words wrapper\ name %command%"#,
        "\n",
        r#"--name="say \"hello\"" 'a\b' "#
    );

    // When
    let tokens = launch_option_tokens(options);

    // Then
    assert_eq!(
        tokens,
        vec![
            r#"DXVK_CONFIG="dxgi.maxDeviceMemory = 9216""#,
            "OTHER='two words'",
            r#"PATH=two\ words"#,
            r#"wrapper\ name"#,
            "%command%",
            r#"--name="say \"hello\"""#,
            r#"'a\b'"#,
        ]
    );
}

#[test]
fn launch_option_tokens_preserve_shell_word_boundaries() {
    // Given
    let cases = [
        (" \t\n", vec![]),
        (
            r#"'' "" a"b c"'d e'"#,
            vec!["''", r#""""#, r#"a"b c"'d e'"#],
        ),
        (r#"a\\ b a\\\ b"#, vec![r#"a\\"#, "b", r#"a\\\ b"#]),
        (r#"'a\' b "c\\" d"#, vec![r#"'a\'"#, "b", r#""c\\""#, "d"]),
        ("é\\ space\t日本語", vec!["é\\ space", "日本語"]),
        ("unfinished 'two words", vec!["unfinished", "'two words"]),
        ("trailing\\", vec!["trailing\\"]),
    ];

    for (options, expected) in cases {
        // When
        let tokens = launch_option_tokens(options);

        // Then
        assert_eq!(tokens, expected, "{options}");
    }
}

fn test_system_info(
    gpu_vendor: Option<&str>,
    has_gamemode: bool,
    has_mangohud: bool,
) -> SystemInfo {
    SystemInfo {
        has_gamemode,
        has_mangohud,
        cpu_brand: "test".to_string(),
        ram_total_bytes: 0,
        distro: "arch".to_string(),
        kernel_version: "1".to_string(),
        gpu: None,
        gpu_vendor: gpu_vendor.map(|s| s.to_string()),
        gpu_driver: None,
        gpu_driver_version: None,
        compositor: None,
    }
}

#[test]
fn whitelist_export_contains_expected_entries() {
    let json = serde_json::to_value(export_whitelist()).unwrap();
    let wrappers = json["wrappers"].as_array().unwrap();
    let env_vars = json["env_vars"].as_array().unwrap();

    assert!(
        wrappers.iter().any(|v| v.as_str() == Some("gamemoderun")),
        "wrappers should contain gamemoderun"
    );
    assert!(
        env_vars
            .iter()
            .any(|v| v.as_str() == Some("PROTON_FORCE_LARGE_ADDRESS_AWARE")),
        "env_vars should contain PROTON_FORCE_LARGE_ADDRESS_AWARE"
    );
    assert!(
        env_vars.iter().any(|v| v.as_str() == Some("DXVK_ASYNC")),
        "env_vars should contain DXVK_ASYNC"
    );
    assert!(
        env_vars.iter().any(|v| v.as_str() == Some("RADV_PERFTEST")),
        "env_vars should contain RADV_PERFTEST"
    );
}

#[test]
fn nvidia_metadata_does_not_warrant_runtime_overrides() {
    // Given
    let info = test_system_info(Some("nvidia"), false, false);
    // When
    let suggestions = suggest_optimal_params(12345, &info, "arch");
    // Then
    assert!(suggestions.is_empty());
}

#[test]
fn absent_gamemode_excludes_gamemoderun() {
    // Given
    let info = test_system_info(Some("amd"), false, true);
    // When
    let suggestions = suggest_optimal_params(12345, &info, "arch");
    // Then
    assert!(suggestions.is_empty());
}

#[test]
fn detected_tools_only_offer_optional_gamemode() {
    // Given
    let info = test_system_info(Some("amd"), true, true);
    // When
    let suggestions = suggest_optimal_params(12345, &info, "arch");
    // Then
    assert_eq!(suggestions, ["gamemoderun"]);
}

#[test]
fn intel_metadata_does_not_warrant_runtime_overrides() {
    // Given
    let info = test_system_info(Some("intel"), false, false);
    // When
    let suggestions = suggest_optimal_params(12345, &info, "arch");
    // Then
    assert!(suggestions.is_empty());
}

#[test]
fn breakdown_classifies_mixed_options_into_recognized_and_unrecognized() {
    let info = test_system_info(Some("amd"), true, true);
    let options = "DXVK_ASYNC=1 customwrapper %command% --flag";
    let breakdown = breakdown_launch_options(options, &info, "arch", 12345);

    let recognized: Vec<_> = breakdown
        .iter()
        .filter(|p| p.description != "Custom parameter")
        .collect();
    let unrecognized: Vec<_> = breakdown
        .iter()
        .filter(|p| p.description == "Custom parameter")
        .collect();

    assert_eq!(recognized.len(), 1, "expected exactly one recognized token");
    assert_eq!(recognized[0].name, "DXVK_ASYNC");
    assert_eq!(unrecognized.len(), 2, "expected two unrecognized tokens");
    assert!(
        unrecognized.iter().any(|p| p.name == "customwrapper"),
        "customwrapper should be unrecognized"
    );
    assert!(
        unrecognized.iter().any(|p| p.name == "--flag"),
        "--flag should be unrecognized"
    );
}

#[test]
fn breakdown_fully_whitelisted_string_has_zero_unrecognized() {
    let info = test_system_info(Some("amd"), true, true);
    let options = "DXVK_ASYNC=1 gamemoderun mangohud RADV_PERFTEST=all %command%";
    let breakdown = breakdown_launch_options(options, &info, "arch", 12345);
    let unrecognized: Vec<_> = breakdown
        .iter()
        .filter(|p| p.description == "Custom parameter")
        .collect();
    assert!(
        unrecognized.is_empty(),
        "all tokens in a fully-whitelisted string should be recognized, got {:?}",
        unrecognized
    );
}
