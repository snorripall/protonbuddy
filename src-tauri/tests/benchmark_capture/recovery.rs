use super::super::{events::*, fixture::*, writer::Writer};
use std::fs;
pub fn interrupted() {
    // Given: creation was observed, but the producer has not closed.
    let f = Fixture::new("interrupted");
    let prepared = f.prepare();
    let directory = prepared.retained().directory();
    let (armed, events) = prepared.arm().unwrap();
    let mut writer = Writer::start(&directory.join("game.csv"), &f.input);
    let active = armed.activate(&f.target()).unwrap();
    configured(&events);
    writer.create();
    let context = created(&events);
    // When: interrupt twice across reopening; neither missed close invents success.
    let record = active.interrupt().unwrap();
    finished(&events, CaptureState::Incomplete);
    assert_eq!(record.context(), Some(&context));
    for _ in 0..2 {
        let mut captures = discover(&f.root).unwrap();
        assert_eq!(captures[0].state(), CaptureState::Incomplete);
        let error = captures.remove(0).finalize().unwrap_err();
        assert_eq!(error.issue, CaptureIssue::WriterOpen);
        assert_eq!(f.count("benchmark_runs"), 0);
    }
    writer.close();
    let record = discover(&f.root).unwrap().remove(0).finalize().unwrap();
    // Then: explicit finalization preserves the original creation context.
    assert_eq!(record.state(), CaptureState::Imported);
    assert_eq!(record.context(), Some(&context));
    assert_eq!(f.count("benchmark_runs"), 1);
    f.receipt("interrupted-explicit-finalize", &record);
}
pub fn missed_close() {
    // Given: a retained Prepared manifest and a log written with no observer.
    let f = Fixture::new("missed-close");
    let prepared = f.prepare();
    let directory = prepared.retained().directory();
    let mut writer = Writer::start(&directory.join("game.csv"), &f.input);
    writer.create();
    writer.close();
    drop(prepared);
    // When: restart discovers it automatically, then the user explicitly finalizes.
    let mut captures = discover(&f.root).unwrap();
    assert_eq!(captures[0].state(), CaptureState::Incomplete);
    assert_eq!(captures[0].context(), None);
    assert_eq!(f.count("benchmark_runs"), 0);
    let record = captures.remove(0).finalize().unwrap();
    // Then: creation is not backdated; provenance names explicit finalization.
    assert_eq!(record.state(), CaptureState::Imported);
    assert_eq!(record.outcome().cleanup, CleanupOutcome::NotConfigured);
    assert_eq!(record.context().unwrap().observed.execution_gpu, None);
    assert!(
        record
            .context()
            .unwrap()
            .observed
            .observed_at_unix_ms
            .is_some()
    );
    f.receipt("missed-close-explicit-finalize", &record);
}
pub fn two_writers() {
    // Given: two independently held writable handles for the same source inode.
    let f = Fixture::new("two-writers");
    let prepared = f.prepare();
    let directory = prepared.retained().directory();
    let (armed, events) = prepared.arm().unwrap();
    let mut first = Writer::start(&directory.join("game.csv"), &f.input);
    let active = armed.activate(&f.target()).unwrap();
    configured(&events);
    first.create();
    created(&events);
    let mut second = Writer::start(&directory.join("game.csv"), &f.input);
    second.create();
    // When: the first writer closes, while the second remains behind its barrier.
    first.close();
    closed(&events);
    finished(&events, CaptureState::Incomplete);
    let record = active.finish().unwrap();
    // Then: CLOSE_WRITE alone is not accepted as completion.
    assert_eq!(
        record.outcome().error.as_ref().unwrap().issue,
        CaptureIssue::WriterOpen
    );
    assert_eq!(f.count("benchmark_runs"), 0);
    assert!(fs::metadata(directory.join("completed.csv")).is_ok());
    second.close();
    let record = discover(&f.root).unwrap().remove(0).finalize().unwrap();
    assert_eq!(record.state(), CaptureState::Imported);
    f.receipt("two-writers-explicit-finalize", &record);
}
