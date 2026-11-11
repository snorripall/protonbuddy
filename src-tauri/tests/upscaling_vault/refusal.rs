use super::*;

#[test]
fn corrupt_link_hardlink_and_permission_attacks_never_overwrite_objects() {
    // Given an existing hash-addressed object and independent source.
    for attack in ["corrupt", "link", "hardlink", "permission"] {
        let fixture = Fixture::new();
        fixture.write("nvngx_dlss.dll", b"O");
        let store = fixture.vault();
        let root = fixture.anchor();
        store.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
        let object = store.layout().object(&Sha256Digest::of_bytes(b"O"));
        let foreign = fixture.root.join("foreign");
        fs::write(&foreign, b"foreign").unwrap();
        fs::set_permissions(&foreign, fs::Permissions::from_mode(0o600)).unwrap();
        match attack {
            "corrupt" => fs::write(&object, b"corrupt").unwrap(),
            "link" => {
                fs::remove_file(&object).unwrap();
                symlink(&foreign, &object).unwrap();
            }
            "hardlink" => {
                fs::remove_file(&object).unwrap();
                fs::hard_link(&foreign, &object).unwrap();
            }
            "permission" => {
                fs::set_permissions(&object, fs::Permissions::from_mode(0o644)).unwrap()
            }
            _ => unreachable!(),
        }
        let before = fs::symlink_metadata(&object).unwrap();
        // When reuse encounters corrupted or unsafe existing storage.
        assert!(
            store.capture(&root, &relative(b"nvngx_dlss.dll")).is_err(),
            "{attack}"
        );
        assert!(
            store.read_object(&Sha256Digest::of_bytes(b"O")).is_err(),
            "{attack}"
        );
        // Then neither the attacked entry nor foreign/game bytes are repaired.
        let after = fs::symlink_metadata(&object).unwrap();
        assert_eq!(
            (before.ino(), before.mode(), before.nlink()),
            (after.ino(), after.mode(), after.nlink())
        );
        assert_eq!(fs::read(&foreign).unwrap(), b"foreign");
        assert_eq!(fs::read(fixture.game.join("nvngx_dlss.dll")).unwrap(), b"O");
        if attack == "corrupt" {
            assert_eq!(fs::read(&object).unwrap(), b"corrupt");
        }
        if attack == "link" {
            assert_eq!(fs::read_link(&object).unwrap(), foreign);
        }
    }
}

#[test]
fn journals_refuse_links_hardlinks_unsafe_modes_and_malformed_json() {
    // Given a real typed Preparing journal.
    for attack in ["link", "hardlink", "permission", "json", "identity"] {
        let fixture = Fixture::new();
        fixture.write("nvngx_dlss.dll", b"O");
        let store = fixture.vault();
        let root = fixture.anchor();
        let o = store.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
        let resources = vec![resource(&root, b"nvngx_dlss.dll", &o)];
        let installation = store.installation(root.identity()).unwrap();
        let generation = installation
            .initialize(Some(10), resources.clone())
            .unwrap();
        let pending = record(&root, generation, resources, b"journal-attacks");
        installation.begin(&pending).unwrap();
        let journal = store
            .layout()
            .journal(root.identity(), &pending.operation_id);
        let foreign = fixture.root.join("foreign-json");
        fs::write(&foreign, b"foreign-private").unwrap();
        fs::set_permissions(&foreign, fs::Permissions::from_mode(0o600)).unwrap();
        match attack {
            "link" => {
                fs::remove_file(&journal).unwrap();
                symlink(&foreign, &journal).unwrap();
            }
            "hardlink" => {
                fs::remove_file(&journal).unwrap();
                fs::hard_link(&foreign, &journal).unwrap();
            }
            "permission" => {
                fs::set_permissions(&journal, fs::Permissions::from_mode(0o644)).unwrap()
            }
            "json" => fs::write(&journal, b"{bad-json").unwrap(),
            "identity" => {
                let mut value = serde_json::to_value(&pending).unwrap();
                value["plan"]["authority"]["installation"]["app_id"] = 999.into();
                fs::write(&journal, serde_json::to_vec(&value).unwrap()).unwrap();
            }
            _ => unreachable!(),
        }
        let bytes = fs::read(&journal).unwrap();
        // When read or compare-before-write encounters the attack.
        assert!(
            installation.journal(&pending.operation_id).is_err(),
            "{attack}"
        );
        assert!(installation.prepare(&pending).is_err(), "{attack}");
        // Then the exact attacked state and all independent objects remain.
        assert_eq!(fs::read(&journal).unwrap(), bytes);
        assert_eq!(fs::read(&foreign).unwrap(), b"foreign-private");
        assert_eq!(
            store.read_object(&Sha256Digest::of_bytes(b"O")).unwrap(),
            b"O"
        );
        assert_eq!(fs::read(fixture.game.join("nvngx_dlss.dll")).unwrap(), b"O");
    }
}

