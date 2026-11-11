use crate::fixture::*;
use std::{fs, io::ErrorKind, os::unix::fs::PermissionsExt};

#[test]
fn transaction_failure_rolls_back_capture_samples_context_and_run() {
    for (label, trigger) in [
        (
            "sample-rollback",
            "CREATE TRIGGER fail BEFORE INSERT ON benchmark_samples WHEN NEW.ordinal=1 BEGIN SELECT RAISE(ABORT,'sample failure'); END",
        ),
        (
            "context-rollback",
            "CREATE TRIGGER fail BEFORE INSERT ON benchmark_contexts BEGIN SELECT RAISE(ABORT,'context failure'); END",
        ),
        (
            "run-rollback",
            "CREATE TRIGGER fail BEFORE INSERT ON benchmark_runs BEGIN SELECT RAISE(ABORT,'run failure'); END",
        ),
    ] {
        // Given: a real SQLite abort after earlier writes in the same transaction.
        let fixture = Sandbox::new(label);
        let mut store = fixture.open();
        fixture.sql(trigger);
        let before = fixture.state();
        let run = run("rollback");
        // When
        let result = import(&mut store, &run, &context(&run.context_id.0));
        // Then: native failure is retained, not replaced by partial success.
        assert!(matches!(result, Err(StoreError::Sql(_))), "{result:?}");
        assert_eq!(fixture.state(), before);
        assert_eq!(fixture.count("pragma_foreign_key_check"), 0);
    }
}

#[test]
fn deletion_failure_rolls_back_cascades_and_leaves_comparison_selection_intact() {
    // Given: failure after selected run deletion and the cascade into samples.
    let fixture = Sandbox::new("delete-rollback");
    let mut store = fixture.open();
    let run = run("selected");
    import(&mut store, &run, &context(&run.context_id.0)).unwrap();
    fixture.sql("CREATE TRIGGER fail BEFORE DELETE ON benchmark_contexts BEGIN SELECT RAISE(ABORT,'delete failure'); END");
    let before = fixture.state();
    let mut selection = RunSelection {
        selected: vec![run.run_id.clone()],
        comparison: Some([run.run_id.clone(), RunId("retained".into())]),
    };
    let prior_selection = selection.clone();
    // When
    let result = store.delete_run(&run.run_id, &mut selection);
    // Then
    assert!(matches!(result, Err(StoreError::Sql(_))));
    assert_eq!(fixture.state(), before);
    assert_eq!(selection, prior_selection);
    assert_eq!(fixture.count("pragma_foreign_key_check"), 0);
}

#[test]
fn future_schema_is_refused_without_rewriting_database_or_legacy_rows() {
    // Given
    let fixture = Sandbox::new("future-schema");
    drop(fixture.open());
    fixture.sql("UPDATE benchmark_schema_version SET version=999");
    let bytes = fs::read(&fixture.path).unwrap();
    // When
    let result = BenchmarkStore::open(&fixture.path);
    // Then
    assert!(matches!(result, Err(StoreError::FutureSchema(999))));
    assert_eq!(fs::read(&fixture.path).unwrap(), bytes);
}

#[test]
fn permission_denial_is_real_for_the_ordinary_user_and_does_not_modify_database() {
    // Given
    let fixture = Sandbox::new("permission-denial");
    let bytes = fs::read(&fixture.path).unwrap();
    fs::set_permissions(&fixture.path, fs::Permissions::from_mode(0o400)).unwrap();
    let actual = fs::OpenOptions::new().write(true).open(&fixture.path);
    // When
    let result = BenchmarkStore::open(&fixture.path);
    fs::set_permissions(&fixture.path, fs::Permissions::from_mode(0o600)).unwrap();
    // Then: fails rather than skipping or accepting root's access.
    assert_eq!(actual.unwrap_err().kind(), ErrorKind::PermissionDenied);
    assert!(matches!(
        result,
        Err(StoreError::Io(ErrorKind::PermissionDenied))
    ));
    assert_eq!(fs::read(&fixture.path).unwrap(), bytes);
}

