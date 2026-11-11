use paths::AnchoredRoot;
use protonbuddy_lib::upscaling::{paths, types, vault};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use types::{
    AbsolutePathBytes, EntrySnapshot, FilesystemIdentity, GameEntryRole, JournalState,
    OperationPlan, OperationRecord, PublicationAction, PublicationRecord, RelativePathBytes,
    Sha256Digest, TransactionResource, UpscalingError,
};
use vault::{InstallationVault, Vault};

struct Fixture {
    temporary: Option<TempDir>,
    root: PathBuf,
    game: PathBuf,
    data: PathBuf,
    cache: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temporary = tempfile::Builder::new()
            .prefix("protonbuddy-task-7-vault-")
            .tempdir()
            .unwrap();
        let root = temporary.path().to_path_buf();
        println!(
            "TASK7_VAULT_RESOURCE {}",
            serde_json::json!({"owner":"T7-vault","path":root})
        );
        let game = root.join("source");
        let data = root.join("data");
        let cache = root.join("cache");
        for directory in [&game, &data, &cache] {
            fs::create_dir(directory).unwrap();
            fs::set_permissions(directory, fs::Permissions::from_mode(0o700)).unwrap();
        }
        Self {
            temporary: Some(temporary),
            root,
            game,
            data,
            cache,
        }
    }

    fn vault(&self) -> Vault {
        Vault::open(Some(&self.data), Some(&self.cache)).unwrap()
    }

    fn anchor(&self) -> AnchoredRoot {
        AnchoredRoot::open(12345, &self.game).unwrap()
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        fs::write(self.game.join(name), bytes).unwrap();
        fs::set_permissions(self.game.join(name), fs::Permissions::from_mode(0o640)).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(temporary) = self.temporary.take() {
            let path = temporary.path().to_path_buf();
            temporary.close().unwrap();
            assert_eq!(
                fs::symlink_metadata(&path).unwrap_err().kind(),
                std::io::ErrorKind::NotFound
            );
            println!(
                "TASK7_VAULT_CLEANUP {}",
                serde_json::json!({"owner":"T7-vault","path":path,"close":true,"absent":true})
            );
        }
    }
}

fn relative(bytes: &[u8]) -> RelativePathBytes {
    RelativePathBytes::try_from(bytes.to_vec()).unwrap()
}

fn absolute(path: &Path) -> AbsolutePathBytes {
    AbsolutePathBytes::try_from(path.as_os_str().as_bytes().to_vec()).unwrap()
}

fn file_identity(path: &Path) -> FilesystemIdentity {
    let metadata = fs::symlink_metadata(path).unwrap();
    FilesystemIdentity {
        device: metadata.dev(),
        inode: metadata.ino(),
    }
}

fn mode(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().mode() & 0o7777
}

fn regular(bytes: &[u8], mode: u32) -> EntrySnapshot {
    EntrySnapshot::RegularFile {
        object: Sha256Digest::of_bytes(bytes),
        mode,
    }
}

fn resource(root: &AnchoredRoot, name: &[u8], snapshot: &EntrySnapshot) -> TransactionResource {
    TransactionResource::GameEntry {
        authority: root.preflight(&relative(name)).unwrap().authority().clone(),
        role: GameEntryRole::Library(types::ComponentKind::DlssSuperResolution),
        original: snapshot.clone(),
        before: snapshot.clone(),
        after: snapshot.clone(),
    }
}

fn record(
    root: &AnchoredRoot,
    original_generation: Sha256Digest,
    resources: Vec<TransactionResource>,
    operation: &[u8],
) -> OperationRecord {
    let plan_id = Sha256Digest::of_bytes(operation);
    let plan: OperationPlan = serde_json::from_value(serde_json::json!({
        "schema_version":1,"plan_id":plan_id,"operation":"optiscaler",
        "compatibility":{"status":"compatible","reasons":[],"evidence":[],"prerequisites":[]},
        "resources":resources,"guidance":[],
        "authority":{"installation":root.identity(),"build_id":10,
            "environment":{"graphics_api":null,"gpu":null,"proton":null,
                "manifest_sha256":Sha256Digest::of_bytes(b"synthetic-build")},
            "package_hashes":[Sha256Digest::of_bytes(b"synthetic-package")],
            "selected_candidates":[Sha256Digest::of_bytes(b"synthetic-candidate")],
            "experimental_acknowledged":false,"offline_acknowledged":true}
    }))
    .unwrap();
    OperationRecord {
        schema_version: Default::default(),
        operation_id: plan_id,
        before_snapshot: InstallationVault::before_id(&plan.resources).unwrap(),
        plan,
        original_generation,
        state: JournalState::Preparing,
        restore_target: None,
        publications: Vec::new(),
        introduced_directories: Vec::new(),
    }
}

fn wine(fixture: &Fixture) -> TransactionResource {
    let selected = fixture.root.join("selected.vdf");
    fs::write(
        &selected,
        b"PRIVATE_PROFILE FOO=private %command% --private-argument",
    )
    .unwrap();
    TransactionResource::OwnedWineRule {
        config_path: absolute(&selected),
        config_identity: file_identity(&selected),
        steam_user: "222".to_owned(),
        app_id: 12345,
        loader: types::LoaderName::try_from("dxgi".to_owned()).unwrap(),
        before: None,
        after: None,
    }
}

fn intent(
    fixture: &Fixture,
    index: usize,
    displaced: Option<FilesystemIdentity>,
) -> PublicationRecord {
    let stage = fixture.game.join(format!(".task6-{index}.stage"));
    fs::write(&stage, b"synthetic-staged-B").unwrap();
    PublicationRecord {
        resource_index: index,
        action: PublicationAction::Exchange,
        staging_path: absolute(&stage),
        staging_identity: file_identity(&stage),
        escrow_path: absolute(&fixture.game.join(format!(".task6-{index}.escrow"))),
        displaced_identity: displaced,
        published_identity: None,
        completed: false,
    }
}

#[path = "upscaling_vault/audit.rs"]
mod audit;
#[path = "upscaling_vault/history.rs"]
mod history;
#[path = "upscaling_vault/privacy.rs"]
mod privacy;
#[path = "upscaling_vault/refusal.rs"]
mod refusal;
#[path = "upscaling_vault/snapshots.rs"]
mod snapshots;
#[path = "upscaling_vault/storage.rs"]
mod storage;
