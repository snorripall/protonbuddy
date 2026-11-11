use super::*;
use crate::upscaling::paths::PublicationBoundary;

#[test]
fn stale_target_and_changed_game_authority_refuse_without_overwrite() {
    // Given a reviewed plan and a foreign target change.
    let f = Fixture::new();
    let plan = f.plan();
    let foreign = dll("nvngx_dlss.dll", 23 << 16);
    fs::write(&f.target, &foreign).unwrap();
    // When applying the stale plan.
    assert!(matches!(
        f.manager.apply(&f.game, plan),
        Err(UpscalingError::StalePlan)
    ));
    // Then foreign bytes survive.
    assert_eq!(fs::read(&f.target).unwrap(), foreign);
    let plan = f.plan();
    let mut other = f.game.clone();
    other.id = "54321".to_owned();
    assert!(matches!(
        f.manager.apply(&other, plan),
        Err(UpscalingError::StalePlan)
    ));
}

#[test]
fn wrong_package_and_mislabeled_target_component_refuse() {
    // Given an SR candidate and a validated RR package.
    let f = Fixture::new();
    let package = f.package("nvngx_dlssd.dll", 21 << 16);
    // When preparing a component mismatch.
    assert!(matches!(
        f.manager.plan(&f.game, &f.candidate(), &package, "fixture"),
        Err(UpscalingError::InvalidComponent)
    ));
    // Then the original is unchanged; a mislabeled PE is also ineligible.
    assert_eq!(fs::read(&f.target).unwrap(), f.original);
    fs::write(&f.target, dll("nvngx_dlssd.dll", 20 << 16)).unwrap();
    assert!(matches!(
        f.manager.plan(
            &f.game,
            &f.candidate(),
            &f.package("nvngx_dlss.dll", 21 << 16),
            "fixture"
        ),
        Err(UpscalingError::InvalidComponent)
    ));
}

#[test]
fn linked_targets_traversal_ids_and_linked_storage_refuse() {
    // Given a selected target replaced by an internal symlink.
    let f = Fixture::new();
    let id = f.candidate();
    let referent = Path::new(&f.game.path).join("payload.bin");
    fs::rename(&f.target, &referent).unwrap();
    symlink("payload.bin", &f.target).unwrap();
    // When attempting switch preparation.
    assert!(matches!(
        f.manager.plan(
            &f.game,
            &id,
            &f.package("nvngx_dlss.dll", 21 << 16),
            "fixture"
        ),
        Err(UpscalingError::UnsafePath)
    ));
    // Then links and referent bytes survive; fabricated traversal never resolves.
    assert_eq!(fs::read(&referent).unwrap(), f.original);
    let fake = CandidateId::for_path(
        &Sha256Digest::of_bytes(b"fake"),
        b"../nvngx_dlss.dll",
        ComponentKind::DlssSuperResolution,
    );
    assert!(matches!(
        f.manager.plan(
            &f.game,
            &fake,
            &f.package("nvngx_dlss.dll", 21 << 16),
            "fixture"
        ),
        Err(UpscalingError::StalePlan)
    ));
    let linked = f.temporary.path().join("linked");
    symlink(&f.manager.data.path, &linked).unwrap();
    assert!(matches!(
        SwapManager::with_roots(&linked, &f.manager.cache.path),
        Err(UpscalingError::UnsafePath)
    ));
}

#[test]
fn prepublication_failure_retains_durable_original_and_can_close_safely() {
    // Given a staged-name conflict before publication.
    let f = Fixture::new();
    let plan = f.plan();
    let id = mutation::operation_id(plan.root.identity(), &plan.authority.relative_path, 1);
    let collision = Path::new(&f.game.path).join(format!(".protonbuddy-{}-0.stage", id.as_str()));
    fs::write(&collision, b"foreign escrow").unwrap();
    // When staging fails.
    assert!(f.manager.apply(&f.game, plan).is_err());
    // Then original remains live and durable, pending state is reported, and no escrow is removed.
    assert_eq!(fs::read(&f.target).unwrap(), f.original);
    assert_eq!(
        f.manager.inspect(&f.game).unwrap().management[0].state,
        SwapState::RecoveryNeeded
    );
    assert_eq!(
        f.manager.restore(&f.game, &f.candidate()).unwrap().state,
        SwapState::Restored
    );
    assert_eq!(fs::read(collision).unwrap(), b"foreign escrow");
}

