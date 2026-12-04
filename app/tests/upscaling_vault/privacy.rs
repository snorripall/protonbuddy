use super::*;

#[test]
fn owned_rule_records_never_archive_full_config_or_launch_payload() {
    // Given a selected synthetic config with unrelated private launch text.
    let fixture = Fixture::new();
    let owned = wine(&fixture);
    let full_config = fs::read(fixture.root.join("selected.vdf")).unwrap();
    let store = fixture.vault();
    let root = fixture.anchor();
    let (config_root, config_name) =
        AnchoredRoot::open_config(&absolute(&fixture.root.join("selected.vdf"))).unwrap();
    assert!(matches!(
        store.capture(&config_root, &config_name),
        Err(UpscalingError::InvalidResource)
    ));
    let installation = store.installation(root.identity()).unwrap();
    let generation = installation
        .initialize(Some(10), vec![owned.clone()])
        .unwrap();
    let mut selected = owned;
    if let TransactionResource::OwnedWineRule { after, .. } = &mut selected {
        *after = Some(types::WineLoadOrder::NativeThenBuiltin);
    }
    let pending = record(
        &root,
        generation.clone(),
        vec![selected],
        b"owned-rule-private",
    );
    installation.begin(&pending).unwrap();
    installation.prepare(&pending).unwrap();
    // When records are reloaded and independently exported.
    let output = fixture.root.join("rule-export");
    installation
        .export_generation(&generation, &output)
        .unwrap();
    // Then only typed owned delta/selected target exists; no archival byte object.
    assert_eq!(
        fs::read_dir(store.layout().data_root.join("objects"))
            .unwrap()
            .count(),
        0
    );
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
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(value.is_object());
    }
    assert_eq!(
        fs::read(fixture.root.join("selected.vdf")).unwrap(),
        full_config
    );
    let mut smuggled = serde_json::to_value(&pending).unwrap();
    smuggled["plan"]["resources"][0]["full_launch_options"] = "FOO=private %command%".into();
    assert!(serde_json::from_value::<OperationRecord>(smuggled).is_err());
}
