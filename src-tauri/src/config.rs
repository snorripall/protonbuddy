use keyvalues_serde::to_string;
use serde::de::DeserializeOwned;
use std::fs;
use std::path::Path;
use tempfile;

pub fn parse_vdf<T: DeserializeOwned>(path: &Path) -> Result<T, Box<dyn std::error::Error>> {
    let data = fs::read_to_string(path)?;
    Ok(keyvalues_serde::from_str(&data)?)
}

pub fn write_vdf<T: serde::Serialize>(
    data: &T,
    path: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let backup_path = path.with_extension("vdf.bak");

    // Handle existing backup
    if backup_path.exists() {
        let old_backup_path = path.with_extension("vdf.bak.old");
        fs::rename(&backup_path, old_backup_path)?;
    }

    // Create backup if original exists
    if path.exists() {
        fs::copy(path, &backup_path)?;
    }

    let vdf_text = to_string(data)?;

    // Atomic write using temp file
    let parent_dir = path.parent().ok_or("No parent directory")?;
    let mut temp_file = tempfile::NamedTempFile::new_in(parent_dir)?;
    std::io::Write::write_all(&mut temp_file, vdf_text.as_bytes())?;
    temp_file.persist(path)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        Config, GameConfig, InstallConfigStore, Software, SteamApps, SteamConfig, Valve,
    };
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
}
