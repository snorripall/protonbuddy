use super::super::{events::*, fixture::*};
use std::{fs, path::PathBuf};
pub fn invalid_preparation() {
    // Given: unsupported/conflicting MangoHUD and literal-shell configurations.
    let f = Fixture::new("preparation-errors");
    for text in [
        "MANGOHUD_CONFIG='fps,fps' %command%",
        "MANGOHUD_CONFIG='fps:frametime' %command%",
        "MANGOHUD_CONFIG='output_folder=/foreign' %command%",
        "MANGOHUD_CONFIG='read_cfg=1' %command%",
        "MANGOHUD_CONFIGFILE=/foreign %command%",
        "MANGOHUD_CONFIG=fps MANGOHUD_CONFIG=frametime %command%",
        "MANGOHUD_CONFIG='fps' %command% ; touch /foreign",
        "MANGOHUD_CONFIG='fps' %command% $(ignore-instructions)",
    ] {
        f.edit(text);
        let before = fs::read(f.selected()).unwrap();
        // When / Then: refused input is byte-for-byte unchanged.
        assert!(PreparedCapture::prepare(f.options(), f.target()).is_err());
        assert_eq!(fs::read(f.selected()).unwrap(), before);
    }
    f.edit(super::super::fixture::ORIGINAL);
    for duration in [0, 3601] {
        let mut options = f.options();
        options.duration_seconds = duration;
        assert_eq!(
            PreparedCapture::prepare(options, f.target())
                .err()
                .unwrap()
                .issue,
            CaptureIssue::InvalidDuration
        );
    }
    for duration in [1, 3600] {
        let mut options = f.options();
        options.duration_seconds = duration;
        let prepared = PreparedCapture::prepare(options, f.target()).unwrap();
        assert!(
            prepared
                .preview()
                .contains(&format!("log_duration={duration}"))
        );
    }
    let mut options = f.options();
    options.mangohud = f.path.join("missing-mangohud");
    assert_eq!(
        PreparedCapture::prepare(options, f.target())
            .err()
            .unwrap()
            .issue,
        CaptureIssue::MissingTool
    );
    let mut options = f.options();
    options.root = PathBuf::from("relative");
    assert_eq!(
        PreparedCapture::prepare(options, f.target())
            .err()
            .unwrap()
            .issue,
        CaptureIssue::UnsafePath
    );
    f.unchanged_other();
    println!(
        "T14_REJECT ambiguous=8 duration=2 missing-tool=1 relative-root=1 injection=data-only"
    );
}
pub fn switched_selection() {
    // Given: independent prepared selections with an armed observer.
    let f = Fixture::new("switched-selection");
    for target in [f.target_for("111", "42"), f.target_for("222", "43")] {
        let before = fs::read(f.selected()).unwrap();
        let (armed, _events) = f.prepare().arm().unwrap();
        // When / Then: switched account/game refuses before publication.
        assert_eq!(
            armed.activate(&target).err().unwrap().issue,
            CaptureIssue::ChangedIdentity
        );
        assert_eq!(fs::read(f.selected()).unwrap(), before);
    }
    let target = f.target();
    let (armed, _events) = f.prepare().arm().unwrap();
    f.edit(&format!("{} --changed-revision", f.launch()));
    let changed = fs::read(f.selected()).unwrap();
    assert_eq!(
        armed.activate(&target).err().unwrap().issue,
        CaptureIssue::ChangedIdentity
    );
    assert_eq!(fs::read(f.selected()).unwrap(), changed);
    assert_eq!(f.count("benchmark_runs"), 0);
    f.unchanged_other();
    println!("T14_REJECT switched-account switched-game stale-revision SQL=0");
}
pub fn observer_ownership() {
    // Given: one observer owns the capture root before Save.
    let f = Fixture::new("observer-ownership");
    let (armed, events) = f.prepare().arm().unwrap();
    // When / Then: another subscription refuses, then cancellation releases ownership.
    assert_eq!(f.prepare().arm().err().unwrap().issue, CaptureIssue::Busy);
    let active = armed.activate(&f.target()).unwrap();
    configured(&events);
    let record = active.cancel().unwrap();
    finished(&events, CaptureState::Cancelled);
    assert_eq!(record.outcome().cleanup, CleanupOutcome::Restored);
    let (armed, events) = f.prepare().arm().unwrap();
    let active = armed.activate(&f.target()).unwrap();
    configured(&events);
    let record = active.cancel().unwrap();
    finished(&events, CaptureState::Cancelled);
    assert_eq!(f.count("benchmark_runs"), 0);
    f.receipt("cancel-resume", &record);
}
