use super::*;

#[test]
fn snapshots_are_independent_even_when_source_changes() {
    // Given O captured through the real store, not the red hard-link strategy.
    let fixture = Fixture::new();
    fixture.write("source.dll", b"O");
    let store = fixture.vault();
    let root = fixture.anchor();
    let snapshot = store.capture(&root, &relative(b"source.dll")).unwrap();
    let source = fixture.game.join("source.dll");
    let object = store.layout().object(&Sha256Digest::of_bytes(b"O"));
    // When the synthetic source is externally updated.
    fs::write(&source, b"A").unwrap();
    // Then immutable O is retained independently with mode metadata.
    assert_eq!(fs::read(&object).unwrap(), b"O");
    assert_ne!(
        fs::metadata(&source).unwrap().ino(),
        fs::metadata(&object).unwrap().ino()
    );
    assert_eq!(snapshot, regular(b"O", 0o640));
    assert_eq!(mode(&object), 0o600);
    assert_eq!(fs::metadata(&object).unwrap().nlink(), 1);
}

#[test]
fn generations_require_reconciliation_and_relocation_never_attaches_by_app_id() {
    // Given a retained first baseline O and an external update A.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", b"O");
    let store = fixture.vault();
    let root = fixture.anchor();
    let o = store.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
    let installation = store.installation(root.identity()).unwrap();
    let first = installation
        .initialize(Some(10), vec![resource(&root, b"nvngx_dlss.dll", &o)])
        .unwrap();
    fixture.write("nvngx_dlss.dll", b"A");
    let a = store.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
    let resources = vec![resource(&root, b"nvngx_dlss.dll", &a)];
    assert!(matches!(
        installation.initialize(Some(11), resources.clone()),
        Err(UpscalingError::Conflict)
    ));
    // When explicit reconciliation appends a generation, then the install relocates.
    let second = installation
        .reconcile_generation(&first, Some(11), resources.clone())
        .unwrap();
    assert!(matches!(
        installation.reconcile_generation(&first, Some(12), resources),
        Err(UpscalingError::Conflict)
    ));
    let retained = installation.manifest().unwrap().unwrap();
    assert_eq!(retained.originals.len(), 2);
    assert_eq!(retained.originals[0].snapshot_id, first);
    assert_eq!(retained.originals[1].snapshot_id, second);
    drop(installation);
    let moved = fixture.root.join("relocated");
    fs::rename(&fixture.game, &moved).unwrap();
    let relocated = AnchoredRoot::open(12345, &moved).unwrap();
    // Then same app ID has a distinct store; explicit old identity still permits export.
    assert_ne!(root.identity().id(), relocated.identity().id());
    assert!(
        store
            .installation(relocated.identity())
            .unwrap()
            .manifest()
            .unwrap()
            .is_none()
    );
    let archived = store.installation(root.identity()).unwrap();
    archived
        .export_generation(&first, &fixture.root.join("old-export"))
        .unwrap();
    assert_eq!(
        fs::read(fixture.root.join("old-export/0/payload")).unwrap(),
        b"O"
    );
    fs::create_dir(&fixture.game).unwrap();
    fs::set_permissions(&fixture.game, fs::Permissions::from_mode(0o700)).unwrap();
    let reinstalled = fixture.anchor();
    assert_ne!(root.identity().id(), reinstalled.identity().id());
    assert!(
        store
            .installation(reinstalled.identity())
            .unwrap()
            .manifest()
            .unwrap()
            .is_none()
    );
    assert_eq!(
        store.read_object(&Sha256Digest::of_bytes(b"O")).unwrap(),
        b"O"
    );
}

#[test]
fn links_absence_raw_names_and_modes_export_as_independent_representations() {
    // Given a raw internal link, an absent entry, and a non-UTF-8 target.
    let fixture = Fixture::new();
    let raw = OsString::from_vec(b"referent-\xff.dll".to_vec());
    fs::write(fixture.game.join(&raw), b"link-referent").unwrap();
    fs::set_permissions(fixture.game.join(&raw), fs::Permissions::from_mode(0o640)).unwrap();
    symlink(&raw, fixture.game.join("nvngx_dlss.dll")).unwrap();
    let store = fixture.vault();
    let root = fixture.anchor();
    let link = store.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
    let absent = store.capture(&root, &relative(b"dxgi.dll")).unwrap();
    let raw_snapshot = store.capture(&root, &relative(raw.as_bytes())).unwrap();
    assert_eq!(absent, EntrySnapshot::Absent);
    let resources = vec![
        resource(&root, b"nvngx_dlss.dll", &link),
        resource(&root, b"dxgi.dll", &absent),
        resource(&root, raw.as_bytes(), &raw_snapshot),
    ];
    let installation = store.installation(root.identity()).unwrap();
    let generation = installation
        .initialize(Some(10), resources.clone())
        .unwrap();
    let output = fixture.root.join("export");
    // When the retained generation is exported to a new selected directory.
    installation
        .export_generation(&generation, &output)
        .unwrap();
    // Then raw representation, exact mode, absence and independent bytes survive.
    assert_eq!(
        fs::read(output.join("0/link-text")).unwrap(),
        raw.as_bytes()
    );
    assert_eq!(
        fs::read(output.join("0/payload")).unwrap(),
        b"link-referent"
    );
    assert_eq!(mode(&output.join("0/payload")), 0o640);
    assert!(!output.join("1/payload").exists());
    let manifest: types::OriginalGeneration =
        serde_json::from_slice(&fs::read(output.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest.resources, resources);
    let object = store
        .layout()
        .object(&Sha256Digest::of_bytes(b"link-referent"));
    assert_ne!(
        file_identity(&object),
        file_identity(&output.join("0/payload"))
    );
    assert_ne!(
        file_identity(&object),
        file_identity(&fixture.game.join(&raw))
    );
    assert!(matches!(
        installation.export_generation(&generation, &output),
        Err(UpscalingError::Conflict)
    ));
    fs::write(output.join("0/payload"), b"export-only-change").unwrap();
    assert_eq!(
        store
            .read_object(&Sha256Digest::of_bytes(b"link-referent"))
            .unwrap(),
        b"link-referent"
    );
    assert_eq!(
        fs::read_link(fixture.game.join("nvngx_dlss.dll"))
            .unwrap()
            .as_os_str()
            .as_bytes(),
        raw.as_bytes()
    );
}
