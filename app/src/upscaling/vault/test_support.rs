use super::*;
use crate::upscaling::types::{self, GameEntryRole, OperationPlan};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use tempfile::TempDir;

pub(super) struct Fixture {
    temporary: Option<TempDir>,
    pub(super) root: PathBuf,
    pub(super) game: PathBuf,
    data: PathBuf,
    cache: PathBuf,
}

impl Fixture {
    pub(super) fn new() -> Self {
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

    pub(super) fn vault(&self) -> Vault {
        Vault::open(Some(&self.data), Some(&self.cache)).unwrap()
    }

    pub(super) fn anchor(&self) -> AnchoredRoot {
        AnchoredRoot::open(12345, &self.game).unwrap()
    }

    pub(super) fn write(&self, name: &str, bytes: &[u8]) {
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

pub(super) fn relative(bytes: &[u8]) -> RelativePathBytes {
    RelativePathBytes::try_from(bytes.to_vec()).unwrap()
}

pub(super) fn regular(bytes: &[u8], mode: u32) -> EntrySnapshot {
    EntrySnapshot::RegularFile {
        object: Sha256Digest::of_bytes(bytes),
        mode,
    }
}

pub(super) fn resource(
    root: &AnchoredRoot,
    name: &[u8],
    snapshot: &EntrySnapshot,
) -> TransactionResource {
    TransactionResource::GameEntry {
        authority: root.preflight(&relative(name)).unwrap().authority().clone(),
        role: GameEntryRole::Library(types::ComponentKind::DlssSuperResolution),
        original: snapshot.clone(),
        before: snapshot.clone(),
        after: snapshot.clone(),
    }
}

pub(super) fn record(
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
