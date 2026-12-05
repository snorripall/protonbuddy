use std::collections::HashMap;

fn default_steam_provider() -> String {
    "steam".to_string()
}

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
    #[serde(default)]
    pub dlss: Option<crate::dlss::DlssInfo>,
    /// Library source: `"steam"` (default) or a non-Steam provider id such as `"battlenet"`.
    #[serde(default = "default_steam_provider")]
    pub provider: String,
}

impl Game {
    pub fn provider_id(&self) -> &str {
        if self.provider.is_empty() {
            "steam"
        } else {
            &self.provider
        }
    }

    pub fn is_steam_provider(&self) -> bool {
        self.provider_id() == "steam"
    }

    /// Steam Play app id when this entry is a Steam title.
    pub fn steam_app_id(&self) -> Option<u32> {
        if !self.is_steam_provider() {
            return None;
        }
        self.id.parse().ok().filter(|id| *id != 0)
    }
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
    /// Local compositor/DE token (e.g. `niri`) for compat facts. Not telemetry.
    pub compositor: Option<String>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RendererChoice {
    Unset,
    Dxvk,
    WineD3d,
}

impl GameConfigurationToggles {
    /// Legacy JSON booleans remain readable; contradictions have no chosen renderer.
    pub fn renderer(&self) -> Result<RendererChoice, crate::params::launch_options::LaunchError> {
        match (self.force_vulkan, self.force_opengl) {
            (false, false) => Ok(RendererChoice::Unset),
            (true, false) => Ok(RendererChoice::Dxvk),
            (false, true) => Ok(RendererChoice::WineD3d),
            (true, true) => Err(crate::params::launch_options::LaunchError::RendererConflict),
        }
    }
}

/// Explicit installation/account/app selection, never inferred from a config list.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LaunchTarget {
    steam_root: std::path::PathBuf,
    steam_user: String,
    app_id: u32,
}

impl LaunchTarget {
    /// # Errors
    /// Refuses relative/traversing roots, nonnumeric accounts and app zero.
    pub fn new(
        root: &std::path::Path,
        user: &str,
        app_id: u32,
    ) -> Result<Self, crate::params::launch_options::LaunchError> {
        if !root.is_absolute()
            || root
                .components()
                .any(|part| part == std::path::Component::ParentDir)
            || user.is_empty()
            || !user.bytes().all(|byte| byte.is_ascii_digit())
            || app_id == 0
        {
            return Err(crate::params::launch_options::LaunchError::InvalidTarget);
        }
        Ok(Self {
            steam_root: root.to_owned(),
            steam_user: user.to_owned(),
            app_id,
        })
    }

    pub fn config_path(&self) -> std::path::PathBuf {
        self.steam_root
            .join("userdata")
            .join(&self.steam_user)
            .join("config/localconfig.vdf")
    }
}

/// Transient read authority. Full profile bytes are hashed, never retained here.
/// The publication adapter must supply a fresh read immediately before publication.
#[derive(Debug)]
pub struct LaunchSnapshot<'a> {
    target: &'a LaunchTarget,
    revision: [u8; 32],
    text: &'a str,
}

impl<'a> LaunchSnapshot<'a> {
    pub fn new(target: &'a LaunchTarget, config_bytes: &[u8], text: &'a str) -> Self {
        use sha2::Digest;
        Self {
            target,
            revision: sha2::Sha256::digest(config_bytes).into(),
            text,
        }
    }
    pub const fn revision(&self) -> &[u8; 32] {
        &self.revision
    }
    pub const fn target(&self) -> &LaunchTarget {
        self.target
    }

    /// # Errors
    /// Refuses changed installation/account/app, full-config revision or launch text.
    /// Nonempty edits additionally require supported, unambiguous launch grammar.
    pub fn rewrite(
        &self,
        current: &LaunchSnapshot<'_>,
        edits: &[crate::params::launch_options::AssignmentEdit<'_>],
    ) -> Result<String, crate::params::launch_options::LaunchError> {
        if self.target != current.target
            || self.revision != current.revision
            || self.text != current.text
        {
            return Err(crate::params::launch_options::LaunchError::Stale);
        }
        crate::params::launch_options::LaunchText::parse(current.text).rewrite(edits)
    }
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