#[test]
fn prepared_refuses_corruption_and_all_snapshots_remain_physically_retained() {
    // Given a recorded Preparing plan with O and B in independent objects.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", b"O");
    let store = fixture.vault();
    let root = fixture.anchor();
    let o = store.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
    let baseline = vec![resource(&root, b"nvngx_dlss.dll", &o)];
    let installation = store.installation(root.identity()).unwrap();
    let generation = installation.initialize(Some(10), baseline.clone()).unwrap();
    store.store_object(b"B").unwrap();
    let mut resources = baseline;
    if let TransactionResource::GameEntry { after, .. } = &mut resources[0] {
        *after = regular(b"B", 0o640);
    }
    let pending = record(&root, generation, resources, b"corrupt-before-prepared");
    installation.begin(&pending).unwrap();
    let journal_path = store
        .layout()
        .journal(root.identity(), &pending.operation_id);
    let old_journal = fs::read(&journal_path).unwrap();
    let object = store.layout().object(&Sha256Digest::of_bytes(b"B"));
    fs::write(&object, b"corrupt-B").unwrap();
    // When Prepared revalidates the intended-after snapshot.
    assert!(matches!(
        installation.prepare(&pending),
        Err(UpscalingError::Integrity)
    ));
    // Then no Prepared state was published and no live/archive byte was erased.
    assert_eq!(fs::read(&journal_path).unwrap(), old_journal);
    assert_eq!(fs::read(&object).unwrap(), b"corrupt-B");
    assert_eq!(
        store.read_object(&Sha256Digest::of_bytes(b"O")).unwrap(),
        b"O"
    );
    assert_eq!(fs::read(fixture.game.join("nvngx_dlss.dll")).unwrap(), b"O");
}

#[test]
fn bounded_objects_and_unsupported_snapshot_metadata_are_rejected() {
    // Given a physically oversized existing object and unsupported mode metadata.
    let fixture = Fixture::new();
    let store = fixture.vault();
    let digest = Sha256Digest::of_bytes(b"oversized");
    let object = store.layout().object(&digest);
    let file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&object)
        .unwrap();
    file.set_len(types::MAX_DLL_BYTES + 1).unwrap();
    fs::set_permissions(&object, fs::Permissions::from_mode(0o600)).unwrap();
    // When bounded readers and metadata validation are used.
    assert!(matches!(
        store.read_object(&digest),
        Err(UpscalingError::Integrity)
    ));
    fixture.write("nvngx_dlss.dll", b"O");
    let root = fixture.anchor();
    let snapshot = store.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
    let installation = store.installation(root.identity()).unwrap();
    let mut resources = vec![resource(&root, b"nvngx_dlss.dll", &snapshot)];
    if let TransactionResource::GameEntry { original, .. } = &mut resources[0] {
        *original = regular(b"O", 0o4640);
    }
    assert!(installation.initialize(Some(10), resources).is_err());
    // Then no guessed manifest or live mutation was published.
    assert!(!store.layout().manifest(root.identity()).exists());
    assert_eq!(
        fs::metadata(&object).unwrap().len(),
        types::MAX_DLL_BYTES + 1
    );
    assert_eq!(fs::read(fixture.game.join("nvngx_dlss.dll")).unwrap(), b"O");
}
