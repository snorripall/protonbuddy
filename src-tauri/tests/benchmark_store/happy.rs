use crate::fixture::*;
use sha2::{Digest, Sha256};

#[test]
fn old_database_retains_exact_averages_notes_and_unknown_metrics() {
    // Given / When: a database with only the old five-column history and unrelated data.
    let fixture = Sandbox::new("legacy");
    let store = fixture.open();
    let history = store.legacy_history(42).unwrap();
    // Then: the adapter never synthesizes frame statistics.
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].entry.game_id, 42);
    assert_eq!(history[0].entry.timestamp, 100);
    assert!((history[0].entry.fps_avg - 60.5).abs() < f64::EPSILON);
    assert_eq!(history[0].entry.params, "OLD=private %command%");
    assert_eq!(history[0].entry.notes, "original notes");
    assert_eq!(history[0].average_frametime_ms, None);
    assert_eq!(history[0].low_1pct_fps, None);
    assert_eq!(history[0].low_01pct_fps, None);
    assert_eq!(history[0].sampling, SamplingProvenance::Unknown);
    assert_eq!(fixture.count("pragma_table_info('performances')"), 5);
    assert_eq!(fixture.count("performances"), 2);
    assert_eq!(fixture.count("benchmark_runs"), 0);
}

#[test]
fn full_import_reload_and_repeat_keep_original_context_after_config_changes() {
    // Given: completed source bytes and the original declared settings.
    let fixture = Sandbox::new("reload-repeat");
    let mut store = fixture.open();
    let run = run("first");
    let original = context(&run.context_id.0);
    let stored = import(&mut store, &run, &original).unwrap();
    drop(store);
    let mut store = fixture.open();
    assert_eq!(store.load_run(&run.run_id).unwrap(), stored);
    // When: current configuration and the caller's new snapshot change, then bytes repeat.
    fixture.sql(
        "UPDATE game_configurations SET launch_options='DXVK_ASYNC=0 %command%', updated_at=20",
    );
    let mut changed = original.clone();
    changed.declared.resolution = Some(Resolution {
        width: 800,
        height: 600,
    });
    changed.declared.recognized_launch_settings[0].1 = "0".into();
    assert_eq!(import(&mut store, &run, &changed).unwrap(), stored);
    let new_run = crate::fixture::run("new-id");
    changed.context_id = new_run.context_id.clone();
    assert_eq!(import(&mut store, &new_run, &changed).unwrap(), stored);
    // Then: no independent replicate, replacement context or lost sample/provenance.
    assert_eq!(fixture.count("benchmark_runs"), 1);
    assert_eq!(fixture.count("benchmark_contexts"), 1);
    assert_eq!(fixture.count("benchmark_captures"), 1);
    assert_eq!(fixture.count("benchmark_samples"), 2);
    let MangoHudDocument::Samples(capture) = stored.capture else {
        panic!("not samples")
    };
    assert_eq!(
        capture.metadata.source_sha256,
        format!("{:x}", Sha256::digest(FRAME))
    );
    assert_eq!(
        capture.metadata.source.sampling,
        SamplingProvenance::Declared(SamplingMode::PerFrame)
    );
    assert_eq!(capture.samples[0].elapsed_ns, Some(ElapsedNs(4_000_000)));
    assert_eq!(capture.samples[1].frametime_ms, Some(FrameTimeMs(8.0)));
}

#[test]
fn summary_roundtrip_does_not_fabricate_samples_or_distribution_metrics() {
    // Given
    let fixture = Sandbox::new("summary");
    let mut store = fixture.open();
    let run = run("summary");
    let context = context(&run.context_id.0);
    // When
    let stored = store
        .import(RunImport {
            bytes: SUMMARY,
            source: CaptureSource {
                capture_id: run.capture_id.clone(),
                sampling: SamplingProvenance::Unknown,
            },
            game: &game(),
            run: &run,
            context: &context,
        })
        .unwrap();
    // Then
    assert_eq!(store.load_run(&run.run_id).unwrap(), stored);
    assert_eq!(fixture.count("benchmark_samples"), 0);
    let MangoHudDocument::Summary(summary) = stored.capture else {
        panic!("not summary")
    };
    assert_eq!(summary.average_fps, Some(Fps(166.7)));
    assert_eq!(summary.upstream_low_1pct_fps, Some(Fps(125.0)));
}

#[test]
fn selected_deletion_preserves_shared_capture_context_other_games_and_upscaler_data() {
    // Given: two windows over one capture and an independent other-game capture.
    let fixture = Sandbox::new("shared-delete");
    let mut store = fixture.open();
    let first = run("first");
    let shared = context(&first.context_id.0);
    import(&mut store, &first, &shared).unwrap();
    let mut second = first.clone();
    second.run_id = RunId("second".into());
    second.window = Some(TimeWindow {
        start_ns: ElapsedNs(4_000_000),
        end_ns: ElapsedNs(12_000_000),
    });
    store.add_run(&game(), &second, &shared).unwrap();
    let mut other = run("other");
    other.context_id = shared.context_id.clone();
    let other_game = GameKey {
        installation_id: "other-installation".into(),
        app_id: "99".into(),
    };
    store
        .import(RunImport {
            bytes: FRAME,
            source: CaptureSource {
                capture_id: other.capture_id.clone(),
                sampling: SamplingProvenance::Unknown,
            },
            game: &other_game,
            run: &other,
            context: &shared,
        })
        .unwrap();
    let before = fixture.state();
    let mut selection = RunSelection {
        selected: vec![first.run_id.clone(), second.run_id.clone()],
        comparison: Some([first.run_id.clone(), second.run_id.clone()]),
    };
    // When / Then: each deletion retires only the now-unreferenced state.
    let deleted = store.delete_run(&first.run_id, &mut selection).unwrap();
    assert_eq!(
        deleted,
        DeletedRun {
            deleted: true,
            capture_removed: false,
            context_removed: false
        }
    );
    assert_eq!(selection.selected, [second.run_id.clone()]);
    assert_eq!(selection.comparison, None);
    assert_eq!(store.load_run(&second.run_id).unwrap().context, shared);
    assert_eq!(fixture.count("benchmark_samples"), 4);
    let deleted = store.delete_run(&second.run_id, &mut selection).unwrap();
    assert_eq!(
        deleted,
        DeletedRun {
            deleted: true,
            capture_removed: true,
            context_removed: false
        }
    );
    assert_eq!(fixture.count("benchmark_samples"), 2);
    assert_eq!(store.load_run(&other.run_id).unwrap().game, other_game);
    assert_eq!(&fixture.state()[4..], &before[4..]);
    let deleted = store.delete_run(&other.run_id, &mut selection).unwrap();
    assert!(deleted.context_removed && deleted.capture_removed);
    for table in [
        "benchmark_captures",
        "benchmark_contexts",
        "benchmark_samples",
        "benchmark_runs",
    ] {
        assert_eq!(fixture.count(table), 0);
    }
}
