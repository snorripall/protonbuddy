use protonbuddy_lib::models::{InstallConfigStore, SteamConfig, SteamApps, SteamAppConfig};
use keyvalues_serde::to_string as vdf_to_string;
use keyvalues_serde::from_str as vdf_from_str;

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
    apps.insert("123".to_string(), SteamAppConfig {
        launch_options: Some("some options".to_string()),
    });

    let config_store = InstallConfigStore {
        software: protonbuddy_lib::models::Software {
            valve: protonbuddy_lib::models::Valve {
                steam: SteamConfig {
                    apps: SteamApps {
                        apps,
                    },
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