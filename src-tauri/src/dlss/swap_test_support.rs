use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
#[path = "../../tests/common/upscaling.rs"]
mod fixture;

fn block(key: &str, value: &[u8], text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = vec![0; 6];
    bytes.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes.extend(value);
    for child in children {
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes.extend(child);
    }
    let length = u16::try_from(bytes.len()).unwrap();
    let value_length = u16::try_from(if text { value.len() / 2 } else { value.len() }).unwrap();
    bytes[..2].copy_from_slice(&length.to_le_bytes());
    bytes[2..4].copy_from_slice(&value_length.to_le_bytes());
    bytes[4..6].copy_from_slice(&u16::from(text).to_le_bytes());
    bytes
}

pub(super) fn dll(name: &str, build: u32) -> Vec<u8> {
    dll_with_product(name, build, "")
}

pub(super) fn dll_with_product(name: &str, build: u32, product: &str) -> Vec<u8> {
    let mut bytes = fixture::versioned_export_dll(
        true,
        &["NVSDK_NGX_GetAPIVersion", "NVSDK_NGX_D3D12_EvaluateFeature"],
        name,
    );
    bytes[0x96..0x98].copy_from_slice(&0x2022_u16.to_le_bytes());
    bytes[0x294..0x298].copy_from_slice(&build.to_le_bytes());
    let strings = [
        ("OriginalFilename", name),
        ("ProductName", product),
        ("FileDescription", "NVIDIA DLSS PRODUCTION"),
    ]
    .map(|(key, value)| {
        block(
            key,
            &value
                .encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
            true,
            &[],
        )
    });
    let info = block(
        "StringFileInfo",
        &[],
        true,
        &[block("040904B0", &[], true, &strings)],
    );
    let variables = block(
        "VarFileInfo",
        &[],
        true,
        &[block("Translation", &[9, 4, 0xb0, 4], false, &[])],
    );
    let resource = block(
        "VS_VERSION_INFO",
        &bytes[0x288..0x2bc],
        false,
        &[info, variables],
    );
    assert!(resource.len() <= 0x3a0);
    bytes.resize(0xe00, 0);
    bytes.copy_within(0x400..0xc00, 0x600);
    bytes[0x11c..0x120].copy_from_slice(&0x400_u32.to_le_bytes());
    bytes[0x190..0x194].copy_from_slice(&0x400_u32.to_le_bytes());
    bytes[0x198..0x19c].copy_from_slice(&0x400_u32.to_le_bytes());
    bytes[0x1c4..0x1c8].copy_from_slice(&0x600_u32.to_le_bytes());
    bytes[0x260..0x260 + resource.len()].copy_from_slice(&resource);
    bytes[0x24c..0x250].copy_from_slice(&u32::try_from(resource.len()).unwrap().to_le_bytes());
    bytes
}

pub(super) struct Fixture {
    pub(super) temporary: tempfile::TempDir,
    pub(super) manager: SwapManager,
    pub(super) game: Game,
    pub(super) target: PathBuf,
    pub(super) original: Vec<u8>,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let temporary = tempfile::tempdir().unwrap();
        let path = fixture::steam_game(temporary.path(), "12345", "Fixture");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let manager = SwapManager::with_roots(
            &temporary.path().join("data"),
            &temporary.path().join("cache"),
        )
        .unwrap();
        let game = serde_json::from_value(serde_json::json!({
            "id":"12345", "name":"Fixture", "path":path.to_str().unwrap()
        }))
        .unwrap();
        let target = path.join("nvngx_dlss.dll");
        let original = dll("nvngx_dlss.dll", 20 << 16);
        fs::write(&target, &original).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o751)).unwrap();
        Self {
            temporary,
            manager,
            game,
            target,
            original,
        }
    }

    pub(super) fn candidate(&self) -> CandidateId {
        self.manager
            .inspect(&self.game)
            .unwrap()
            .inventory
            .libraries
            .into_iter()
            .find(|c| c.relative_display_path == "nvngx_dlss.dll")
            .unwrap()
            .id
    }

    pub(super) fn package(&self, name: &str, build: u32) -> ValidatedPackage {
        let source = self.temporary.path().join(name);
        fs::write(&source, dll(name, build)).unwrap();
        artifacts::import(&source, &self.manager.cache.path, "fixture").unwrap()
    }

    pub(super) fn plan(&self) -> SwitchPlan {
        self.manager
            .plan(
                &self.game,
                &self.candidate(),
                &self.package("nvngx_dlss.dll", 21 << 16),
                "validated fixture",
            )
            .unwrap()
    }

    pub(super) fn switched(&self) {
        assert_eq!(
            self.manager.apply(&self.game, self.plan()).unwrap().state,
            SwapState::Managed
        );
    }
}