#[test]
fn foreign_capture_ids_and_run_identity_collisions_never_publish_partial_rows() {
    // Given
    let fixture = Sandbox::new("foreign-ids");
    let mut store = fixture.open();
    let first = run("first");
    let first_context = context(&first.context_id.0);
    import(&mut store, &first, &first_context).unwrap();
    let before = fixture.state();
    let mut foreign_game = game();
    foreign_game.installation_id = "foreign-installation".into();
    let foreign = RunImport {
        bytes: FRAME,
        source: CaptureSource {
            capture_id: first.capture_id.clone(),
            sampling: SamplingProvenance::Unknown,
        },
        game: &foreign_game,
        run: &first,
        context: &first_context,
    };
    // When / Then
    assert!(matches!(
        store.import(foreign),
        Err(StoreError::ForeignCapture)
    ));
    let missing = run("nonexistent");
    assert!(matches!(
        store.add_run(&game(), &missing, &context(&missing.context_id.0)),
        Err(StoreError::ForeignCapture)
    ));
    let mut mismatch = first.clone();
    mismatch.capture_id = CaptureId("different-source-id".into());
    let result = store.import(RunImport {
        bytes: FRAME,
        source: CaptureSource {
            capture_id: first.capture_id.clone(),
            sampling: SamplingProvenance::Unknown,
        },
        game: &game(),
        run: &mismatch,
        context: &first_context,
    });
    assert!(matches!(result, Err(StoreError::ForeignCapture)));
    assert_eq!(fixture.state(), before);
}

#[test]
fn changed_context_with_reused_identity_is_refused_and_new_capture_is_rolled_back() {
    // Given
    let fixture = Sandbox::new("immutable-conflict");
    let mut store = fixture.open();
    let first = run("first");
    let original = context(&first.context_id.0);
    import(&mut store, &first, &original).unwrap();
    let before = fixture.state();
    let mut next = run("next");
    next.context_id = first.context_id.clone();
    let mut changed = original.clone();
    changed.declared.graphics = Some("changed-current-settings".into());
    // When
    let result = store.import(RunImport {
        bytes: b"fps,frametime,elapsed\n30,33,1\n",
        source: CaptureSource {
            capture_id: next.capture_id.clone(),
            sampling: SamplingProvenance::Unknown,
        },
        game: &game(),
        run: &next,
        context: &changed,
    });
    // Then
    assert!(matches!(result, Err(StoreError::IdentityConflict)));
    assert_eq!(fixture.state(), before);
}

#[test]
fn malformed_input_and_inconsistent_records_never_create_rows() {
    // Given
    let fixture = Sandbox::new("invalid-input");
    let mut store = fixture.open();
    let mut run = run("invalid");
    let mut context = context(&run.context_id.0);
    let before = fixture.state();
    // When / Then
    for bytes in [
        b"not a log".as_slice(),
        b"fps,frametime,elapsed\n60,10,2\n40,8,1\n",
    ] {
        assert!(matches!(
            store.import(RunImport {
                bytes,
                source: CaptureSource {
                    capture_id: run.capture_id.clone(),
                    sampling: SamplingProvenance::Unknown
                },
                game: &game(),
                run: &run,
                context: &context,
            }),
            Err(StoreError::Import(_))
        ));
    }
    run.window = Some(TimeWindow {
        start_ns: ElapsedNs(10),
        end_ns: ElapsedNs(5),
    });
    assert!(matches!(
        import(&mut store, &run, &context),
        Err(StoreError::InvalidRecord)
    ));
    run.window = None;
    context
        .declared
        .recognized_launch_settings
        .push(("PASSWORD".into(), "secret".into()));
    assert!(matches!(
        import(&mut store, &run, &context),
        Err(StoreError::InvalidRecord)
    ));
    assert_eq!(fixture.state(), before);
}