#[test]
fn racing_foreign_publication_is_retained_and_blocks_automatic_restore() {
    // Given a plan and a replacement at the exact atomic publication boundary.
    let f = Fixture::new();
    let plan = f.plan();
    let id = mutation::operation_id(plan.root.identity(), &plan.authority.relative_path, 1);
    let foreign = dll("nvngx_dlss.dll", 24 << 16);
    let arriving = Path::new(&f.game.path).join("arriving");
    fs::write(&arriving, &foreign).unwrap();
    // When the foreign inode arrives immediately before EXCHANGE.
    let outcome = f
        .manager
        .apply_inner(&f.game, plan, |entry, stage, locks| {
            entry.publish_observed(stage, locks, |boundary| {
                if boundary == PublicationBoundary::BeforeRename {
                    fs::rename(&arriving, &f.target).unwrap();
                }
            })
        })
        .unwrap();
    // Then both original and displaced foreign bytes survive, and recovery stays fail-closed.
    assert_eq!(outcome.state, SwapState::RecoveryNeeded);
    assert_eq!(
        fs::read(Path::new(&f.game.path).join(format!(".protonbuddy-{}-0.stage", id.as_str())))
            .unwrap(),
        foreign
    );
    assert!(matches!(
        f.manager.restore(&f.game, &f.candidate()),
        Err(UpscalingError::RecoveryNeeded)
    ));
    let root = validate::root(&f.game).unwrap();
    let inspection = crate::upscaling::inspect::scan(Path::new(&f.game.path));
    let authority = &inspection.candidate(&f.candidate()).unwrap().authority;
    let ledger = f.manager.ledger(&root, authority, false).unwrap().unwrap();
    assert_eq!(
        ledger.read("original.dll", MAX_DLL_BYTES).unwrap().unwrap(),
        f.original
    );
}

#[test]
fn restore_refuses_foreign_target() {
    // Given a switched fixture with a foreign target replacement.
    let f = Fixture::new();
    f.switched();
    let foreign = dll("nvngx_dlss.dll", 25 << 16);
    fs::write(&f.target, &foreign).unwrap();
    // When restore rechecks ownership.
    assert!(matches!(
        f.manager.restore(&f.game, &f.candidate()),
        Err(UpscalingError::Conflict)
    ));
    // Then foreign bytes remain.
    assert_eq!(fs::read(&f.target).unwrap(), foreign);
}

#[test]
fn corrupt_backup_refuses_restore_and_further_switches() {
    // Given a switched fixture whose private original bytes have changed.
    let f = Fixture::new();
    f.switched();
    let root = validate::root(&f.game).unwrap();
    let inspection = crate::upscaling::inspect::scan(Path::new(&f.game.path));
    let authority = &inspection.candidate(&f.candidate()).unwrap().authority;
    let ledger = f.manager.ledger(&root, authority, false).unwrap().unwrap();
    fs::write(ledger.path.join("original.dll"), b"damaged").unwrap();
    let live = fs::read(&f.target).unwrap();
    let plan = f.plan();
    // When either restore or a further confirmed switch uses damaged recovery data.
    assert!(matches!(
        f.manager.restore(&f.game, &f.candidate()),
        Err(UpscalingError::Integrity)
    ));
    assert!(matches!(
        f.manager.apply(&f.game, plan),
        Err(UpscalingError::Integrity)
    ));
    // Then currently installed bytes remain intact.
    assert_eq!(fs::read(&f.target).unwrap(), live);
}

#[test]
fn missing_postpublication_receipt_retains_recovery_and_original() {
    // Given a publication whose caller loses its completion receipt.
    let f = Fixture::new();
    let plan = f.plan();
    // When publication succeeds but the completion boundary fails.
    assert!(matches!(
        f.manager.apply_inner(&f.game, plan, |entry, stage, locks| {
            entry.publish(stage, locks)?;
            Err(UpscalingError::RecoveryNeeded)
        }),
        Err(UpscalingError::RecoveryNeeded)
    ));
    // Then restart sees pending intent and refuses an automatic overwrite.
    let manager = SwapManager::with_roots(&f.manager.data.path, &f.manager.cache.path).unwrap();
    assert_eq!(
        manager.inspect(&f.game).unwrap().management[0].state,
        SwapState::RecoveryNeeded
    );
    assert!(matches!(
        manager.restore(&f.game, &f.candidate()),
        Err(UpscalingError::RecoveryNeeded)
    ));
    let root = validate::root(&f.game).unwrap();
    let inspection = crate::upscaling::inspect::scan(Path::new(&f.game.path));
    let authority = &inspection.candidate(&f.candidate()).unwrap().authority;
    let ledger = manager.ledger(&root, authority, false).unwrap().unwrap();
    assert_eq!(
        ledger.read("original.dll", MAX_DLL_BYTES).unwrap().unwrap(),
        f.original
    );
}
