use protonbuddy_lib::config::*;
use protonbuddy_lib::models::{Config, GameConfig};
use std::collections::HashMap;
use std::fs;
use tempfile::TempDir;

#[test]
fn test_parse_vdf_simple() {
    let temp_dir = TempDir::new().unwrap();
    let file_path = temp_dir.path().join("test.vdf");
    let vdf_content = r#"
"Test"
{
    "key" "value"
}
"#;
    fs::write(&file_path, vdf_content).unwrap();

    #[derive(serde::Deserialize, Debug, PartialEq)]
    struct TestStruct {
        key: String,
    }

    let result: TestStruct = parse_vdf(&file_path).unwrap();
    assert_eq!(result.key, "value");
}

#[test]
fn test_write_vdf_simple() {
    let temp_dir = TempDir::new().unwrap();
    let file_path = temp_dir.path().join("output.vdf");

    #[derive(serde::Serialize)]
    struct TestStruct {
        key: String,
    }

    let data = TestStruct {
        key: "value".to_string(),
    };

    write_vdf(&data, &file_path).unwrap();

    let content = fs::read_to_string(&file_path).unwrap();
    assert!(content.contains("\"key\"") && content.contains("\"value\""));
}

#[test]
fn test_serialize_config() {
    let temp_dir = TempDir::new().unwrap();
    let file_path = temp_dir.path().join("config.vdf");

    let mut games = HashMap::new();
    games.insert(
        12345,
        GameConfig {
            launch_options: "gamemoderun %command%".to_string(),
        },
    );
    games.insert(
        67890,
        GameConfig {
            launch_options: "mangohud %command%".to_string(),
        },
    );

    let config = Config { games };

    write_vdf(&config, &file_path).unwrap();

    let content = fs::read_to_string(&file_path).unwrap();
    assert!(content.contains("\"12345\""));
    assert!(content.contains("\"67890\""));
    assert!(content.contains("gamemoderun"));
    assert!(content.contains("mangohud"));
}
