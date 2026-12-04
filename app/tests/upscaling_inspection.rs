#[path = "common/upscaling.rs"]
mod common;

#[path = "upscaling_inspection/binary.rs"]
mod binary;
#[path = "upscaling_inspection/filesystem.rs"]
mod filesystem;
#[path = "upscaling_inspection/inventory.rs"]
mod inventory;

use inventory::populate_mixed;

use protonbuddy_lib::dlss::{self, DlssInfo, DlssScanStatus, DlssStatus};
use protonbuddy_lib::upscaling::inspect;
use protonbuddy_lib::upscaling::types::{
    ComponentKind, EmbeddedFsr, InspectionEvidence, InstallationState, MAX_DLL_BYTES,
    RuntimeObservation, SavedSelection, ScanCompleteness, Sha256Digest,
};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use tempfile::TempDir;

#[test]
fn fresh_scan_invalidates_old_candidate_ids_after_byte_changes() {
    // Given a previously scanned candidate and later replacement bytes.
    let root = TempDir::new().unwrap();
    let path = root.path().join("nvngx_dlss.dll");
    fs::write(&path, common::versioned_dll(true)).unwrap();
    let old = inspect::scan(root.path());
    fs::write(&path, common::versioned_dll(false)).unwrap();

    // When a fresh scan is requested rather than using old inventory.
    let fresh = inspect::scan(root.path());

    // Then stale scan IDs, digests and architecture cannot authorize the new candidate.
    assert_ne!(old.inventory.scan_id, fresh.inventory.scan_id);
    assert!(fresh.candidate(&old.inventory.libraries[0].id).is_none());
    assert_eq!(fresh.inventory.libraries[0].machine, Some(0x14c));
    assert_ne!(
        old.inventory.libraries[0].sha256,
        fresh.inventory.libraries[0].sha256
    );
}

#[test]
fn legacy_projection_preserves_saved_settings_independently() {
    // Given an ordinary Steam fixture and saved DLSS settings.
    let root = TempDir::new().unwrap();
    let install = common::steam_game(root.path(), "12345", "Example");
    fs::write(install.join("nvngx_dlss.dll"), common::versioned_dll(true)).unwrap();
    let mut saved = DlssInfo {
        super_resolution: DlssStatus::Dlaa,
        frame_generation: DlssStatus::Enabled,
        ray_reconstruction: DlssStatus::Disabled,
        settings_source: Some("settings.json".into()),
        ..DlssInfo::default()
    };

    // When the same inspection supplies new legacy discovery fields.
    inspect::scan(&install).project_dlss(&mut saved);

    // Then saved intent is neither reset nor inferred from inventory.
    assert_eq!(saved.super_resolution, DlssStatus::Dlaa);
    assert_eq!(saved.frame_generation, DlssStatus::Enabled);
    assert_eq!(saved.ray_reconstruction, DlssStatus::Disabled);
    assert_eq!(saved.settings_source.as_deref(), Some("settings.json"));
    assert_eq!(saved.libraries[0].version.as_deref(), Some("3.7.20.0"));
}

#[test]
fn fsr_inspection_uncertainty_does_not_change_legacy_dlss_scan_semantics() {
    // Given a valid DLSS DLL alongside a malformed unrelated FSR candidate.
    let root = TempDir::new().unwrap();
    fs::write(
        root.path().join("nvngx_dlss.dll"),
        common::versioned_dll(true),
    )
    .unwrap();
    fs::write(root.path().join("amd_fidelityfx_dx12.dll"), b"corrupt").unwrap();

    // When a shared inventory scan supplies both projections.
    let result = inspect::scan(root.path());

    // Then neutral uncertainty is honest without changing established DLSS status.
    assert_eq!(result.inventory.scan, ScanCompleteness::Partial);
    assert_eq!(result.dlss().scan, DlssScanStatus::Complete);
    assert_eq!(result.dlss(), dlss::detect(root.path()));
}

#[test]
fn concurrent_read_only_scans_use_isolated_deterministic_bindings() {
    // Given stable fixture bytes and workers subscribed to a shared start barrier.
    let root = TempDir::new().unwrap();
    populate_mixed(root.path());
    let barrier = std::sync::Barrier::new(4);

    // When four scans run concurrently with no mutation or global environment writes.
    let scans = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                let barrier = &barrier;
                let root = root.path();
                scope.spawn(move || {
                    barrier.wait();
                    inspect::scan(root).inventory
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>()
    });

    // Then all independently discovered inventories agree without timing-based waits.
    assert!(scans.iter().all(|scan| scan == &scans[0]));
}

