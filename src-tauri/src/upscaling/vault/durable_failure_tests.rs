use super::test_support::{Fixture, record, regular, relative, resource};
use super::*;

#[test]
fn interrupted_durable_journal_writes_retain_objects_and_never_mutate_source() {
    // Given Preparing and independent originals, at every durable boundary.
    for boundary in [
        DurableBoundary::Write,
        DurableBoundary::FileSync,
        DurableBoundary::Rename,
        DurableBoundary::DirectorySync,
    ] {
        let fixture = Fixture::new();
        fixture.write("nvngx_dlss.dll", b"O");
        let vault = fixture.vault();
        let root = fixture.anchor();
        let o = vault.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
        let installation = vault.installation(root.identity()).unwrap();
        let baseline = vec![resource(&root, b"nvngx_dlss.dll", &o)];
        let generation = installation.initialize(Some(10), baseline.clone()).unwrap();
        vault.store_object(b"B").unwrap();
        let mut resources = baseline;
        if let TransactionResource::GameEntry { after, .. } = &mut resources[0] {
            *after = regular(b"B", 0o640);
        }
        let pending = record(&root, generation, resources, b"durable-failure");
        installation.begin(&pending).unwrap();
        let mut prepared = pending.clone();
        prepared.state = JournalState::Prepared;
        let name = format!("{}.json", pending.operation_id.as_str());
        let before = encode(&pending).unwrap();
        let after = encode(&prepared).unwrap();
        let staging = format!(
            ".{name}.{}.pending",
            Sha256Digest::of_bytes(&after).as_str()
        );
        // When a private test-only boundary returns a real typed I/O error.
        let result = installation.operations.inject_failure(boundary, || {
            installation
                .operations
                .publish(&name, &after, Some(&before))
        });
        assert!(matches!(result, Err(UpscalingError::Io(_))));
        let journal_path = vault.layout.journal(root.identity(), &pending.operation_id);
        let pending_path = path(installation.operations.path.as_bytes()).join(&staging);
        let retained = std::fs::read(&journal_path).unwrap();
        if boundary == DurableBoundary::DirectorySync {
            assert_eq!(retained, after);
            assert_eq!(std::fs::read(&pending_path).unwrap(), before);
        } else {
            assert_eq!(retained, before);
            assert_eq!(
                std::fs::read(&pending_path).unwrap(),
                if boundary == DurableBoundary::Write {
                    Vec::new()
                } else {
                    after.clone()
                }
            );
        }
        assert_eq!(
            std::fs::read(vault.layout.object(&Sha256Digest::of_bytes(b"O"))).unwrap(),
            b"O"
        );
        assert_eq!(
            std::fs::read(vault.layout.object(&Sha256Digest::of_bytes(b"B"))).unwrap(),
            b"B"
        );
        assert_eq!(
            std::fs::read(fixture.game.join("nvngx_dlss.dll")).unwrap(),
            b"O"
        );
        // Then reload never guesses namespace completion. Complete pending
        // bytes can resume; incomplete create-new entries refuse unchanged.
        drop(installation);
        let resumed = vault.installation(root.identity()).unwrap();
        let reloaded = resumed.journal(&pending.operation_id).unwrap();
        let mut resumed_prepared = false;
        let incomplete_refused = boundary == DurableBoundary::Write;
        match boundary {
            DurableBoundary::Write => {
                for _ in 0..3 {
                    assert!(resumed.prepare(&reloaded).is_err());
                    assert_eq!(std::fs::read(&pending_path).unwrap(), b"");
                    assert_eq!(std::fs::read(&journal_path).unwrap(), before);
                }
            }
            DurableBoundary::FileSync | DurableBoundary::Rename => {
                assert_eq!(
                    resumed.prepare(&reloaded).unwrap().state,
                    JournalState::Prepared
                );
                resumed_prepared = true;
                assert!(!pending_path.exists());
            }
            DurableBoundary::DirectorySync => {
                assert_eq!(reloaded.state, JournalState::Prepared);
                assert!(reloaded.publications.is_empty());
            }
        }
        println!(
            "TASK7_VAULT_DURABLE_FAILURE {}",
            serde_json::json!({
                "owner":"T7-vault","fixture":fixture.root,
                "boundary":match boundary {
                    DurableBoundary::Write=>"before_write",
                    DurableBoundary::FileSync=>"before_file_sync",
                    DurableBoundary::Rename=>"before_rename",
                    DurableBoundary::DirectorySync=>"before_directory_sync"},
                "error":"ENOSPC","result_refused":true,"objects_retained":true,
                "game_unchanged":true,"pending_path":pending_path,
                "pending_present":pending_path.exists(),"resumed_prepared":resumed_prepared,
                "incomplete_refused":incomplete_refused,"journal_reloaded":true
            })
        );
    }
}

#[test]
fn interrupted_object_write_refuses_partial_reuse_without_erasing_any_byte() {
    // Given an immutable original and an object creation interrupted before write.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", b"O");
    let vault = fixture.vault();
    let root = fixture.anchor();
    vault.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
    let digest = Sha256Digest::of_bytes(b"B");
    // When the private durable hook injects ENOSPC, then creation retries.
    assert!(
        vault
            .objects
            .inject_failure(DurableBoundary::Write, || vault.store_object(b"B"))
            .is_err()
    );
    assert_eq!(std::fs::read(vault.layout.object(&digest)).unwrap(), b"");
    for _ in 0..3 {
        assert!(matches!(
            vault.store_object(b"B"),
            Err(UpscalingError::Integrity)
        ));
        assert_eq!(std::fs::read(vault.layout.object(&digest)).unwrap(), b"");
    }
    // Then the partial object remains evidence, O remains immutable and no
    // guessed replacement reaches any source or manifest.
    assert_eq!(
        vault.read_object(&Sha256Digest::of_bytes(b"O")).unwrap(),
        b"O"
    );
    assert_eq!(
        std::fs::read(fixture.game.join("nvngx_dlss.dll")).unwrap(),
        b"O"
    );
    assert_eq!(
        std::fs::read_dir(vault.layout.data_root.join("installations"))
            .unwrap()
            .count(),
        0
    );
    println!(
        "TASK7_VAULT_OBJECT_FAILURE {}",
        serde_json::json!({
            "owner":"T7-vault","fixture":fixture.root,"partial_object":vault.layout.object(&digest),
            "partial_present":true,"partial_length":0,"original_retained":true,
            "retries_refused":3,"game_unchanged":true,"manifest_absent":true
        })
    );
}
