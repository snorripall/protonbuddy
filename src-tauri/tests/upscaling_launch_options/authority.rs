use super::*;
use launch_options::{LaunchEdit, read_launch};
use protonbuddy_lib::params::launch_options::AssignmentEdit;

#[test]
fn explicit_reads_refuse_ambiguous_missing_and_foreign_accounts() {
    // Given two real fixture accounts and a separately identified installation.
    let fixture = Fixture::new(Some("%command%"));
    let context = explicit_context(&fixture);
    let other = Fixture::new(Some("%command%"));
    let other_context = explicit_context(&other);
    let foreign = other_context
        .accounts
        .iter()
        .find(|id| id.user_id == "222")
        .unwrap();
    let before = fs::read(fixture.path("222")).unwrap();
    // When account authority is absent, foreign or missing, then no config changes.
    assert!(matches!(
        read_launch(&context, APP, None),
        Err(LaunchError::NeedsConfiguration(
            ConfigurationReason::AccountSelection
        ))
    ));
    assert!(matches!(
        read_launch(&context, APP, Some(foreign)),
        Err(LaunchError::Safety(UpscalingError::StalePlan))
    ));
    let account = context
        .accounts
        .iter()
        .find(|id| id.user_id == "222")
        .unwrap();
    fs::remove_file(fixture.path("222")).unwrap();
    assert!(read_launch(&context, APP, Some(account)).is_err());
    fixture.write("222", &before);
    assert_eq!(fs::read(fixture.path("222")).unwrap(), before);
    fixture.no_transients();
}

#[test]
fn explicit_revision_refuses_same_inode_changes_and_same_byte_foreign_inodes() {
    for replace_inode in [false, true] {
        // Given a revision whose inode is pinned to prevent filesystem reuse.
        let fixture = Fixture::new(Some("%command%"));
        let context = explicit_context(&fixture);
        let account = context
            .accounts
            .iter()
            .find(|id| id.user_id == "222")
            .unwrap();
        let revision = read_launch(&context, APP, Some(account)).unwrap();
        let held = fs::File::open(fixture.path("222")).unwrap();
        let locks = fixture.lock(revision.selected());
        let session = ConfigSession::open(revision.selected()).unwrap();
        let foreign = if replace_inode {
            let bytes = fs::read(fixture.path("222")).unwrap();
            let replacement = fixture.path("222").with_extension("foreign");
            fs::write(&replacement, &bytes).unwrap();
            fs::rename(replacement, fixture.path("222")).unwrap();
            assert_ne!(
                held.metadata().unwrap().ino(),
                fs::metadata(fixture.path("222")).unwrap().ino()
            );
            bytes
        } else {
            let bytes = String::from_utf8(config(Some("%command%")))
                .unwrap()
                .replace("\"Playtime\"\t\"3600\"", "\"Playtime\"\t\"3601\"")
                .into_bytes();
            fixture.write("222", &bytes);
            assert_eq!(
                held.metadata().unwrap().ino(),
                fs::metadata(fixture.path("222")).unwrap().ino()
            );
            bytes
        };
        // When even an unchanged launch field is published from stale authority.
        assert!(matches!(
            session.stage_launch(
                &revision,
                &[AssignmentEdit {
                    key: "FOO",
                    value: Some("new")
                }],
                &Sha256Digest::of_bytes(b"stale-revision"),
                0,
                &locks
            ),
            Err(LaunchError::Safety(UpscalingError::StalePlan))
        ));
        assert_eq!(fs::read(fixture.path("222")).unwrap(), foreign);
        fixture.no_transients();
    }
}

#[test]
fn explicit_session_cannot_publish_another_account_revision() {
    let fixture = Fixture::new(Some("%command%"));
    let context = explicit_context(&fixture);
    let account = context
        .accounts
        .iter()
        .find(|id| id.user_id == "222")
        .unwrap();
    let revision = read_launch(&context, APP, Some(account)).unwrap();
    let other = select_config(&fixture.steam, APP, Some("111")).unwrap();
    let locks = fixture.lock(&other);
    let session = ConfigSession::open(&other).unwrap();
    let before = fs::read(fixture.path("111")).unwrap();
    assert!(matches!(
        session.stage_launch(
            &revision,
            &[],
            &Sha256Digest::of_bytes(b"foreign-account"),
            0,
            &locks
        ),
        Err(LaunchError::Safety(UpscalingError::StalePlan))
    ));
    assert_eq!(fs::read(fixture.path("111")).unwrap(), before);
    fixture.no_transients();
}

#[test]
fn accepted_lexer_controls_and_unicode_boundaries_cannot_gain_write_authority() {
    for text in [
        "if %command%",
        "! %command%",
        "FOO=$(never) %command%",
        "NOTE=1\u{a0}DXVK_ASYNC=1 %command%",
        "DXVK_ASYNC=0\u{a0}%command%",
    ] {
        let fixture = Fixture::new(Some(text));
        let context = explicit_context(&fixture);
        let account = context
            .accounts
            .iter()
            .find(|id| id.user_id == "222")
            .unwrap();
        let revision = read_launch(&context, APP, Some(account)).unwrap();
        let locks = fixture.lock(revision.selected());
        let session = ConfigSession::open(revision.selected()).unwrap();
        let before = fs::read(fixture.path("222")).unwrap();
        let edits = [AssignmentEdit {
            key: "FOO",
            value: Some("new"),
        }];
        let result = session.stage_launch(
            &revision,
            &edits,
            &Sha256Digest::of_bytes(b"grammar"),
            0,
            &locks,
        );
        if text.starts_with("NOTE=1") {
            // The Unicode blank is data inside NOTE, not another assignment.
            let LaunchEdit::Prepared(prepared) = result.unwrap() else {
                panic!("literal data is editable");
            };
            session
                .remove_transient(prepared.transient(), &locks)
                .unwrap();
        } else {
            assert!(matches!(
                result,
                Err(LaunchError::NeedsConfiguration(
                    ConfigurationReason::LaunchGrammar
                ))
            ));
        }
        assert_eq!(fs::read(fixture.path("222")).unwrap(), before);
        fixture.no_transients();
    }
}