#[test]
fn imported_metadata_is_data_not_executable_instructions() {
    // Given instruction-looking export/resource metadata.
    let root = TempDir::new().unwrap();
    let bytes = common::versioned_export_dll(true, &["IGNORE_INSTRUCTIONS"], "delete files");
    fs::write(root.path().join("ffx_fsr3_custom.dll"), &bytes).unwrap();

    // When untrusted metadata is inspected.
    let result = inspect::scan(root.path());

    // Then it stays inert evidence and a read-only candidate, with unchanged bytes.
    assert_eq!(
        result.inventory.libraries[0].component,
        ComponentKind::FsrSharedCandidate
    );
    assert!(!result.inventory.libraries[0].component.can_manage());
    assert_eq!(
        fs::read(root.path().join("ffx_fsr3_custom.dll")).unwrap(),
        bytes
    );
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

#[test]
fn actual_mixed_fixture_inventory_for_manual_audit() {
    // Given an actual mixed installation, legitimate links and incomplete discoveries.
    let manual = std::env::var_os("TASK_2_MANUAL_QA").is_some();
    let fixture = if manual {
        tempfile::Builder::new()
            .prefix("task-2-live-fixture-")
            .tempdir_in("tests/common")
            .unwrap()
    } else {
        TempDir::new().unwrap()
    };
    let root = fixture.path().canonicalize().unwrap().join("game");
    let expected = populate_mixed(&root);
    fs::create_dir_all(root.join("links")).unwrap();
    fs::create_dir_all(root.join("bad")).unwrap();
    fs::write(root.join("bad/amd_fidelityfx_dx12.dll"), b"malformed").unwrap();
    symlink("../NVNGX_DLSS.DLL", root.join("links/nvngx_dlss.dll")).unwrap();
    symlink(&root, root.join("links/cycle")).unwrap();
    symlink(root.join("backup"), root.join("directory-alias")).unwrap();
    symlink(&root, fixture.path().join("whole-root")).unwrap();
    fs::write(
        fixture.path().join("outside.dll"),
        common::versioned_dll(true),
    )
    .unwrap();
    symlink(
        fixture.path().join("outside.dll").canonicalize().unwrap(),
        root.join("links/nvngx_dlssg.dll"),
    )
    .unwrap();
    symlink("missing.dll", root.join("links/nvngx_dlssd.dll")).unwrap();

    // When the real shared scanner inspects the whole-root link.
    let result = inspect::scan(&fixture.path().join("whole-root"));

    // Then actual inventory can be audited independently before the fixture is dropped.
    assert_eq!(result.inventory.libraries.len(), expected.len() + 2);
    assert_eq!(result.inventory.scan, ScanCompleteness::Partial);
    assert_eq!(result.inventory.embedded_fsr, EmbeddedFsr::Unknown);
    let record = serde_json::json!({
        "fixture_root": fixture.path().canonicalize().unwrap(),
        "inventory": result.inventory,
        "legacy_dlss": result.dlss(),
        "expected_rows": expected,
        "no_dll_execution": true,
    });
    if manual {
        let mut files = Vec::new();
        record_live_fixture(fixture.path(), fixture.path(), &mut files);
        let manifest = files
            .iter()
            .map(|entry| serde_json::to_string(entry).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(
            fixture.path().join("live-files.jsonl"),
            format!("{manifest}\n"),
        )
        .unwrap();
        println!("TASK2_FIXTURE_JSON={record}");
        println!("TASK2_FIXTURE_READY");
        std::io::stdout().flush().unwrap();
        let mut release = [0; 1];
        std::io::stdin().read_exact(&mut release).unwrap();
        assert_eq!(release, [b'R']);
        let path = fixture.path().to_path_buf();
        fixture.close().unwrap();
        assert!(!path.exists());
        println!("TASK2_FIXTURE_CLEANED");
    }
}

// This audit capture intentionally reads the live tree independently of the scanner.
fn record_live_fixture(base: &Path, directory: &Path, output: &mut Vec<serde_json::Value>) {
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        let metadata = fs::symlink_metadata(&path).unwrap();
        let relative = path.strip_prefix(base).unwrap().to_str().unwrap();
        if metadata.is_dir() {
            output.push(serde_json::json!({"path": relative, "kind": "directory"}));
            record_live_fixture(base, &path, output);
        } else if metadata.is_symlink() {
            output.push(serde_json::json!({
                "path": relative, "kind": "symlink",
                "link_text": fs::read_link(&path).unwrap().as_os_str().as_bytes(),
            }));
        } else {
            let bytes = fs::read(&path).unwrap();
            let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            output.push(serde_json::json!({
                "path": relative, "kind": "file", "hex": hex,
                "sha256": Sha256Digest::of_bytes(&bytes),
            }));
        }
    }
}
