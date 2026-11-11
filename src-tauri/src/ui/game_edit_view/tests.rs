use super::*;

#[test]
fn vram_slider_endpoint_matches_physical_capacity() {
    // Given 10 GiB, 48 GiB, and capacities between 512 MiB steps.
    for max in [10240, 49152, 10000, 256] {
        let endpoint = vram_slider_value(max, max);
        // When the slider is moved to its endpoint.
        let mb = vram_slider_limit(endpoint, max);
        // Then the exact GPU capacity is selectable, never exceeded.
        assert_eq!(mb, Some(max));
        assert_eq!(vram_slider_limit(endpoint + 1., max), None);
    }
}

#[test]
fn vram_slider_retains_half_gib_steps_and_off() {
    // Given a GPU with 10 GiB.
    let max = 10240;
    // When selecting each regular slider position.
    for step in 0..=20u16 {
        let mb = vram_slider_limit(f32::from(step), max);
        // Then Off and every 512 MiB increment remain selectable.
        assert_eq!(mb, Some(u32::from(step) * 512));
    }
}

fn toggles(
    game_mode: bool,
    async_compute: bool,
    disable_esync: bool,
    force_vulkan: bool,
    force_opengl: bool,
    nvidia_api: bool,
) -> GameConfigurationToggles {
    GameConfigurationToggles {
        game_mode,
        async_compute,
        disable_esync,
        force_vulkan,
        force_opengl,
        nvidia_api,
    }
}

fn env(key: &str, value: &str) -> EnvVarEntry {
    EnvVarEntry {
        key: key.to_string(),
        value: value.to_string(),
    }
}

#[test]
fn compose_launch_options_gamemode_and_async() {
    let t = toggles(true, true, false, false, false, false);
    assert_eq!(
        compose_launch_options(&t, &[], &[], &[]),
        "DXVK_ASYNC=1 gamemoderun %command%"
    );
}

#[test]
fn compose_launch_options_full_ordering() {
    // ENV_VARS (toggles, then custom) -> WRAPPERS -> %command% -> ARGS
    let t = toggles(true, true, true, false, true, true);
    let env_vars = vec![env("MANGOHUD", "1")];
    let wrappers = vec!["obs-gamecapture".to_string()];
    let args = vec!["--fullscreen".to_string(), "-novid".to_string()];
    assert_eq!(
        compose_launch_options(&t, &env_vars, &wrappers, &args),
        "DXVK_ASYNC=1 PROTON_NO_ESYNC=1 PROTON_USE_WINED3D=1 PROTON_ENABLE_NVAPI=1 \
         MANGOHUD=1 gamemoderun obs-gamecapture %command% --fullscreen -novid"
    );
}

#[test]
fn compose_launch_options_empty_is_command_only() {
    let t = GameConfigurationToggles::default();
    assert_eq!(compose_launch_options(&t, &[], &[], &[]), "%command%");
}

#[test]
fn parse_launch_options_recovers_env_var_gamemode_and_arg() {
    let (t, env_vars, wrappers, args) =
        parse_launch_options("MANGOHUD=1 gamemoderun %command% --fullscreen");
    assert!(t.game_mode);
    assert!(!t.async_compute);
    assert!(!t.disable_esync);
    assert!(!t.force_vulkan);
    assert!(!t.force_opengl);
    assert!(!t.nvidia_api);
    assert_eq!(env_vars.len(), 1);
    assert_eq!(env_vars[0].key, "MANGOHUD");
    assert_eq!(env_vars[0].value, "1");
    assert!(wrappers.is_empty());
    assert_eq!(args, vec!["--fullscreen".to_string()]);
}

#[test]
fn parse_launch_options_skips_presets_keeps_custom() {
    let (t, env_vars, wrappers, args) = parse_launch_options(
        "DXVK_ASYNC=1 PROTON_USE_WINED3D=0 FOO=bar=baz mangohud gamemoderun %command% -novid",
    );
    assert!(t.async_compute);
    assert!(t.force_vulkan);
    assert!(!t.force_opengl);
    assert!(t.game_mode);
    assert_eq!(env_vars.len(), 1);
    assert_eq!(env_vars[0].key, "FOO");
    assert_eq!(env_vars[0].value, "bar=baz");
    assert_eq!(wrappers, vec!["mangohud".to_string()]);
    assert_eq!(args, vec!["-novid".to_string()]);
}

