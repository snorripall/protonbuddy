use keyvalues_serde::from_str as vdf_from_str;
use keyvalues_serde::to_string as vdf_to_string;
use protonbuddy_lib::models::{InstallConfigStore, SteamAppConfig, SteamApps, SteamConfig};

#[test]
fn test_deserialize_install_config_store() {
    let vdf_content = r#"
"InstallConfigStore"
{
    "Software"
    {
        "Valve"
        {
            "Steam"
            {
                "Apps"
                {
                    "123"
                    {
                        "LaunchOptions" "some options"
                    }
                }
            }
        }
    }
}
"#;

    let parsed: InstallConfigStore = vdf_from_str(vdf_content).expect("Failed to parse VDF");

    assert!(parsed.software.valve.steam.apps.apps.contains_key("123"));
    let app_config = parsed.software.valve.steam.apps.apps.get("123").unwrap();
    assert_eq!(app_config.launch_options, Some("some options".to_string()));
}

#[test]
fn test_serialize_install_config_store() {
    let mut apps = std::collections::HashMap::new();
    apps.insert(
        "123".to_string(),
        SteamAppConfig {
            launch_options: Some("some options".to_string()),
        },
    );

    let config_store = InstallConfigStore {
        software: protonbuddy_lib::models::Software {
            valve: protonbuddy_lib::models::Valve {
                steam: SteamConfig {
                    apps: SteamApps { apps },
                },
            },
        },
    };

    let serialized = vdf_to_string(&config_store).expect("Failed to serialize");

    // The serialized output should contain the PascalCase keys
    assert!(serialized.contains("\"Software\""));
    assert!(serialized.contains("\"Valve\""));
    assert!(serialized.contains("\"Steam\""));
    assert!(serialized.contains("\"Apps\""));
    assert!(serialized.contains("\"LaunchOptions\""));
}

#[test]
fn legacy_game_json_has_unscanned_dlss() {
    // Given game metadata serialized before DLSS detection existed.
    let json = r#"{"id":"12345","name":"Example","path":"/tmp/fixtures/example-game"}"#;

    // When it is loaded by the current model.
    let game: protonbuddy_lib::models::Game = serde_json::from_str(json).unwrap();

    // Then missing metadata is not confused with a completed scan finding no DLSS.
    assert!(game.dlss.is_none());
}

#[test]
fn legacy_renderer_json_preserves_contradictions_for_explicit_diagnosis() {
    // Given
    let json = r#"{"game_mode":true,"async_compute":false,"disable_esync":false,"force_vulkan":true,"force_opengl":true,"nvidia_api":false}"#;
    let toggles: protonbuddy_lib::models::GameConfigurationToggles =
        serde_json::from_str(json).unwrap();
    // When
    let choice = toggles.renderer();
    // Then
    assert_eq!(
        choice,
        Err(protonbuddy_lib::params::launch_options::LaunchError::RendererConflict)
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&serde_json::to_string(&toggles).unwrap())
            .unwrap(),
        serde_json::from_str::<serde_json::Value>(json).unwrap()
    );
}

#[test]
fn launch_target_rejects_unselected_or_traversing_authority() {
    // Given
    let cases = [
        ("relative/steam", "222", 123),
        ("/steam/../other", "222", 123),
        ("/steam", "../222", 123),
        ("/steam", "", 123),
        ("/steam", "222", 0),
    ];
    for (root, user, app) in cases {
        // When
        let result =
            protonbuddy_lib::models::LaunchTarget::new(std::path::Path::new(root), user, app);
        // Then
        assert_eq!(
            result,
            Err(protonbuddy_lib::params::launch_options::LaunchError::InvalidTarget)
        );
    }
}
