use super::*;
use std::os::unix::fs::symlink;

#[test]
fn mismatched_last_copy_refuses_the_whole_initial_set() {
    // Given a valid first copy and a mislabeled last DLL.
    let f = Fixture::new();
    let development = duplicate(&f);
    let first = fs::read(&development).unwrap();
    let foreign = dll("nvngx_dlssd.dll", 20 << 16);
    fs::write(&f.target, &foreign).unwrap();
    cache(&f);
    // When preflighting all targets.
    let error = f
        .manager
        .install_feature(&f.game, FEATURE, RELEASE)
        .unwrap_err();
    // Then no valid earlier target or journal was mutated.
    assert_eq!(error.completed, 0);
    assert!(matches!(error.error, UpscalingError::InvalidComponent));
    assert_eq!(fs::read(development).unwrap(), first);
    assert_eq!(fs::read(&f.target).unwrap(), foreign);
    assert!(!f.manager.data.path.join("components").exists());
}

#[test]
fn conflicting_last_copy_blocks_both_operations_before_any_mutation() {
    // Given two managed copies and foreign bytes on the last target.
    let f = Fixture::new();
    let development = duplicate(&f);
    cache(&f);
    f.manager
        .install_feature(&f.game, FEATURE, RELEASE)
        .unwrap();
    let foreign = dll("nvngx_dlss.dll", 25 << 16);
    fs::write(&f.target, &foreign).unwrap();
    // When either feature operation validates the whole initial set.
    for error in [
        f.manager
            .install_feature(&f.game, FEATURE, RELEASE)
            .unwrap_err(),
        f.manager.restore_feature(&f.game, FEATURE).unwrap_err(),
    ] {
        // Then the first managed copy was not silently updated or restored.
        assert_eq!(error.completed, 0);
        assert!(matches!(error.error, UpscalingError::Conflict));
    }
    assert_eq!(
        fs::read(development).unwrap(),
        dll("nvngx_dlss.dll", 21 << 16)
    );
    assert_eq!(fs::read(&f.target).unwrap(), foreign);
}

#[test]
fn corrupt_last_backup_blocks_restore_before_first_copy_changes() {
    // Given two managed targets and a corrupt second original.
    let f = Fixture::new();
    let development = duplicate(&f);
    cache(&f);
    f.manager
        .install_feature(&f.game, FEATURE, RELEASE)
        .unwrap();
    let root = validate::root(&f.game).unwrap();
    let entry = root
        .preflight(&RelativePathBytes::try_from(b"nvngx_dlss.dll".to_vec()).unwrap())
        .unwrap();
    let ledger = f
        .manager
        .ledger(&root, entry.authority(), false)
        .unwrap()
        .unwrap();
    fs::write(ledger.path.join("original.dll"), b"damaged").unwrap();
    // When restore checks all originals.
    let error = f.manager.restore_feature(&f.game, FEATURE).unwrap_err();
    // Then there is no partial restoration.
    assert_eq!(error.completed, 0);
    assert!(matches!(error.error, UpscalingError::Integrity));
    assert_eq!(
        fs::read(development).unwrap(),
        dll("nvngx_dlss.dll", 21 << 16)
    );
}

#[test]
fn second_publication_failure_reports_partial_completion_and_stops() {
    // Given a collision on the second copy's staging path.
    let f = Fixture::new();
    let development = duplicate(&f);
    let escrow = collision(&f, b"nvngx_dlss.dll", 0);
    cache(&f);
    // When the first publication succeeds and the second cannot stage.
    let error = f
        .manager
        .install_feature(&f.game, FEATURE, RELEASE)
        .unwrap_err();
    // Then success is not returned and the completed copy is not rolled back.
    assert_eq!(error.completed, 1);
    assert!(std::error::Error::source(&error).is_some());
    assert_eq!(
        fs::read(development).unwrap(),
        dll("nvngx_dlss.dll", 21 << 16)
    );
    assert_eq!(fs::read(&f.target).unwrap(), f.original);
    assert_eq!(fs::read(escrow).unwrap(), b"foreign escrow");
}

#[test]
fn restore_failure_reports_only_completed_restorations() {
    // Given two managed copies and a collision for the second restoration.
    let f = Fixture::new();
    let development = duplicate(&f);
    let original = fs::read(&development).unwrap();
    cache(&f);
    f.manager
        .install_feature(&f.game, FEATURE, RELEASE)
        .unwrap();
    collision(&f, b"nvngx_dlss.dll", 1);
    // When automatic restoration reaches the blocked second target.
    let error = f.manager.restore_feature(&f.game, FEATURE).unwrap_err();
    // Then the first original is restored, while the second remains recoverable.
    assert_eq!(error.completed, 1);
    assert_eq!(fs::read(development).unwrap(), original);
    assert_eq!(
        fs::read(&f.target).unwrap(),
        dll("nvngx_dlss.dll", 21 << 16)
    );
}

