use super::{events::*, fixture::*, writer::Writer};
use std::{fs, sync::mpsc::TryRecvError};
#[path = "recovery.rs"]
mod recovery;
pub use recovery::{interrupted, missed_close, two_writers};

pub fn completed() {
    // Given: subscribe to both directory/state and child barriers before Save/create.
    let f = Fixture::new("completed");
    let prepared = f.prepare();
    let directory = prepared.retained().directory();
    assert_eq!(prepared.retained().state(), CaptureState::Prepared);
    assert!(prepared.preview().contains("log_duration=60"));
    assert!(!prepared.preview().contains("MANGOHUD_LOG_FILE"));
    assert_eq!(f.launch(), ORIGINAL);
    let (armed, events) = prepared.arm().unwrap();
    let mut writer = Writer::start(&directory.join("game.csv"), &f.input);
    let active = armed.activate(&f.target()).unwrap();
    configured(&events);
    // When: a real child writes actual-schema bytes but holds its fd until CLOSE.
    writer.create();
    let context = created(&events);
    assert_eq!(context.observed.build_id.as_deref(), Some("321"));
    assert_eq!(f.count("benchmark_runs"), 0);
    assert!(matches!(events.try_recv(), Err(TryRecvError::Empty)));
    println!("T14_HELD_OPEN runs=0 writer_barrier=OPEN");
    f.build(999);
    f.edit(&format!("{} --later", f.launch()));
    writer.close();
    closed(&events);
    finished(&events, CaptureState::Imported);
    let record = active.finish().unwrap();
    // Then: immutable creation context, full rows/diagnostics and one SQL commit.
    assert_eq!(record.outcome().cleanup, CleanupOutcome::Restored);
    assert_eq!(f.count("benchmark_runs"), 1);
    assert_eq!(f.count("benchmark_captures"), 1);
    assert_eq!(f.count("benchmark_samples"), 3);
    assert_eq!(f.count("benchmark_contexts"), 1);
    assert_eq!(f.count("performances"), 2);
    let run = BenchmarkStore::open(&f.database)
        .unwrap()
        .load_run(record.outcome().run_id.as_ref().unwrap())
        .unwrap();
    assert_eq!(run.context, context);
    assert_eq!(run.run.scenario, "fixed-scene");
    assert_eq!(run.run.protocol.as_deref(), Some("offline-event-v1"));
    assert_eq!(run.run.replicate_group, None);
    match run.capture {
        MangoHudDocument::Samples(capture) => {
            assert_eq!(capture.samples.len(), 3);
            assert_eq!(capture.samples[0].elapsed_ns, Some(ElapsedNs(4_000_000)));
            assert_eq!(capture.samples[2].fps, None);
            assert_eq!(capture.metadata.diagnostic_count, 1);
            assert_eq!(
                capture.metadata.source_sha256,
                digest(&fs::read(&f.input).unwrap())
            );
            assert_eq!(
                capture.metadata.source.sampling,
                SamplingProvenance::Declared(SamplingMode::PerFrame)
            );
        }
        other => panic!("not samples: {other:?}"),
    }
    assert_eq!(context.observed.execution_gpu, None);
    assert_eq!(
        context.observed.frame_generation_runtime,
        RuntimeObservation::Unknown
    );
    assert_eq!(
        context.observed.upscaler_runtime,
        RuntimeObservation::Unknown
    );
    assert!(context.declared.unknown_launch_redacted);
    assert!(f.launch().contains("--literal 'keep this' --later"));
    assert!(!f.launch().contains("output_folder"));
    assert!(f.launch().contains("MANGOHUD_CONFIG='fps,no_display=1'"));
    let retained = discover(&f.root).unwrap();
    assert_eq!(retained.len(), 1);
    assert_eq!(retained[0].state(), CaptureState::Imported);
    assert_eq!(f.count("benchmark_runs"), 1);
    f.receipt("completed", &record);
}
pub fn cancelled() {
    // Given: a recording child and an unrelated later launch edit.
    let f = Fixture::new("cancelled");
    let prepared = f.prepare();
    let directory = prepared.retained().directory();
    let (armed, events) = prepared.arm().unwrap();
    let mut writer = Writer::start(&directory.join("game.csv"), &f.input);
    let active = armed.activate(&f.target()).unwrap();
    configured(&events);
    writer.create();
    created(&events);
    f.edit(&format!("{} --after-save", f.launch()));
    // When: cancellation ends the observer even though the writer remains open.
    let record = active.cancel().unwrap();
    finished(&events, CaptureState::Cancelled);
    // Then: no import, no owned keys, unrelated suffix/other account survive.
    assert_eq!(record.state(), CaptureState::Cancelled);
    assert_eq!(record.outcome().cleanup, CleanupOutcome::Restored);
    assert!(f.launch().ends_with("--after-save"));
    assert!(!f.launch().contains("output_folder"));
    assert_eq!(f.count("benchmark_runs"), 0);
    writer.close();
    assert_eq!(
        discover(&f.root).unwrap()[0].state(),
        CaptureState::Cancelled
    );
    assert_eq!(f.count("benchmark_runs"), 0);
    f.receipt("cancelled", &record);
}
