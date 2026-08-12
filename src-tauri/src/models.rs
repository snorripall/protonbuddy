use std::collections::HashMap;

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct Game {
    pub id: String,
    pub name: String,
    pub path: String,
    pub size_on_disk: Option<u64>,
    pub state_flags: Option<u32>,
    pub last_updated: Option<i64>,
    pub launch_options: Option<String>,
    pub playtime_minutes: Option<u32>,
    pub last_played: Option<i64>,
    pub buildid: Option<u32>,
    pub bytes_downloaded: Option<u64>,
    pub bytes_to_download: Option<u64>,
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
    pub StateFlags: Option<u32>,
    pub SizeOnDisk: Option<u64>,
    pub LastUpdated: Option<i64>,
    pub LastPlayed: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct SystemInfo {
    pub has_gamemode: bool,
    pub has_mangohud: bool,
    pub cpu_brand: String,
    pub ram_total_bytes: u64,
    pub distro: String,
    pub kernel_version: String,
    /// GPU PCI ID, lowercase `"vvvv:dddd"`.
    pub gpu: Option<String>,
    pub gpu_vendor: Option<String>,
    pub gpu_driver: Option<String>,
    pub gpu_driver_version: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize, Debug)]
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

// Structured game configuration for UI state persistence
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Default)]
pub struct GameConfigurationToggles {
    pub game_mode: bool,
    pub async_compute: bool,
    pub disable_esync: bool,
    pub force_vulkan: bool,
    pub force_opengl: bool,
    pub nvidia_api: bool,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct EnvVarEntry {
    pub key: String,
    pub value: String,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct GameConfiguration {
    pub game_id: String,
    pub toggles: GameConfigurationToggles,
    pub custom_env_vars: Vec<EnvVarEntry>,
    pub custom_wrappers: Vec<String>,
    pub custom_args: Vec<String>,
    pub launch_options: String,
    pub updated_at: i64,
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct LaunchOptionsConflict {
    pub has_conflict: bool,
    pub saved_options: String,
    pub steam_options: String,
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
    #[serde(rename = "Steam")]
    pub steam: SteamConfig,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Software {
    #[serde(rename = "Valve")]
    pub valve: Valve,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct InstallConfigStore {
    #[serde(rename = "Software")]
    pub software: Software,
}
