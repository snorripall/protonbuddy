use super::*;

#[test]
fn real_vault_audit() {
    // Given a real O/A history, raw internal link, absence and private owned rule.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", b"audit-O");
    fixture.write("referent.dll", b"audit-link");
    let raw_link = b"./referent.dll";
    symlink(OsStr::from_bytes(raw_link), fixture.game.join("link.dll")).unwrap();
    let store = fixture.vault();
    let root = fixture.anchor();
    let o = store.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
    let link = store.capture(&root, &relative(b"link.dll")).unwrap();
    let absent = store.capture(&root, &relative(b"dxgi.dll")).unwrap();
    let owned = wine(&fixture);
    let baseline = vec![
        resource(&root, b"nvngx_dlss.dll", &o),
        resource(&root, b"link.dll", &link),
        resource(&root, b"dxgi.dll", &absent),
        owned.clone(),
    ];
    let installation = store.installation(root.identity()).unwrap();
    let generation = installation.initialize(Some(10), baseline).unwrap();
    fixture.write("nvngx_dlss.dll", b"audit-A");
    let a = store.capture(&root, &relative(b"nvngx_dlss.dll")).unwrap();
    store.store_object(b"audit-B").unwrap();
    let mut selected = resource(&root, b"nvngx_dlss.dll", &a);
    if let TransactionResource::GameEntry {
        original, after, ..
    } = &mut selected
    {
        *original = o.clone();
        *after = regular(b"audit-B", 0o640);
    }
    let pending = record(&root, generation.clone(), vec![selected], b"real-audit");
    installation.begin(&pending).unwrap();
    let prepared = installation.prepare(&pending).unwrap();
    let publication = intent(
        &fixture,
        0,
        Some(file_identity(&fixture.game.join("nvngx_dlss.dll"))),
    );
    let intended = installation.intent(&prepared, publication.clone()).unwrap();
    drop(installation);
    // When actual typed records reload and independent exports are compared.
    let reloaded = store.installation(root.identity()).unwrap();
    let journal = reloaded.journal(&pending.operation_id).unwrap();
    assert_eq!(journal, intended);
    let output = fixture.root.join("audit-export");
    reloaded.export_generation(&generation, &output).unwrap();
    let before_export = fixture.root.join("audit-before-export");
    reloaded
        .export_generation(&journal.before_snapshot, &before_export)
        .unwrap();
    assert_eq!(
        fs::read(before_export.join("0/payload")).unwrap(),
        b"audit-A"
    );
    assert_ne!(
        file_identity(&before_export.join("0/payload")),
        file_identity(&store.layout().object(&Sha256Digest::of_bytes(b"audit-A")))
    );
    let o_object = store.layout().object(&Sha256Digest::of_bytes(b"audit-O"));
    let a_object = store.layout().object(&Sha256Digest::of_bytes(b"audit-A"));
    let o_hash = Sha256Digest::of_bytes(&fs::read(&o_object).unwrap());
    let a_hash = Sha256Digest::of_bytes(&fs::read(&a_object).unwrap());
    let o_identity = file_identity(&o_object);
    let a_identity = file_identity(&a_object);
    let source_identity = file_identity(&fixture.game.join("nvngx_dlss.dll"));
    let export_identity = file_identity(&output.join("0/payload"));
    assert_ne!(o_identity, a_identity);
    assert_ne!(o_identity, source_identity);
    assert_ne!(o_identity, export_identity);
    assert_eq!(fs::read(output.join("0/payload")).unwrap(), b"audit-O");
    assert_eq!(fs::read(output.join("1/payload")).unwrap(), b"audit-link");
    assert_eq!(fs::read(output.join("1/link-text")).unwrap(), raw_link);
    assert_eq!(mode(&output.join("0/payload")), 0o640);
    assert_eq!(mode(&o_object), 0o600);
    assert!(!output.join("2/payload").exists());
    assert_eq!(
        fs::read_link(fixture.game.join("link.dll"))
            .unwrap()
            .as_os_str()
            .as_bytes(),
        raw_link
    );
    let exported: types::OriginalGeneration =
        serde_json::from_slice(&fs::read(output.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(exported.resources.last().unwrap(), &owned);
    for record_path in [
        store.layout().manifest(root.identity()),
        store
            .layout()
            .journal(root.identity(), &pending.operation_id),
        output.join("manifest.json"),
    ] {
        let text = fs::read_to_string(record_path).unwrap();
        assert!(!text.contains("PRIVATE_PROFILE"));
        assert!(!text.contains("FOO=private"));
        assert!(!text.contains("--private-argument"));
    }
    assert!(
        !store
            .layout()
            .object(&Sha256Digest::of_bytes(
                &fs::read(fixture.root.join("selected.vdf")).unwrap()
            ))
            .exists()
    );
    let b_object = store.layout().object(&Sha256Digest::of_bytes(b"audit-B"));
    fs::write(&b_object, b"corrupted-audit-B").unwrap();
    let corrupt_refused = matches!(
        reloaded.journal(&pending.operation_id),
        Err(UpscalingError::Integrity)
    );
    assert!(corrupt_refused);
    assert_eq!(fs::read(&b_object).unwrap(), b"corrupted-audit-B");
    assert_eq!(
        fs::read(fixture.game.join("nvngx_dlss.dll")).unwrap(),
        b"audit-A"
    );
    assert_eq!(fs::read(&o_object).unwrap(), b"audit-O");
    assert_eq!(fs::read(&a_object).unwrap(), b"audit-A");
    let emitted = serde_json::json!({
        "schema_version":1,"channel":"real_vault_audit","owner":"T7-vault","fixture":fixture.root,
        "store":store.layout().data_root,"export":output,"before_export":before_export,
        "original_generation":generation,"O":{"sha256":o_hash,"identity":o_identity,"mode":mode(&o_object)},
        "A":{"sha256":a_hash,"identity":a_identity,"mode":mode(&a_object)},
        "source_identity":source_identity,"export_identity":export_identity,
        "source_mode":mode(&fixture.game.join("nvngx_dlss.dll")),"export_mode":mode(&output.join("0/payload")),
        "raw_link_text":fs::read_link(fixture.game.join("link.dll")).unwrap().as_os_str().as_bytes(),
        "link_snapshot":link,"absence":absent,"reloaded_intents":journal.publications,
        "owned_rule":owned,
        "assertions":{"O_A_distinct_inodes":true,"source_archive_distinct_inodes":true,
            "export_archive_distinct_inodes":true,"export_bytes_equal":true,
            "export_link_text_equal":true,"mode_preserved":true,"absence_preserved":true,
            "original_and_before_retained":true,"intent_reloaded_exactly":true,
            "corruption_refused":corrupt_refused,"corrupt_object_retained":true,
            "owned_rule_privacy":true,"no_game_mutation_by_vault":true,
            "before_export_independent_and_equal":true}
    });
    drop(reloaded);
    let release = store.installation(root.identity()).unwrap();
    // The corrupt intended-after object affects journals, not baseline objects.
    assert!(release.manifest().unwrap().is_some());
    drop(release);
    println!(
        "TASK7_VAULT_LOCK_RELEASE {}",
        serde_json::json!({"owner":"T7-vault","fixture":fixture.root,"reacquired":true,"released":true})
    );
    println!("TASK7_VAULT_VAULT_AUDIT {emitted}");
}
