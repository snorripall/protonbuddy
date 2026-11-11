use super::*;

#[test]
fn private_delta_and_transient_identifiers_roundtrip_without_profile_payload() {
    let value = regression();
    let fixture = Fixture::new(Some(&value));
    let selected = fixture.select();
    let locks = fixture.lock(&selected);
    let session = ConfigSession::open(&selected).unwrap();
    let prepared = session
        .stage_apply(
            &loader("dxgi"),
            WineLoadOrder::NativeThenBuiltin,
            &Sha256Digest::of_bytes(b"journal"),
            0,
            &locks,
        )
        .unwrap();
    let record = serde_json::to_value(prepared.record()).unwrap();
    assert_eq!(record["resource"]["kind"], "owned_wine_rule");
    assert_eq!(record["resource"]["steam_user"], "222");
    assert_eq!(record["resource"]["app_id"], APP);
    assert!(record["resource"].get("snapshot").is_none());
    let serialized = serde_json::to_string(&record).unwrap();
    for private in [
        "FOO",
        "gamemoderun",
        "dinput8",
        "Playtime",
        "UserLocalConfigStore",
        "%command%",
    ] {
        assert!(!serialized.contains(private));
    }
    let decoded: OwnedRuleRecord = serde_json::from_value(record).unwrap();
    assert_eq!(&decoded, prepared.record());
    let identifier: TransientConfig =
        serde_json::from_str(&serde_json::to_string(prepared.transient()).unwrap()).unwrap();
    assert_eq!(&identifier, prepared.transient());
    assert_eq!(
        session.reconcile(&decoded, &locks).unwrap(),
        RuleState::Before
    );
    session.remove_transient(&identifier, &locks).unwrap();
    fixture.no_transients();
}

#[test]
fn foreign_stage_and_sibling_files_survive_cleanup_refusal() {
    let fixture = Fixture::new(Some("%command%"));
    let selected = fixture.select();
    let locks = fixture.lock(&selected);
    let session = ConfigSession::open(&selected).unwrap();
    let prepared = session
        .stage_apply(
            &loader("dxgi"),
            WineLoadOrder::NativeThenBuiltin,
            &Sha256Digest::of_bytes(b"foreign-stage"),
            0,
            &locks,
        )
        .unwrap();
    let path = Path::new(std::ffi::OsStr::from_bytes(
        prepared.transient().path.as_bytes(),
    ));
    let sibling = path.with_extension("user-owned");
    fs::write(&sibling, b"sibling bytes").unwrap();
    fs::write(path, b"external replacement bytes").unwrap();
    assert!(matches!(
        session.remove_transient(prepared.transient(), &locks),
        Err(LaunchError::Safety(UpscalingError::Conflict))
    ));
    assert_eq!(fs::read(path).unwrap(), b"external replacement bytes");
    assert_eq!(fs::read(&sibling).unwrap(), b"sibling bytes");
    assert_eq!(
        fs::read(fixture.path("222")).unwrap(),
        config(Some("%command%"))
    );
    println!(
        "TASK7_LAUNCH_FOREIGN_PRESERVED {}",
        json!({
            "stage_path": path, "stage_sha256": digest(&fs::read(path).unwrap()),
            "sibling_path": sibling, "sibling_sha256": digest(&fs::read(&sibling).unwrap()),
            "cleanup_refused": true, "removed_only_by_synthetic_fixture_close": true
        })
    );
}
