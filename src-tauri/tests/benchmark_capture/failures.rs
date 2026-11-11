use super::{events::*, fixture::*, writer::Writer};
use std::{fs, os::unix::fs::PermissionsExt};
#[path = "preparation.rs"]
mod preparation;
pub use preparation::{invalid_preparation, observer_ownership, switched_selection};

pub fn foreign_edit() {
    // Given: an owned recording whose log_duration was then changed externally.
    let f = Fixture::new("foreign-edit");
    let prepared = f.prepare();
    let directory = prepared.retained().directory();
    let (armed, events) = prepared.arm().unwrap();
    let mut writer = Writer::start(&directory.join("game.csv"), &f.input);
    let active = armed.activate(&f.target()).unwrap();
    configured(&events);
    writer.create();
    created(&events);
    f.edit(&format!(
        "{} --unrelated",
        f.launch().replace("log_duration=60", "log_duration=180")
    ));
    // When: the file closes after the owned-key conflict.
    writer.close();
    closed(&events);
    finished(&events, CaptureState::Incomplete);
    let record = active.finish().unwrap();
    // Then: no import; foreign duration survives while still-owned keys restore.
    assert_eq!(
        record.outcome().error.as_ref().unwrap().issue,
        CaptureIssue::ForeignEdit
    );
    assert_eq!(record.outcome().cleanup, CleanupOutcome::Conflict);
    assert!(f.launch().contains("log_duration=180"));
    assert!(!f.launch().contains("output_folder"));
    assert!(f.launch().ends_with("--unrelated"));
    assert_eq!(f.count("benchmark_runs"), 0);
    f.receipt("foreign-edit", &record);
}
pub fn changed_authority() {
    // Given: private output authority, including an explicitly denied mode.
    let f = Fixture::new("changed-authority");
    fs::set_permissions(&f.root, fs::Permissions::from_mode(0o500)).unwrap();
    assert_eq!(
        PreparedCapture::prepare(f.options(), f.target())
            .err()
            .unwrap()
            .issue,
        CaptureIssue::UnsafePath
    );
    fs::set_permissions(&f.root, fs::Permissions::from_mode(0o700)).unwrap();
    let before = fs::read(f.selected()).unwrap();
    let prepared = f.prepare();
    let directory = prepared.retained().directory();
    let (armed, _events) = prepared.arm().unwrap();
    // When: the prepared output directory is displaced before Save.
    fs::rename(&directory, f.root.join("displaced-output")).unwrap();
    assert!(armed.activate(&f.target()).is_err());
    assert_eq!(fs::read(f.selected()).unwrap(), before);
    assert_eq!(f.count("benchmark_runs"), 0);
    println!("T14_REJECT denied-root changed-output-root launch=unchanged SQL=0");
    // An independent target change after CREATE cannot paint/import another game.
    let prepared = f.prepare();
    let directory = prepared.retained().directory();
    let (armed, events) = prepared.arm().unwrap();
    let mut writer = Writer::start(&directory.join("game.csv"), &f.input);
    let active = armed.activate(&f.target()).unwrap();
    configured(&events);
    writer.create();
    created(&events);
    let configured = fs::read(f.selected()).unwrap();
    let game = f.steam.join("steamapps/common/Game42");
    fs::rename(&game, f.steam.join("displaced-game")).unwrap();
    writer.close();
    closed(&events);
    finished(&events, CaptureState::Incomplete);
    let record = active.finish().unwrap();
    assert_eq!(
        record.outcome().error.as_ref().unwrap().issue,
        CaptureIssue::ChangedIdentity
    );
    assert!(matches!(
        record.outcome().cleanup,
        CleanupOutcome::Failed(_)
    ));
    assert_eq!(fs::read(f.selected()).unwrap(), configured);
    assert_eq!(f.count("benchmark_runs"), 0);
    f.receipt("changed-game-no-overwrite", &record);
}
pub fn import_errors() {
    for sql_failure in [false, true] {
        // Given: a real child log and either bad format or an aborting transaction.
        let f = Fixture::new(if sql_failure {
            "sql-failure"
        } else {
            "malformed-log"
        });
        if sql_failure {
            rusqlite::Connection::open(&f.database).unwrap().execute_batch(
                "CREATE TRIGGER refuse_capture BEFORE INSERT ON benchmark_captures BEGIN SELECT RAISE(ABORT,'fixture refusal'); END;").unwrap();
        } else {
            fs::write(&f.input, b"not a MangoHUD time series\0\n").unwrap();
        }
        let prepared = f.prepare();
        let directory = prepared.retained().directory();
        let (armed, events) = prepared.arm().unwrap();
        let mut writer = Writer::start(&directory.join("game.csv"), &f.input);
        let active = armed.activate(&f.target()).unwrap();
        configured(&events);
        writer.create();
        created(&events);
        // When: a completion event reaches validation/transaction.
        writer.close();
        closed(&events);
        finished(&events, CaptureState::Incomplete);
        let record = active.finish().unwrap();
        // Then: exact typed failure, zero partial rows, restored owned keys.
        assert_eq!(
            record.outcome().error.as_ref().unwrap().issue,
            if sql_failure {
                CaptureIssue::Storage
            } else {
                CaptureIssue::InvalidLog
            }
        );
        for table in [
            "benchmark_captures",
            "benchmark_runs",
            "benchmark_contexts",
            "benchmark_samples",
        ] {
            assert_eq!(f.count(table), 0);
        }
        assert_eq!(record.outcome().cleanup, CleanupOutcome::Restored);
        assert!(!f.launch().contains("output_folder"));
        f.receipt("import-error", &record);
    }
}
