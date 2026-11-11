use super::*;

#[test]
fn absent_empty_and_populated_fields_restore_exact_distinctions() {
    for value in [
        None,
        Some(""),
        Some("FOO=one gamemoderun %command% --arg 'literal'"),
    ] {
        let fixture = Fixture::new(value);
        let before = fs::read(fixture.path("222")).unwrap();
        let selected = fixture.select();
        let locks = fixture.lock(&selected);
        let session = ConfigSession::open(&selected).unwrap();
        let record = apply(&session, &locks, "dxgi", b"presence");
        undo(&session, &locks, &record, b"presence-undo");
        assert_eq!(fs::read(fixture.path("222")).unwrap(), before);
        fixture.no_transients();
    }
}

#[test]
fn quoted_unquoted_and_empty_assignments_restore_exact_bytes() {
    for value in [
        "WINEDLLOVERRIDES=dinput8=n,b FOO=one %command%",
        "WINEDLLOVERRIDES='dinput8=n,b;version=b' %command%",
        "WINEDLLOVERRIDES=\"\" %command%",
        "WINEDLLOVERRIDES= %command%",
        "WINEDLLOVERRIDES=dxgi=b %command%",
        "WINEDLLOVERRIDES=\"dxgi=;version=n\" %command%",
    ] {
        let fixture = Fixture::new(Some(value));
        let before = fs::read(fixture.path("222")).unwrap();
        let selected = fixture.select();
        let locks = fixture.lock(&selected);
        let session = ConfigSession::open(&selected).unwrap();
        let record = apply(&session, &locks, "dxgi", b"assignment");
        assert_eq!(record.delta.loader(), &loader("dxgi"));
        assert_eq!(record.delta.after(), WineLoadOrder::NativeThenBuiltin);
        assert_eq!(
            record.delta.before(),
            owned_rule(value, &loader("dxgi")).unwrap()
        );
        undo(&session, &locks, &record, b"assignment-undo");
        assert_eq!(fs::read(fixture.path("222")).unwrap(), before);
        fixture.no_transients();
    }
}

#[test]
fn every_canonical_wine_order_is_reversible() {
    for order in [
        WineLoadOrder::NativeThenBuiltin,
        WineLoadOrder::BuiltinThenNative,
        WineLoadOrder::NativeOnly,
        WineLoadOrder::BuiltinOnly,
        WineLoadOrder::Disabled,
    ] {
        let fixture = Fixture::new(Some("WINEDLLOVERRIDES='dxgi=b;version=n' %command%"));
        let before = fs::read(fixture.path("222")).unwrap();
        let selected = fixture.select();
        let locks = fixture.lock(&selected);
        let session = ConfigSession::open(&selected).unwrap();
        let prepared = session
            .stage_apply(
                &loader("dxgi"),
                order,
                &Sha256Digest::of_bytes(b"order"),
                0,
                &locks,
            )
            .unwrap();
        let record = prepared.record().clone();
        assert_eq!(record.delta.after(), order);
        let receipt = prepared.publish(&locks).unwrap();
        session
            .remove_transient(&prepared.displaced(&receipt).unwrap(), &locks)
            .unwrap();
        undo(&session, &locks, &record, b"order-undo");
        assert_eq!(fs::read(fixture.path("222")).unwrap(), before);
        fixture.no_transients();
    }
}

#[test]
fn later_unrelated_rules_survive_removing_an_introduced_assignment() {
    let fixture = Fixture::new(Some("FOO=\"a b\" %command%"));
    let selected = fixture.select();
    let locks = fixture.lock(&selected);
    let session = ConfigSession::open(&selected).unwrap();
    let record = apply(&session, &locks, "dxgi", b"later-rules");
    fixture.write(
        "222",
        &config(Some(
            "WINEDLLOVERRIDES=\"version=b;dxgi=n,b;dinput8=n\" FOO=\"later\" %command%",
        )),
    );
    undo(&session, &locks, &record, b"later-rules-undo");
    assert_eq!(
        fs::read(fixture.path("222")).unwrap(),
        config(Some(
            "WINEDLLOVERRIDES=\"version=b;dinput8=n\" FOO=\"later\" %command%"
        ))
    );
    fixture.no_transients();
}

#[test]
fn later_arguments_survive_restoring_an_originally_absent_field() {
    let fixture = Fixture::new(None);
    let selected = fixture.select();
    let locks = fixture.lock(&selected);
    let session = ConfigSession::open(&selected).unwrap();
    let record = apply(&session, &locks, "dxgi", b"absent-later");
    fixture.write(
        "222",
        &config(Some(
            "WINEDLLOVERRIDES=\"dxgi=n,b\" %command% --later \"keep {x}\"",
        )),
    );
    undo(&session, &locks, &record, b"absent-later-undo");
    assert_eq!(
        fs::read(fixture.path("222")).unwrap(),
        config(Some("%command% --later \"keep {x}\""))
    );
    fixture.no_transients();
}
