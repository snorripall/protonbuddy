use super::*;

#[test]
fn stale_selected_inode_refuses_before_staging() {
    let fixture = Fixture::new(Some("%command%"));
    let selected = fixture.select();
    let locks = fixture.lock(&selected);
    let replacement = fixture.path("222").with_extension("replacement");
    fs::write(&replacement, config(Some("FOO=foreign %command%"))).unwrap();
    fs::rename(&replacement, fixture.path("222")).unwrap();
    let before = fs::read(fixture.path("222")).unwrap();
    let session = ConfigSession::open(&selected).unwrap();
    unchanged_refusal(
        &fixture,
        session
            .stage_apply(
                &loader("dxgi"),
                WineLoadOrder::NativeThenBuiltin,
                &Sha256Digest::of_bytes(b"stale-selected"),
                0,
                &locks,
            )
            .map(|_| ()),
        &before,
    );
}

#[test]
fn fresh_external_edit_between_stage_and_publish_survives() {
    let fixture = Fixture::new(Some("%command%"));
    let selected = fixture.select();
    let locks = fixture.lock(&selected);
    let session = ConfigSession::open(&selected).unwrap();
    let prepared = session
        .stage_apply(
            &loader("dxgi"),
            WineLoadOrder::NativeThenBuiltin,
            &Sha256Digest::of_bytes(b"stale-publish"),
            0,
            &locks,
        )
        .unwrap();
    let foreign = config(Some("FOO=foreign %command% --later"));
    fixture.write("222", &foreign);
    assert!(matches!(
        prepared.publish(&locks),
        Err(LaunchError::Safety(UpscalingError::Conflict))
    ));
    assert_eq!(fs::read(fixture.path("222")).unwrap(), foreign);
    session
        .remove_transient(prepared.transient(), &locks)
        .unwrap();
    fixture.no_transients();
}

#[test]
fn changed_owned_rule_refuses_restore_unchanged() {
    for value in ["WINEDLLOVERRIDES=dxgi=b %command%", "%command%", ""] {
        let fixture = Fixture::new(Some("%command%"));
        let selected = fixture.select();
        let locks = fixture.lock(&selected);
        let session = ConfigSession::open(&selected).unwrap();
        let record = apply(&session, &locks, "dxgi", b"changed-rule");
        fixture.write("222", &config(Some(value)));
        let before = fs::read(fixture.path("222")).unwrap();
        unchanged_refusal(
            &fixture,
            session
                .stage_restore(
                    &record,
                    &Sha256Digest::of_bytes(b"changed-restore"),
                    1,
                    &locks,
                )
                .map(|_| ()),
            &before,
        );
    }
}

#[test]
fn symlink_and_hardlink_configs_refuse_without_following() {
    for linked in [true, false] {
        let fixture = Fixture::new(Some("%command%"));
        let path = fixture.path("222");
        let outside = fixture
            .temporary
            .as_ref()
            .unwrap()
            .path()
            .join("outside.vdf");
        fs::write(&outside, config(Some("FOO=outside %command%"))).unwrap();
        let outside_before = fs::read(&outside).unwrap();
        fs::remove_file(&path).unwrap();
        if linked {
            symlink(&outside, &path).unwrap();
        } else {
            fs::hard_link(&outside, &path).unwrap();
        }
        assert!(select_config(&fixture.steam, APP, Some("222")).is_err());
        assert_eq!(fs::read(&outside).unwrap(), outside_before);
        fixture.no_transients();
    }
}
