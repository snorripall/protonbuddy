use super::*;
use launch_options::{LaunchEdit, read_launch};
use protonbuddy_lib::params::launch_options::AssignmentEdit;

#[test]
fn explicit_capture_edits_publish_only_selected_field_and_preserve_mode() {
    // Given a fresh installation/account revision with literal wrappers and arguments.
    let original = regression();
    let fixture = Fixture::new(Some(&original));
    let context = explicit_context(&fixture);
    let account = context
        .accounts
        .iter()
        .find(|id| id.user_id == "222")
        .unwrap();
    fs::set_permissions(fixture.path("222"), fs::Permissions::from_mode(0o640)).unwrap();
    let revision = read_launch(&context, APP, Some(account)).unwrap();
    let other = fs::read(fixture.path("111")).unwrap();
    let other_identity = fs::metadata(fixture.path("111")).unwrap().ino();
    let selected = revision.selected();
    let locks = fixture.lock(selected);
    let session = ConfigSession::open(selected).unwrap();
    let edits = [
        AssignmentEdit {
            key: "FOO",
            value: Some("explicit change"),
        },
        AssignmentEdit {
            key: "MANGOHUD_CONFIG",
            value: Some("output_folder=/private/capture,permit_upload=0,upload_logs=0"),
        },
    ];
    // When explicit user/capture assignments are staged and published.
    let LaunchEdit::Prepared(prepared) = session
        .stage_launch(
            &revision,
            &edits,
            &Sha256Digest::of_bytes(b"explicit"),
            0,
            &locks,
        )
        .unwrap()
    else {
        panic!("changed assignments were not prepared");
    };
    let receipt = prepared.publish(&locks).unwrap();
    assert_eq!(receipt.status, PublicationStatus::Verified);
    session
        .remove_transient(&prepared.displaced(&receipt).unwrap(), &locks)
        .unwrap();
    // Then all unrelated VDF bytes and the other account's inode survive exactly.
    let expected = format!(
        "MANGOHUD_CONFIG='output_folder=/private/capture,permit_upload=0,upload_logs=0' {}",
        original.replace("FOO=\"a b\"", "FOO='explicit change'")
    );
    assert_eq!(
        fs::read(fixture.path("222")).unwrap(),
        config(Some(&expected))
    );
    assert_eq!(
        fs::metadata(fixture.path("222")).unwrap().mode() & 0o777,
        0o640
    );
    assert_eq!(fs::read(fixture.path("111")).unwrap(), other);
    assert_eq!(
        fs::metadata(fixture.path("111")).unwrap().ino(),
        other_identity
    );
    assert_eq!(
        owned_rule(&expected, &loader("dinput8")).unwrap(),
        Some(WineLoadOrder::NativeThenBuiltin)
    );
    fixture.no_transients();
}

#[test]
fn no_edit_preserves_unsupported_raw_text_without_creating_staging() {
    // Given readable launch text outside the supported rewrite grammar.
    let fixture = Fixture::new(Some("if %command% && never-executed"));
    let context = explicit_context(&fixture);
    let account = context
        .accounts
        .iter()
        .find(|id| id.user_id == "222")
        .unwrap();
    let revision = read_launch(&context, APP, Some(account)).unwrap();
    let before = fs::read(fixture.path("222")).unwrap();
    let inode = fs::metadata(fixture.path("222")).unwrap().ino();
    let locks = fixture.lock(revision.selected());
    let session = ConfigSession::open(revision.selected()).unwrap();
    // When no assignments are edited, then there is no publication or reconstruction.
    assert!(matches!(
        session
            .stage_launch(
                &revision,
                &[],
                &Sha256Digest::of_bytes(b"no-edit"),
                0,
                &locks
            )
            .unwrap(),
        LaunchEdit::Unchanged
    ));
    assert_eq!(fs::read(fixture.path("222")).unwrap(), before);
    assert_eq!(fs::metadata(fixture.path("222")).unwrap().ino(), inode);
    fixture.no_transients();
}

#[test]
fn absent_and_empty_fields_accept_explicit_assignment_initialization() {
    for original in [None, Some("")] {
        // Given an absent or empty launch field in the explicitly selected account.
        let fixture = Fixture::new(original);
        let context = explicit_context(&fixture);
        let account = context
            .accounts
            .iter()
            .find(|id| id.user_id == "222")
            .unwrap();
        let revision = read_launch(&context, APP, Some(account)).unwrap();
        let locks = fixture.lock(revision.selected());
        let session = ConfigSession::open(revision.selected()).unwrap();
        // When the user adds one capture assignment, then exactly that field is initialized.
        let LaunchEdit::Prepared(prepared) = session
            .stage_launch(
                &revision,
                &[AssignmentEdit {
                    key: "MANGOHUD_CONFIG",
                    value: Some("permit_upload=0"),
                }],
                &Sha256Digest::of_bytes(b"initialize"),
                0,
                &locks,
            )
            .unwrap()
        else {
            panic!("initialization must prepare");
        };
        let receipt = prepared.publish(&locks).unwrap();
        session
            .remove_transient(&prepared.displaced(&receipt).unwrap(), &locks)
            .unwrap();
        let fresh = read_launch(&context, APP, Some(account)).unwrap();
        assert_eq!(fresh.text(), "MANGOHUD_CONFIG='permit_upload=0' %command%");
        fixture.no_transients();
    }
}

#[test]
fn explicit_publication_refuses_a_post_staging_external_edit() {
    // Given an explicit edit staged from fresh selected-account bytes.
    let fixture = Fixture::new(Some("%command%"));
    let context = explicit_context(&fixture);
    let account = context
        .accounts
        .iter()
        .find(|id| id.user_id == "222")
        .unwrap();
    let revision = read_launch(&context, APP, Some(account)).unwrap();
    let locks = fixture.lock(revision.selected());
    let session = ConfigSession::open(revision.selected()).unwrap();
    let LaunchEdit::Prepared(prepared) = session
        .stage_launch(
            &revision,
            &[AssignmentEdit {
                key: "FOO",
                value: Some("new"),
            }],
            &Sha256Digest::of_bytes(b"explicit-race"),
            0,
            &locks,
        )
        .unwrap()
    else {
        panic!("edit must prepare");
    };
    let foreign = config(Some("FOO=foreign %command% --later"));
    fixture.write("222", &foreign);
    // When publication rereads the live entry, then it refuses without overwriting it.
    assert!(matches!(
        prepared.publish(&locks),
        Err(LaunchError::Safety(UpscalingError::Conflict))
    ));
    assert_eq!(fs::read(fixture.path("222")).unwrap(), foreign);
    session
        .remove_transient(prepared.transient(), &locks)
        .unwrap();
    fixture.no_transients();
}
