use super::*;

#[test]
fn repeated_unpublished_interruptions_reconcile_and_clean_from_identifiers() {
    let fixture = Fixture::new(Some("%command%"));
    let selected = fixture.select();
    let before = fs::read(fixture.path("222")).unwrap();
    for index in 0..3 {
        let locks = fixture.lock(&selected);
        let session = ConfigSession::open(&selected).unwrap();
        let prepared = session
            .stage_apply(
                &loader("dxgi"),
                WineLoadOrder::NativeThenBuiltin,
                &Sha256Digest::of_bytes(b"interruptions"),
                index,
                &locks,
            )
            .unwrap();
        let record: OwnedRuleRecord =
            serde_json::from_str(&serde_json::to_string(prepared.record()).unwrap()).unwrap();
        let transient: TransientConfig =
            serde_json::from_str(&serde_json::to_string(prepared.transient()).unwrap()).unwrap();
        drop(prepared);
        drop(session);
        drop(locks);
        let resumed_locks = fixture.lock(&selected);
        let resumed = ConfigSession::open(&selected).unwrap();
        assert_eq!(
            resumed.reconcile(&record, &resumed_locks).unwrap(),
            RuleState::Before
        );
        resumed
            .remove_transient(&transient, &resumed_locks)
            .unwrap();
        assert_eq!(fs::read(fixture.path("222")).unwrap(), before);
        fixture.no_transients();
    }
}

#[test]
fn interrupted_publication_reconciles_and_cleans_exact_displaced_identifier() {
    let fixture = Fixture::new(Some("%command%"));
    let selected = fixture.select();
    let before = fs::read(fixture.path("222")).unwrap();
    let locks = fixture.lock(&selected);
    let session = ConfigSession::open(&selected).unwrap();
    let prepared = session
        .stage_apply(
            &loader("dxgi"),
            WineLoadOrder::NativeThenBuiltin,
            &Sha256Digest::of_bytes(b"published-interruption"),
            0,
            &locks,
        )
        .unwrap();
    let record: OwnedRuleRecord =
        serde_json::from_str(&serde_json::to_string(prepared.record()).unwrap()).unwrap();
    let receipt = prepared.publish(&locks).unwrap();
    let displaced: TransientConfig = serde_json::from_str(
        &serde_json::to_string(&prepared.displaced(&receipt).unwrap()).unwrap(),
    )
    .unwrap();
    drop(prepared);
    drop(session);
    drop(locks);
    let locks = fixture.lock(&selected);
    let resumed = ConfigSession::open(&selected).unwrap();
    assert_eq!(
        resumed.reconcile(&record, &locks).unwrap(),
        RuleState::Installed
    );
    resumed.remove_transient(&displaced, &locks).unwrap();
    undo(&resumed, &locks, &record, b"published-interruption-undo");
    assert_eq!(fs::read(fixture.path("222")).unwrap(), before);
    fixture.no_transients();
}

#[test]
fn interrupted_retirement_resumes_only_exact_owned_entry() {
    let fixture = Fixture::new(Some("%command%"));
    let selected = fixture.select();
    let locks = fixture.lock(&selected);
    let session = ConfigSession::open(&selected).unwrap();
    let prepared = session
        .stage_apply(
            &loader("dxgi"),
            WineLoadOrder::NativeThenBuiltin,
            &Sha256Digest::of_bytes(b"retirement"),
            0,
            &locks,
        )
        .unwrap();
    let path = Path::new(std::ffi::OsStr::from_bytes(
        prepared.transient().path.as_bytes(),
    ));
    let retired = PathBuf::from(format!("{}.retired", path.display()));
    fs::rename(path, &retired).unwrap();
    session
        .remove_transient(prepared.transient(), &locks)
        .unwrap();
    assert_eq!(
        fs::symlink_metadata(&retired).unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    session
        .remove_transient(prepared.transient(), &locks)
        .unwrap();
    fixture.no_transients();
}

#[test]
fn missing_or_block_valued_launch_field_refuses_unsafe_restoration() {
    let fixture = Fixture::new(Some("%command%"));
    let selected = fixture.select();
    let locks = fixture.lock(&selected);
    let session = ConfigSession::open(&selected).unwrap();
    let record = apply(&session, &locks, "dxgi", b"missing-field");
    for bytes in [
        config(None),
        String::from_utf8(config(Some("%command%")))
            .unwrap()
            .replace("\"LaunchOptions\"\t\"%command%\"", "\"LaunchOptions\" {}")
            .into_bytes(),
    ] {
        fixture.write("222", &bytes);
        unchanged_refusal(
            &fixture,
            session
                .stage_restore(
                    &record,
                    &Sha256Digest::of_bytes(b"missing-field-restore"),
                    1,
                    &locks,
                )
                .map(|_| ()),
            &bytes,
        );
    }
}
