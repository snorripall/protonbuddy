use super::*;

#[test]
fn journal_reload_preserves_original_before_after_and_expected_intent() {
    // Given immutable O and a newly observed A, with intended B archived.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", b"O");
    let store = fixture.vault();
    let root = fixture.anchor();
    let original = store.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
    let installation = store.installation(root.identity()).unwrap();
    let generation = installation
        .initialize(
            Some(10),
            vec![resource(&root, b"nvngx_dlss.dll", &original)],
        )
        .unwrap();
    fixture.write("nvngx_dlss.dll", b"A");
    let before = store.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
    store.store_object(b"B").unwrap();
    let mut selected = resource(&root, b"nvngx_dlss.dll", &before);
    if let TransactionResource::GameEntry {
        original: o, after, ..
    } = &mut selected
    {
        *o = original;
        *after = regular(b"B", 0o640);
    }
    let pending = record(&root, generation.clone(), vec![selected], b"O-A-B");
    installation.begin(&pending).unwrap();
    let prepared = installation.prepare(&pending).unwrap();
    let publication = intent(
        &fixture,
        0,
        root.preflight(&relative(b"nvngx_dlss.dll"))
            .unwrap()
            .authority()
            .entry
            .clone(),
    );
    let intended = installation.intent(&prepared, publication.clone()).unwrap();
    drop(installation);
    drop(store);
    // When the store and durable journal are reopened.
    let reloaded_store = fixture.vault();
    let reloaded = reloaded_store.installation(root.identity()).unwrap();
    let journal = reloaded.journal(&intended.operation_id).unwrap();
    // Then exact identity/intent references and all objects survive with no game change.
    assert_eq!(journal, intended);
    assert_eq!(journal.publications, vec![publication]);
    let before_export = fixture.root.join("before-export");
    reloaded
        .export_generation(&journal.before_snapshot, &before_export)
        .unwrap();
    assert_eq!(fs::read(before_export.join("0/payload")).unwrap(), b"A");
    assert_eq!(mode(&before_export.join("0/payload")), 0o640);
    assert_eq!(
        reloaded.manifest().unwrap().unwrap().originals[0].snapshot_id,
        generation
    );
    for bytes in [b"O", b"A", b"B"] {
        assert_eq!(
            reloaded_store
                .read_object(&Sha256Digest::of_bytes(bytes))
                .unwrap(),
            bytes
        );
    }
    assert_eq!(fs::read(fixture.game.join("nvngx_dlss.dll")).unwrap(), b"A");
    assert!(matches!(
        reloaded.prepare(&pending),
        Err(UpscalingError::Conflict)
    ));
}

#[test]
fn stale_intents_completion_identity_and_incomplete_success_are_refused() {
    // Given a Prepared two-resource journal and one durable publication intent.
    let fixture = Fixture::new();
    fixture.write("one.dll", b"O");
    fixture.write("two.dll", b"T");
    let store = fixture.vault();
    let root = fixture.anchor();
    let resources = [("one.dll", b"O".as_slice()), ("two.dll", b"T".as_slice())]
        .iter()
        .map(|(name, _)| {
            let snapshot = store.capture(&root, &relative(name.as_bytes())).unwrap();
            resource(&root, name.as_bytes(), &snapshot)
        })
        .collect::<Vec<_>>();
    let installation = store.installation(root.identity()).unwrap();
    let generation = installation
        .initialize(Some(10), resources.clone())
        .unwrap();
    let pending = record(&root, generation, resources, b"stale-intent");
    installation.begin(&pending).unwrap();
    installation.begin(&pending).unwrap();
    let prepared = installation.prepare(&pending).unwrap();
    let publication = intent(
        &fixture,
        0,
        Some(file_identity(&fixture.game.join("one.dll"))),
    );
    let intended = installation.intent(&prepared, publication.clone()).unwrap();
    // When stale or mismatching completions/success claims are submitted.
    assert!(matches!(
        installation.intent(&prepared, publication.clone()),
        Err(UpscalingError::Conflict)
    ));
    assert!(
        installation
            .complete(
                &intended,
                Some(FilesystemIdentity {
                    device: 0,
                    inode: 0
                }),
                publication.displaced_identity.clone()
            )
            .is_err()
    );
    assert!(
        installation
            .record_state(&intended, JournalState::Active, None)
            .is_err()
    );
    let completed = installation
        .complete(
            &intended,
            Some(publication.staging_identity.clone()),
            publication.displaced_identity,
        )
        .unwrap();
    assert!(
        installation
            .record_state(&completed, JournalState::Active, None)
            .is_err()
    );
    // Then the journal retains exact intent data without claiming a complete bundle.
    assert_eq!(
        installation.journal(&completed.operation_id).unwrap(),
        completed
    );
    let recovery = installation
        .record_state(&completed, JournalState::RecoveryNeeded, None)
        .unwrap();
    assert_eq!(recovery.original_generation, completed.original_generation);
    assert_eq!(recovery.before_snapshot, completed.before_snapshot);
    assert_eq!(fs::read(fixture.game.join("one.dll")).unwrap(), b"O");
    assert_eq!(fs::read(fixture.game.join("two.dll")).unwrap(), b"T");
}