#[test]
fn parse_launch_options_without_command_placeholder() {
    // Mirrors the Vue early return: only toggles are recovered.
    let (t, env_vars, wrappers, args) = parse_launch_options("PROTON_NO_ESYNC=1");
    assert!(t.disable_esync);
    assert!(env_vars.is_empty());
    assert!(wrappers.is_empty());
    assert!(args.is_empty());
}

#[test]
fn parse_launch_options_roundtrips_through_compose() {
    let t = toggles(true, false, true, true, false, true);
    let env_vars = vec![env("MANGOHUD", "1")];
    let wrappers = vec!["mangohud".to_string()];
    let args = vec!["--fullscreen".to_string()];
    let composed = compose_launch_options(&t, &env_vars, &wrappers, &args);
    let (pt, penv, pwrappers, pargs) = parse_launch_options(&composed);
    assert_eq!(
        composed,
        compose_launch_options(&pt, &penv, &pwrappers, &pargs)
    );
}

#[test]
fn reported_vram_roundtrips_with_other_launch_options() {
    let original = r#"PROTON_LOG=1 DXVK_CONFIG="dxgi.maxFrameRate = 60; dxgi.maxDeviceMemory = 9216" mangohud %command% -nostartupmovies --label "two words""#;

    let (toggles, mut env_vars, wrappers, args) = parse_launch_options(original);
    params::vram::set_reported_limit_mb(&mut env_vars, Some(9728));
    let composed = compose_launch_options(&toggles, &env_vars, &wrappers, &args);
    let (_, parsed_env, parsed_wrappers, parsed_args) = parse_launch_options(&composed);

    assert_eq!(params::vram::reported_limit_mb(&parsed_env), Some(9728));
    assert_eq!(parsed_wrappers, ["mangohud"]);
    assert_eq!(
        parsed_args,
        ["-nostartupmovies", "--label", "\"two words\""]
    );
    assert!(
        parsed_env
            .iter()
            .any(|env| env.key == "PROTON_LOG" && env.value == "1")
    );
    assert!(
        parsed_env
            .iter()
            .any(|env| env.key == "DXVK_CONFIG" && env.value.contains("dxgi.maxFrameRate = 60"))
    );
}

#[test]
fn reported_vram_survives_configuration_save_and_load() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute(
        "CREATE TABLE game_configurations (
            game_id TEXT PRIMARY KEY, toggles_json TEXT NOT NULL,
            custom_env_vars_json TEXT NOT NULL, custom_wrappers_json TEXT NOT NULL,
            custom_args_json TEXT NOT NULL, launch_options TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        )",
        [],
    )
    .unwrap();
    let mut env_vars = vec![env("PROTON_LOG", "1")];
    params::vram::set_reported_limit_mb(&mut env_vars, Some(9216));
    let toggles = GameConfigurationToggles::default();
    let config = GameConfiguration {
        game_id: "12345".to_string(),
        launch_options: compose_launch_options(&toggles, &env_vars, &[], &[]),
        toggles,
        custom_env_vars: env_vars,
        custom_wrappers: Vec::new(),
        custom_args: Vec::new(),
        updated_at: 0,
    };

    protonbuddy_lib::performance::save_game_configuration(&conn, &config).unwrap();
    let loaded = protonbuddy_lib::performance::load_game_configuration(&conn, "12345")
        .unwrap()
        .unwrap();

    assert_eq!(
        params::vram::reported_limit_mb(&loaded.custom_env_vars),
        Some(9216)
    );
    let (_, parsed_env, _, _) = parse_launch_options(&loaded.launch_options);
    assert_eq!(params::vram::reported_limit_mb(&parsed_env), Some(9216));
}

#[test]
fn apply_toggle_enforces_vulkan_opengl_exclusivity() {
    let mut t = GameConfigurationToggles::default();
    apply_toggle(&mut t, ToggleKey::ForceVulkan, true);
    assert!(t.force_vulkan);
    assert!(!t.force_opengl);

    apply_toggle(&mut t, ToggleKey::ForceOpengl, true);
    assert!(!t.force_vulkan);
    assert!(t.force_opengl);

    // Turning a toggle off never clears the other one.
    apply_toggle(&mut t, ToggleKey::ForceVulkan, true);
    apply_toggle(&mut t, ToggleKey::ForceOpengl, false);
    assert!(t.force_vulkan);
    assert!(!t.force_opengl);
}
