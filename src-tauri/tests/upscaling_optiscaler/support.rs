use super::*;
use protonbuddy_lib::steam::context::SteamContext;
use protonbuddy_lib::upscaling::paths::AnchoredRoot;
use std::{
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

#[path = "../common/dlss.rs"]
mod pe;

pub fn relative(path: &str) -> RelativePathBytes {
    RelativePathBytes::try_from(path.as_bytes().to_vec()).unwrap()
}

pub fn executable() -> Vec<u8> {
    let mut bytes = pe::versioned_dll(true);
    bytes[0x96..0x98].copy_from_slice(&0x22_u16.to_le_bytes());
    bytes
}

pub fn native_dll() -> Vec<u8> {
    let mut bytes = executable();
    bytes[0x96..0x98].copy_from_slice(&0x2022_u16.to_le_bytes());
    bytes.resize(4096, 0);
    bytes[0x86..0x88].copy_from_slice(&2_u16.to_le_bytes());
    let section = 0x188 + 40;
    bytes[section..section + 8].copy_from_slice(b".edata\0\0");
    for (offset, value) in [(8, 0x400_u32), (12, 0x2000), (16, 0x400), (20, 0x800)] {
        bytes[section + offset..section + offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    let exports = [
        "NVSDK_NGX_D3D11_EvaluateFeature",
        "NVSDK_NGX_D3D12_EvaluateFeature",
        "NVSDK_NGX_GetAPIVersion",
        "NVSDK_NGX_VULKAN_EvaluateFeature",
    ];
    for (offset, value) in [
        (0xd0, 0x3000_u32),
        (0x108, 0x2000),
        (0x10c, 0x400),
        (0x810, 1),
        (0x814, 4),
        (0x818, 4),
        (0x81c, 0x2080),
        (0x820, 0x2100),
        (0x824, 0x2180),
    ] {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    let mut position = 0xa00;
    for (index, name) in exports.iter().enumerate() {
        bytes[0x880 + 4 * index..0x884 + 4 * index].copy_from_slice(&0x2300_u32.to_le_bytes());
        let rva = 0x2000 + u32::try_from(position - 0x800).unwrap();
        bytes[0x900 + 4 * index..0x904 + 4 * index].copy_from_slice(&rva.to_le_bytes());
        bytes[0x980 + 2 * index..0x982 + 2 * index]
            .copy_from_slice(&u16::try_from(index).unwrap().to_le_bytes());
        bytes[position..position + name.len()].copy_from_slice(name.as_bytes());
        position += name.len() + 1;
    }
    bytes
}

pub struct Fixture {
    pub temp: TempDir,
    pub steam_root: PathBuf,
    pub game: PathBuf,
    pub root: AnchoredRoot,
    pub context: SteamContext,
}

impl Fixture {
    pub fn new(app: u32) -> Self {
        let temp = tempfile::Builder::new()
            .prefix("task-11-recipes-")
            .tempdir()
            .unwrap();
        let steam_root = temp.path().join("Steam");
        let game = pe::steam_game(&steam_root, &app.to_string(), "Synthetic Game");
        fs::write(
            steam_root.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" {} }} }}",
                serde_json::to_string(&steam_root).unwrap()
            ),
        )
        .unwrap();
        for user in ["417", "918"] {
            let config = steam_root.join(format!("userdata/{user}/config"));
            fs::create_dir_all(&config).unwrap();
            fs::write(config.join("localconfig.vdf"), format!(
                "\"UserLocalConfigStore\" {{ \"Software\" {{ \"Valve\" {{ \"Steam\" {{ \"apps\" {{ \"{app}\" {{ \"LaunchOptions\" \"%command%\" }} }} }} }} }} }}"
            )).unwrap();
        }
        fs::write(game.join("Game.exe"), executable()).unwrap();
        fs::write(game.join("nvngx_dlss.dll"), native_dll()).unwrap();
        let root = AnchoredRoot::open(app, &game).unwrap();
        let context = SteamContext::open(&steam_root).unwrap();
        Self {
            temp,
            steam_root,
            game,
            root,
            context,
        }
    }
    pub fn selection(&self) -> GameSelection<'_> {
        GameSelection {
            steam: &self.context,
            library: &self.context.libraries[0].id,
            account: self
                .context
                .accounts
                .iter()
                .find(|account| account.user_id == "417"),
        }
    }
    pub fn request(&self) -> RecipeRequest {
        RecipeRequest {
            executable: relative("Game.exe"),
            input: Upscaler::Dlss,
            native_input: relative("nvngx_dlss.dll"),
            frame_generation: FrameGeneration::Disabled,
            fg_input: None,
            output: Upscaler::Fsr,
            api: GraphicsApi::Dx12,
            backend: Backend::Fsr31,
            real_game_executable_acknowledged: true,
            conditions: CompatibilityRequest {
                app_id: None,
                exact_title: None,
                operation: OperationKind::Optiscaler,
                input: None,
                output: None,
                component: None,
                api: None,
                platform: Some(Platform::Linux),
                game_build: Some("synthetic".to_owned()),
                gpu: None,
                proton: None,
                optiscaler_build: None,
                native_capability: None,
                saved_input: SavedSelection::Unknown,
                offline_acknowledged: true,
                online_only: Some(false),
                anti_cheat_blocks_injection: Some(false),
                experimental_acknowledged: true,
                structure: StructuralEvidence {
                    target_selected: false,
                    path_valid: false,
                    target_component: None,
                    replacement_component: None,
                    target_machine: None,
                    replacement_machine: None,
                    bundle_complete: false,
                    loader_conflict: false,
                    originals_available: false,
                },
            },
        }
    }
    pub fn snapshot(&self) -> BTreeMap<PathBuf, (Vec<u8>, u64, u32)> {
        fn walk(path: &Path, values: &mut BTreeMap<PathBuf, (Vec<u8>, u64, u32)>) {
            for entry in fs::read_dir(path).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, values);
                } else {
                    let meta = fs::symlink_metadata(&path).unwrap();
                    values.insert(
                        path.clone(),
                        (fs::read(path).unwrap(), meta.ino(), meta.mode()),
                    );
                }
            }
        }
        let mut values = BTreeMap::new();
        walk(self.temp.path(), &mut values);
        values
    }
}
