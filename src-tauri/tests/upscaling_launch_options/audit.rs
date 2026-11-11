use super::*;

#[test]
fn real_owned_rule_audit() {
    // Given: real fixture VDF, escaped quotes, Unicode byte positions, two accounts.
    let original = regression();
    let fixture = Fixture::new(Some(&original));
    let selected = fixture.select();
    assert_eq!(selected.steam_user(), "222");
    assert_eq!(selected.path(), &absolute(&fixture.path("222")));
    let before222 = fs::read(fixture.path("222")).unwrap();
    let before111 = fs::read(fixture.path("111")).unwrap();
    // Keep the original inode alive while checking exchanges; an unlinked
    // inode may otherwise be recycled by the filesystem during this test.
    let original_config = fs::File::open(fixture.path("222")).unwrap();
    let inode222 = original_config.metadata().unwrap().ino();
    let inode111 = fs::metadata(fixture.path("111")).unwrap().ino();
    assert_eq!(selected.identity().inode, inode222);
    let locks = fixture.lock(&selected);
    let session = ConfigSession::open(&selected).unwrap();

    // When: both recipe loader variants are merged, then restored around a later edit.
    let dxgi = apply(&session, &locks, "dxgi", b"audit-dxgi");
    let selected_after = fixture.select();
    let later_session = ConfigSession::open(&selected_after).unwrap();
    let winmm = apply(&later_session, &locks, "winmm", b"audit-winmm");
    let merged = fs::read(fixture.path("222")).unwrap();
    let expected_launch = original.replacen(
        "dinput8=n,b;version=b",
        "dinput8=n,b;version=b;dxgi=n,b;winmm=n,b",
        1,
    );
    assert_eq!(merged, config(Some(&expected_launch)));
    assert_eq!(
        owned_rule(&expected_launch, &loader("dxgi")).unwrap(),
        Some(WineLoadOrder::NativeThenBuiltin)
    );
    assert_eq!(
        owned_rule(&expected_launch, &loader("winmm")).unwrap(),
        Some(WineLoadOrder::NativeThenBuiltin)
    );
    assert_eq!(
        owned_rule(&expected_launch, &loader("dinput8")).unwrap(),
        Some(WineLoadOrder::NativeThenBuiltin)
    );
    assert_eq!(
        owned_rule(&expected_launch, &loader("version")).unwrap(),
        Some(WineLoadOrder::BuiltinOnly)
    );
    let installed_inode222 = fs::metadata(fixture.path("222")).unwrap().ino();
    assert_ne!(installed_inode222, inode222);
    let external_launch = expected_launch.replace("FOO=\"a b\"", "FOO=\"later unrelated\"")
        + " --external \"keep {span}\"";
    fixture.write("222", &config(Some(&external_launch)));
    undo(&later_session, &locks, &winmm, b"audit-undo-winmm");
    undo(&later_session, &locks, &dxgi, b"audit-undo-dxgi");
    let restored_launch =
        original.replace("FOO=\"a b\"", "FOO=\"later unrelated\"") + " --external \"keep {span}\"";
    assert_eq!(
        fs::read(fixture.path("222")).unwrap(),
        config(Some(&restored_launch))
    );
    assert_eq!(
        later_session.reconcile(&dxgi, &locks).unwrap(),
        RuleState::Before
    );
    let restored_sha = digest(&fs::read(fixture.path("222")).unwrap());
    let selected_final = fixture.select();
    let final_session = ConfigSession::open(&selected_final).unwrap();
    let conflict_rule = apply(&final_session, &locks, "dxgi", b"audit-conflict-install");
    let conflicting_launch =
        restored_launch.replacen("dinput8=n,b;version=b", "dinput8=n,b;version=b;dxgi=b", 1);
    fixture.write("222", &config(Some(&conflicting_launch)));
    let conflict_before = fs::read(fixture.path("222")).unwrap();
    let conflict_inode = fs::metadata(fixture.path("222")).unwrap().ino();
    let refusal = final_session.stage_restore(
        &conflict_rule,
        &Sha256Digest::of_bytes(b"audit-refuse"),
        2,
        &locks,
    );
    assert!(matches!(
        refusal,
        Err(LaunchError::Safety(UpscalingError::Conflict))
    ));
    assert_eq!(
        final_session.reconcile(&conflict_rule, &locks).unwrap(),
        RuleState::Conflict
    );
    assert_eq!(fs::read(fixture.path("222")).unwrap(), conflict_before);
    assert_eq!(
        fs::metadata(fixture.path("222")).unwrap().ino(),
        conflict_inode
    );

    // Then: actual file bytes prove the only deltas; no launch/profile payload is emitted.
    assert_eq!(fs::read(fixture.path("111")).unwrap(), before111);
    assert_eq!(fs::metadata(fixture.path("111")).unwrap().ino(), inode111);
    fixture.no_transients();
    println!(
        "TASK7_LAUNCH_RULE_AUDIT {}",
        json!({
            "registration": "T7-launch", "fixture": fixture.temporary.as_ref().unwrap().path(),
            "selected_account": "222", "untouched_account": "111",
            "selected_config": fixture.path("222"), "untouched_config": fixture.path("111"),
            "selected222": { "before_sha256": digest(&before222), "merged_sha256": digest(&merged),
                "restored_with_external_sha256": restored_sha, "conflict_sha256": digest(&conflict_before),
                "before_inode": inode222, "installed_inode": installed_inode222,
                "conflict_before_inode": conflict_inode, "conflict_after_inode": fs::metadata(fixture.path("222")).unwrap().ino() },
            "untouched111": { "before_sha256": digest(&before111),
                "after_sha256": digest(&fs::read(fixture.path("111")).unwrap()),
                "before_inode": inode111, "after_inode": fs::metadata(fixture.path("111")).unwrap().ino() },
            "parsed_owned_rules": { "dxgi": "native_then_builtin", "winmm": "native_then_builtin" },
            "assertions": { "only_selected_launch_field_changed": true, "escaped_spans_preserved": true,
                "unicode_byte_spans_preserved": true, "quoted_braces_preserved": true, "wrapper_spans_preserved": true,
                "dinput8_version_preserved": true, "external_unrelated_edits_survived": true,
                "conflicting_owned_restore_refused_unchanged": true, "untouched111_bytes_and_inode_equal": true,
                "owned_transients_absent": true }
        })
    );
}
