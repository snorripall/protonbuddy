use super::*;

#[test]
fn ambiguous_accounts_require_explicit_selection_without_writes() {
    let fixture = Fixture::new(Some("%command%"));
    let before = fs::read(fixture.path("222")).unwrap();
    let other = fs::read(fixture.path("111")).unwrap();
    assert!(matches!(
        select_config(&fixture.steam, APP, None),
        Err(LaunchError::NeedsConfiguration(
            ConfigurationReason::AccountSelection
        ))
    ));
    assert_eq!(fs::read(fixture.path("222")).unwrap(), before);
    assert_eq!(fs::read(fixture.path("111")).unwrap(), other);
    fixture.no_transients();
}

#[test]
fn unique_matching_app_selects_account_not_enumeration_order() {
    let fixture = Fixture::new(Some("%command%"));
    fs::create_dir_all(fixture.steam.join("userdata/333/config")).unwrap();
    fixture.write(
        "111",
        &String::from_utf8(config(Some("%command%")))
            .unwrap()
            .replace(&APP.to_string(), "12345")
            .into_bytes(),
    );
    let selected = select_config(&fixture.steam, APP, None).unwrap();
    assert_eq!(selected.steam_user(), "222");
    assert!(matches!(
        select_config(&fixture.steam, APP, Some("333")),
        Err(LaunchError::NeedsConfiguration(
            ConfigurationReason::MissingApp
        ))
    ));
    fixture.no_transients();
}

#[test]
fn missing_app_and_invalid_account_refuse_unchanged() {
    let fixture = Fixture::new(Some("%command%"));
    let before = fs::read(fixture.path("222")).unwrap();
    assert!(matches!(
        select_config(&fixture.steam, 1, Some("222")),
        Err(LaunchError::NeedsConfiguration(
            ConfigurationReason::MissingApp
        ))
    ));
    assert!(matches!(
        select_config(&fixture.steam, APP, Some("../111")),
        Err(LaunchError::Safety(UpscalingError::InvalidInput))
    ));
    assert_eq!(fs::read(fixture.path("222")).unwrap(), before);
    fixture.no_transients();
}

#[test]
fn config_lock_is_shared_across_installations_and_released() {
    let fixture = Fixture::new(Some("%command%"));
    let selected = fixture.select();
    let locks = fixture.lock(&selected);
    let other_game = fixture
        .temporary
        .as_ref()
        .unwrap()
        .path()
        .join("other-game");
    fs::create_dir(&other_game).unwrap();
    let other = AnchoredRoot::open(12345, &other_game).unwrap();
    assert!(matches!(
        selected.lock(&fixture.locks, other.identity()),
        Err(LaunchError::Safety(UpscalingError::Conflict))
    ));
    drop(locks);
    let reacquired = selected.lock(&fixture.locks, other.identity()).unwrap();
    drop(reacquired);
    fixture.no_transients();
}

#[test]
fn missing_selected_lock_cannot_stage() {
    let fixture = Fixture::new(Some("%command%"));
    let selected = fixture.select();
    let game = AnchoredRoot::open(APP, &fixture.game).unwrap();
    let locks = LockSet::try_acquire(&fixture.locks, game.identity(), &[]).unwrap();
    let session = ConfigSession::open(&selected).unwrap();
    let before = fs::read(fixture.path("222")).unwrap();
    unchanged_refusal(
        &fixture,
        session
            .stage_apply(
                &loader("dxgi"),
                WineLoadOrder::NativeThenBuiltin,
                &Sha256Digest::of_bytes(b"missing-lock"),
                0,
                &locks,
            )
            .map(|_| ()),
        &before,
    );
}

#[test]
fn mismatched_owned_resource_cannot_restore_another_account() {
    let fixture = Fixture::new(Some("%command%"));
    let selected = fixture.select();
    let locks = fixture.lock(&selected);
    let session = ConfigSession::open(&selected).unwrap();
    let mut record = apply(&session, &locks, "dxgi", b"invalid-resource");
    if let TransactionResource::OwnedWineRule { steam_user, .. } = &mut record.resource {
        *steam_user = "111".to_owned();
    }
    let before = fs::read(fixture.path("222")).unwrap();
    unchanged_refusal(
        &fixture,
        session
            .stage_restore(
                &record,
                &Sha256Digest::of_bytes(b"invalid-resource-restore"),
                1,
                &locks,
            )
            .map(|_| ()),
        &before,
    );
}
