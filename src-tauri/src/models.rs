use std::collections::HashMap;

#[derive(serde::Serialize, serde::Deserialize, Debug)]
pub struct Game {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(serde::Deserialize)]
pub struct LibraryFolder {
    pub path: String,
}

#[derive(serde::Deserialize)]
pub struct LibraryFolders {
    #[serde(flatten)]
    pub folders: HashMap<String, LibraryFolder>,
}

#[derive(serde::Deserialize)]
pub struct AppManifest {
    pub appid: String,
    pub name: String,
    pub installdir: String,
}

#[derive(Debug)]
pub struct SystemInfo {
    pub has_gamemode: bool,
    pub has_mangohud: bool,
}

#[derive(Debug)]
pub struct PerformanceEntry {
    pub game_id: u32,
    pub timestamp: i64,
    pub fps_avg: f64,
    pub params: String,
    pub notes: String,
}

#[derive(Debug)]
pub enum Change {
    Regression(f64),
    Improvement(f64),
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct GameConfig {
    pub launch_options: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Config {
    pub games: HashMap<u32, GameConfig>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct SteamAppConfig {
    #[serde(rename = "LaunchOptions")]
    pub launch_options: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct SteamApps {
    #[serde(flatten)]
    pub apps: HashMap<String, SteamAppConfig>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct SteamConfig {
    #[serde(rename = "Apps")]
    pub apps: SteamApps,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Valve {
    pub Steam: SteamConfig,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Software {
    pub Valve: Valve,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct InstallConfigStore {
    pub Software: Software,
}