#[test]
fn refresh_refuses_same_bytes_on_foreign_inode_after_first_apply() {
    // Given a pinned initial set and a byte-identical replacement for the last target.
    let f = Fixture::new();
    let development = duplicate(&f);
    let batch = Batch::capture(&f.game, FEATURE).unwrap();
    let package = f.package("nvngx_dlss.dll", 21 << 16);
    let arriving = Path::new(&f.game.path).join("arriving");
    fs::write(&arriving, &f.original).unwrap();
    fs::set_permissions(&arriving, fs::Permissions::from_mode(0o751)).unwrap();
    // When a foreign inode arrives exactly after the first verified apply.
    let error = f
        .manager
        .install_batch(&f.game, batch, &package, |plan| {
            let outcome = f.manager.apply(&f.game, plan)?;
            fs::rename(&arriving, &f.target).unwrap();
            Ok(outcome)
        })
        .unwrap_err();
    // Then refreshed scan IDs cannot reauthorize that foreign inode.
    assert_eq!(error.completed, 1);
    assert!(matches!(error.error, UpscalingError::StalePlan));
    assert_eq!(fs::read(&f.target).unwrap(), f.original);
    assert_eq!(
        fs::read(development).unwrap(),
        dll("nvngx_dlss.dll", 21 << 16)
    );
}

#[test]
fn initial_authority_survives_acquisition_latency() {
    // Given initial snapshots followed by a changed target during acquisition.
    let f = Fixture::new();
    let batch = Batch::capture(&f.game, FEATURE).unwrap();
    let package = f.package("nvngx_dlss.dll", 21 << 16);
    let foreign = dll("nvngx_dlss.dll", 24 << 16);
    fs::write(&f.target, &foreign).unwrap();
    // When acquired bytes are finally ready.
    let error = f
        .manager
        .install_batch(&f.game, batch, &package, |plan| {
            f.manager.apply(&f.game, plan)
        })
        .unwrap_err();
    // Then the operation refuses rather than rebasing its initial target.
    assert_eq!(error.completed, 0);
    assert!(matches!(error.error, UpscalingError::StalePlan));
    assert_eq!(fs::read(&f.target).unwrap(), foreign);
}

#[test]
fn ambiguous_publication_is_an_error_not_a_completed_copy() {
    // Given a publication boundary that loses its verified receipt.
    let f = Fixture::new();
    duplicate(&f);
    let batch = Batch::capture(&f.game, FEATURE).unwrap();
    let package = f.package("nvngx_dlss.dll", 21 << 16);
    // When publication happened but the journal cannot establish completion.
    let error = f
        .manager
        .install_batch(&f.game, batch, &package, |plan| {
            f.manager.apply_inner(&f.game, plan, |entry, stage, locks| {
                entry.publish(stage, locks)?;
                Err(UpscalingError::RecoveryNeeded)
            })
        })
        .unwrap_err();
    // Then uncertain copies are excluded, and no later copy is touched.
    assert_eq!(error.completed, 0);
    assert!(matches!(error.error, UpscalingError::RecoveryNeeded));
    assert_eq!(fs::read(&f.target).unwrap(), f.original);
}

#[test]
fn cached_payload_tampering_refuses_predownload_and_install() {
    // Given a retained validated handle whose materialized DLL was altered.
    let f = Fixture::new();
    cache(&f);
    f.manager
        .with_release(RELEASE, |package| {
            fs::write(package.cache_path().join("nvngx_dlss.dll"), b"damaged").unwrap();
            Ok::<_, UpscalingError>(())
        })
        .unwrap();
    // When predownload readiness or installation reuses it.
    assert!(matches!(
        f.manager.download_release(RELEASE),
        Err(UpscalingError::Integrity)
    ));
    let error = f
        .manager
        .install_feature(&f.game, FEATURE, RELEASE)
        .unwrap_err();
    // Then cached validation is not trusted without rechecking the bytes.
    assert_eq!(error.completed, 0);
    assert!(matches!(error.error, UpscalingError::Integrity));
    assert_eq!(fs::read(&f.target).unwrap(), f.original);
}

#[test]
fn busy_or_incomplete_inventory_refuses_without_changes() {
    // Given a valid release and a held installation lock.
    let f = Fixture::new();
    cache(&f);
    let root = validate::root(&f.game).unwrap();
    let locks = f.manager.lock(&root).unwrap();
    // When an automatic operation meets the lock or an external symlink.
    let error = f
        .manager
        .install_feature(&f.game, FEATURE, RELEASE)
        .unwrap_err();
    assert_eq!(error.completed, 0);
    assert!(matches!(error.error, UpscalingError::Conflict));
    drop(locks);
    symlink(
        "/missing-fixture-path",
        Path::new(&f.game.path).join("foreign-link"),
    )
    .unwrap();
    let error = f
        .manager
        .install_feature(&f.game, FEATURE, RELEASE)
        .unwrap_err();
    // Then neither condition authorizes mutation.
    assert_eq!(error.completed, 0);
    assert!(matches!(error.error, UpscalingError::StalePlan));
    assert_eq!(fs::read(&f.target).unwrap(), f.original);
}
