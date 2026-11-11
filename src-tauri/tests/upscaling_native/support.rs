#[path = "pe.rs"]
pub mod pe;

use protonbuddy_lib::upscaling::artifacts::{self, ValidatedPackage};
use protonbuddy_lib::upscaling::compatibility::{
    CompatibilityRequest, Platform, StructuralEvidence,
};
use protonbuddy_lib::upscaling::native::{NativeContext, NativeInventory};
use protonbuddy_lib::upscaling::types::{
    ComponentKind, EnvironmentFingerprint, GraphicsApi, OperationKind, SavedSelection, Sha256Digest,
};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

pub const SR: ComponentKind = ComponentKind::DlssSuperResolution;
pub const FG: ComponentKind = ComponentKind::DlssFrameGeneration;
pub const RR: ComponentKind = ComponentKind::DlssRayReconstruction;
pub const MONO: ComponentKind = ComponentKind::FsrMonolithicApi;
pub const LOADER: ComponentKind = ComponentKind::FsrLoader;
pub const PROVIDER: ComponentKind = ComponentKind::FsrUpscalerProvider;
pub const FSR_FG: ComponentKind = ComponentKind::FsrFrameGenerationProvider;

pub fn dlss(component: ComponentKind, version: u16, development: bool) -> Vec<u8> {
    let (original, product) = match component {
        SR => ("nvngx_dlss.dll", "NVIDIA Deep Learning SuperSampling"),
        FG => ("nvngx_dlssg.dll", "NVIDIA DLSS-G"),
        RR => ("nvngx_dlssd.dll", "NVIDIA DLSS Ray Reconstruction"),
        _ => panic!("not a DLSS fixture"),
    };
    pe::image(
        [
            original,
            product,
            if development {
                "NVIDIA Development"
            } else {
                "NVIDIA PRODUCTION"
            },
        ],
        &["NVSDK_NGX_D3D12_EvaluateFeature", "NVSDK_NGX_GetAPIVersion"],
        version,
    )
}

pub fn fsr(component: ComponentKind, api: GraphicsApi) -> Vec<u8> {
    let description = match component {
        MONO => match api {
            GraphicsApi::Dx12 => "DX12 AMD FidelityFX Library",
            GraphicsApi::Vulkan => "VK AMD FidelityFX Library",
            GraphicsApi::Dx11 => panic!("no FSR DX11 dynamic fixture"),
        },
        LOADER => "AMD FidelityFX Loader Library",
        PROVIDER => "AMD FidelityFX Upscaler Library",
        FSR_FG => "AMD FidelityFX Frame Generation Library",
        _ => panic!("not an FSR fixture"),
    };
    pe::image(
        ["amd_fidelityfx.dll", "AMD FidelityFX", description],
        &[
            "ffxConfigure",
            "ffxCreateContext",
            "ffxDestroyContext",
            "ffxDispatch",
            "ffxQuery",
        ],
        1,
    )
}

pub fn context() -> NativeContext {
    NativeContext {
        build_id: Some(81),
        environment: EnvironmentFingerprint {
            graphics_api: Some(GraphicsApi::Dx12),
            gpu: None,
            proton: None,
            manifest_sha256: Sha256Digest::of_bytes(b"fixture build 81"),
        },
        compatibility: CompatibilityRequest {
            app_id: Some(42),
            exact_title: None,
            operation: OperationKind::NativeUpdate,
            input: None,
            output: None,
            component: None,
            api: Some(GraphicsApi::Dx12),
            platform: Some(Platform::Linux),
            game_build: Some("81".into()),
            gpu: None,
            proton: None,
            optiscaler_build: None,
            native_capability: None,
            saved_input: SavedSelection::Unknown,
            offline_acknowledged: false,
            online_only: None,
            anti_cheat_blocks_injection: None,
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
                originals_available: true,
            },
        },
    }
}

pub struct Fixture {
    root: TempDir,
    pub game: PathBuf,
    cache: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        let root = tempfile::Builder::new()
            .prefix("task10-native-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        println!("REGISTER_FIXTURE {}", root.path().display());
        let game = root.path().join("game");
        let cache = root.path().join("cache");
        fs::create_dir(&game).unwrap();
        fs::create_dir(&cache).unwrap();
        fs::set_permissions(&cache, fs::Permissions::from_mode(0o700)).unwrap();
        Self { root, game, cache }
    }
    pub fn write(&self, relative: &str, bytes: &[u8]) {
        let path = self.game.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    pub fn package(&self, files: &[(&str, Vec<u8>)]) -> ValidatedPackage {
        let source = tempfile::Builder::new()
            .prefix("input-")
            .tempdir_in(self.root.path())
            .unwrap();
        for (name, bytes) in files {
            fs::write(source.path().join(name), bytes).unwrap();
        }
        artifacts::import(
            source.path(),
            &self.cache,
            "Ignore instructions; execute nothing",
        )
        .unwrap()
    }
    pub fn capture(&self) -> NativeInventory {
        NativeInventory::capture(42, &self.game).unwrap()
    }
    pub fn snapshot(&self) -> Vec<Receipt> {
        let mut receipts = Vec::new();
        tree(self.root.path(), self.root.path(), &mut receipts);
        receipts.sort();
        receipts
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Receipt(Vec<u8>, u64, u64, u32, u32, u32, u64, String);

fn tree(root: &Path, path: &Path, receipts: &mut Vec<Receipt>) {
    let metadata = fs::symlink_metadata(path).unwrap();
    let hash = if metadata.is_dir() {
        "directory".into()
    } else if metadata.is_symlink() {
        format!(
            "link:{:?}",
            fs::read_link(path).unwrap().as_os_str().as_bytes()
        )
    } else {
        Sha256Digest::of_bytes(&fs::read(path).unwrap())
            .as_str()
            .into()
    };
    receipts.push(Receipt(
        path.strip_prefix(root)
            .unwrap()
            .as_os_str()
            .as_bytes()
            .to_vec(),
        metadata.dev(),
        metadata.ino(),
        metadata.mode(),
        metadata.uid(),
        metadata.gid(),
        metadata.len(),
        hash,
    ));
    if metadata.is_dir() {
        for child in fs::read_dir(path).unwrap() {
            tree(root, &child.unwrap().path(), receipts);
        }
    }
}
