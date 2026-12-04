#[path = "../src/upscaling/paths.rs"]
mod paths;

use paths::{AnchoredRoot, LockSet, PublicationBoundary, PublicationStatus};
use protonbuddy_lib::upscaling::types::{
    self, AbsolutePathBytes, EntrySnapshot, RelativePathBytes, Sha256Digest, UpscalingError,
};
use rustix::fs::{self as linux, Mode, RenameFlags, XattrFlags};
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;
use tempfile::TempDir;

struct Fixture {
    temporary: Option<TempDir>,
    game: PathBuf,
    locks: PathBuf,
    outside: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temporary = tempfile::Builder::new()
            .prefix("protonbuddy-task-5-")
            .tempdir()
            .unwrap();
        let game = temporary.path().join("game");
        let locks = temporary.path().join("locks");
        let outside = temporary.path().join("outside");
        for path in [&game, &locks, &outside] {
            fs::create_dir(path).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        Self {
            temporary: Some(temporary),
            game,
            locks,
            outside,
        }
    }

    fn anchor(&self) -> AnchoredRoot {
        AnchoredRoot::open(12345, &self.game).unwrap()
    }
    fn lock(&self, anchor: &AnchoredRoot) -> LockSet {
        LockSet::try_acquire(&self.locks, anchor.identity(), &[]).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(temporary) = self.temporary.take() {
            let path = temporary.path().to_path_buf();
            temporary.close().unwrap();
            assert!(!path.exists());
            println!("TASK5_CLEANUP {{\"fixture_removed\":true}}");
        }
    }
}

fn relative(bytes: &[u8]) -> RelativePathBytes {
    RelativePathBytes::try_from(bytes.to_vec()).unwrap()
}
fn absolute_path(path: &Path) -> AbsolutePathBytes {
    AbsolutePathBytes::try_from(path.as_os_str().as_bytes().to_vec()).unwrap()
}
fn operation() -> Sha256Digest {
    Sha256Digest::of_bytes(b"task-five-operation")
}
fn regular(bytes: &[u8], mode: u32) -> EntrySnapshot {
    EntrySnapshot::RegularFile {
        object: Sha256Digest::of_bytes(bytes),
        mode,
    }
}

fn publish_at(
    entry: &paths::AnchoredEntry<'_>,
    stage: &paths::StagedEntry,
    locks: &LockSet,
    boundary: PublicationBoundary,
    change: impl FnOnce(),
) -> Result<paths::PublicationReceipt, UpscalingError> {
    // Subscribe to both exact boundary and resume events before publication.
    let (reached_tx, reached_rx) = mpsc::sync_channel(0);
    let (resume_tx, resume_rx) = mpsc::sync_channel(0);
    std::thread::scope(|scope| {
        let publication = scope.spawn(move || {
            entry.publish_observed(stage, locks, |event| {
                if event == boundary {
                    reached_tx.send(()).unwrap();
                    resume_rx.recv_timeout(Duration::from_secs(10)).unwrap();
                }
            })
        });
        reached_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        change();
        resume_tx.send(()).unwrap();
        publication.join().unwrap()
    })
}

#[test]
fn foreign_entry_arriving_after_absence_preflight_survives() {
    // Given a previously absent target and an independently staged replacement.
    let fixture = Fixture::new();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let target = fixture.game.join("nvngx_dlss.dll");
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    assert_eq!(entry.before().snapshot, EntrySnapshot::Absent);
    let stage = entry
        .stage(
            &operation(),
            0,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();

    // When a foreign entry arrives at the exact validation-to-rename boundary.
    let result = publish_at(
        &entry,
        &stage,
        &locks,
        PublicationBoundary::BeforeRename,
        || {
            fs::write(&target, b"foreign").unwrap();
        },
    );

    // Then NOREPLACE refuses and both foreign and staged bytes survive.
    assert!(matches!(result, Err(UpscalingError::Conflict)));
    assert_eq!(fs::read(&target).unwrap(), b"foreign");
    assert_eq!(
        fs::read(Path::new(std::ffi::OsStr::from_bytes(
            stage.path().as_bytes()
        )))
        .unwrap(),
        b"candidate"
    );
}

#[test]
fn exchange_retains_original_bytes_and_exact_mode() {
    // Given an existing single-link regular file.
    let fixture = Fixture::new();
    fs::write(fixture.game.join("NVNGX_DLSS.DLL"), b"original").unwrap();
    fs::set_permissions(
        fixture.game.join("NVNGX_DLSS.DLL"),
        fs::Permissions::from_mode(0o640),
    )
    .unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"NVNGX_DLSS.DLL")).unwrap();
    let stage = entry
        .stage(&operation(), 1, &regular(b"new", 0o640), b"new", &locks)
        .unwrap();

    // When the existing namespace entry is exchanged.
    let receipt = entry.publish(&stage, &locks).unwrap();

    // Then the new inode is live, the original remains displaced, and mode survives.
    assert_eq!(receipt.status, PublicationStatus::Verified);
    assert_eq!(receipt.published_identity.as_ref(), Some(stage.identity()));
    assert_eq!(receipt.displaced_identity, entry.authority().entry);
    assert_eq!(
        fs::read(fixture.game.join("NVNGX_DLSS.DLL")).unwrap(),
        b"new"
    );
    assert_eq!(
        fs::metadata(fixture.game.join("NVNGX_DLSS.DLL"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o640
    );
    assert_eq!(
        fs::read(Path::new(std::ffi::OsStr::from_bytes(
            receipt.staging_path.as_bytes()
        )))
        .unwrap(),
        b"original"
    );
}

#[test]
fn absent_entry_publication_uses_noreplace_and_keeps_exact_name() {
    // Given a target which was absent.
    let fixture = Fixture::new();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"dxgi.dll")).unwrap();
    let stage = entry
        .stage(&operation(), 2, &regular(b"proxy", 0o644), b"proxy", &locks)
        .unwrap();
    // When the candidate is published.
    let receipt = entry.publish(&stage, &locks).unwrap();
    // Then there is no displaced entry and the candidate has the recorded identity.
    assert_eq!(receipt.status, PublicationStatus::Verified);
    assert_eq!(receipt.displaced_identity, None);
    assert_eq!(fs::read(fixture.game.join("dxgi.dll")).unwrap(), b"proxy");
}

#[test]
fn foreign_replacement_between_validation_and_exchange_is_retained() {
    // Given an original and a prepared candidate.
    let fixture = Fixture::new();
    let target = fixture.game.join("nvngx_dlss.dll");
    fs::write(&target, b"original").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    let stage = entry
        .stage(
            &operation(),
            3,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    // When a writer replaces the target inode after validation.
    let receipt = publish_at(
        &entry,
        &stage,
        &locks,
        PublicationBoundary::BeforeRename,
        || {
            fs::write(fixture.game.join("incoming"), b"foreign").unwrap();
            fs::rename(fixture.game.join("incoming"), &target).unwrap();
        },
    )
    .unwrap();
    // Then the actual foreign bytes are retained, never overwritten by stale rollback.
    assert_eq!(receipt.status, PublicationStatus::ConflictRetained);
    assert_ne!(receipt.displaced_identity, entry.authority().entry);
    assert_eq!(
        fs::read(Path::new(std::ffi::OsStr::from_bytes(
            receipt.staging_path.as_bytes()
        )))
        .unwrap(),
        b"foreign"
    );
    assert_eq!(fs::read(&target).unwrap(), b"candidate");
    assert!(entry.discard_stage(&stage, &locks).is_err());
}

#[test]
fn writer_replacement_after_exchange_is_not_reported_as_success() {
    // Given a prepared replacement for an original.
    let fixture = Fixture::new();
    let target = fixture.game.join("nvngx_dlss.dll");
    fs::write(&target, b"original").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    let stage = entry
        .stage(
            &operation(),
            4,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    // When a writer changes the live candidate immediately after exchange.
    let receipt = publish_at(
        &entry,
        &stage,
        &locks,
        PublicationBoundary::AfterRename,
        || {
            fs::write(&target, b"foreign-after").unwrap();
        },
    )
    .unwrap();
    // Then publication cannot claim success and all foreign bytes survive.
    assert_eq!(receipt.status, PublicationStatus::ConflictRetained);
    assert_eq!(fs::read(&target).unwrap(), b"foreign-after");
    assert_eq!(
        fs::read(Path::new(std::ffi::OsStr::from_bytes(
            receipt.staging_path.as_bytes()
        )))
        .unwrap(),
        b"original"
    );
}

#[test]
fn whole_root_symlink_accepts_an_installation_on_another_disk_path() {
    // Given a legitimate whole-root Steam link.
    let fixture = Fixture::new();
    let linked = fixture.outside.join("Steam-game");
    symlink(&fixture.game, &linked).unwrap();
    fs::write(fixture.game.join("nvngx_dlss.dll"), b"original").unwrap();
    let anchor = AnchoredRoot::open(12345, &linked).unwrap();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    let stage = entry
        .stage(
            &operation(),
            5,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    // When publication is rooted at the resolved descriptor.
    let receipt = entry.publish(&stage, &locks).unwrap();
    // Then the real installation is managed and the root link itself survives.
    assert_eq!(receipt.status, PublicationStatus::Verified);
    assert_eq!(fs::read_link(&linked).unwrap(), fixture.game);
    assert_eq!(
        anchor.identity().resolved_root,
        absolute_path(&fixture.game)
    );
}

#[test]
fn internal_link_entry_is_replaced_without_writing_the_referent() {
    // Given an internal DLL link with raw non-UTF-8 referent name.
    let fixture = Fixture::new();
    let referent = std::ffi::OsString::from_vec(b"original-\xff.dll".to_vec());
    fs::write(fixture.game.join(&referent), b"referent").unwrap();
    fs::set_permissions(
        fixture.game.join(&referent),
        fs::Permissions::from_mode(0o640),
    )
    .unwrap();
    symlink(&referent, fixture.game.join("nvngx_dlss.dll")).unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    let before = entry.before().clone();
    let stage = entry
        .stage(
            &operation(),
            6,
            &regular(b"candidate", 0o640),
            b"candidate",
            &locks,
        )
        .unwrap();
    // When the link entry is exchanged for a regular candidate.
    let receipt = entry.publish(&stage, &locks).unwrap();
    // Then raw link bytes and referent bytes/identity remain intact.
    assert_eq!(receipt.status, PublicationStatus::Verified);
    assert_eq!(fs::read(fixture.game.join(&referent)).unwrap(), b"referent");
    assert_eq!(
        fs::read_link(Path::new(std::ffi::OsStr::from_bytes(
            receipt.staging_path.as_bytes()
        )))
        .unwrap()
        .as_os_str()
        .as_bytes(),
        referent.as_bytes()
    );
    assert!(
        matches!(before.snapshot, EntrySnapshot::Symlink { ref raw_link_text, .. } if raw_link_text == referent.as_bytes())
    );
    assert!(
        !fs::symlink_metadata(fixture.game.join("nvngx_dlss.dll"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn internal_link_restore_requires_the_original_referent_digest_and_identity() {
    // Given an internal link snapshot and a replaced link entry.
    let fixture = Fixture::new();
    fs::create_dir(fixture.game.join("bin")).unwrap();
    fs::write(fixture.game.join("original.dll"), b"referent").unwrap();
    symlink("../original.dll", fixture.game.join("bin/nvngx_dlss.dll")).unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let original = anchor
        .preflight(&relative(b"bin/nvngx_dlss.dll"))
        .unwrap()
        .before()
        .clone();
    fs::remove_file(fixture.game.join("bin/nvngx_dlss.dll")).unwrap();
    fs::write(fixture.game.join("bin/nvngx_dlss.dll"), b"managed").unwrap();
    let entry = anchor.preflight(&relative(b"bin/nvngx_dlss.dll")).unwrap();
    let stage = entry
        .stage(&operation(), 7, &original.snapshot, &original.bytes, &locks)
        .unwrap();
    // When the retained link representation is restored.
    let receipt = entry.publish(&stage, &locks).unwrap();
    // Then restoration is a link-entry exchange, not a referent write.
    assert_eq!(receipt.status, PublicationStatus::Verified);
    assert_eq!(
        fs::read_link(fixture.game.join("bin/nvngx_dlss.dll")).unwrap(),
        Path::new("../original.dll")
    );
    assert_eq!(
        fs::read(fixture.game.join("original.dll")).unwrap(),
        b"referent"
    );
}

#[test]
fn canceled_missing_referent_components_refuse_authority() {
    // Given raw links whose canceled directory does not exist.
    let mut accepted = Vec::new();
    for form in ["relative", "absolute", "chained"] {
        let fixture = Fixture::new();
        fs::write(fixture.game.join("original.dll"), b"inside").unwrap();
        fs::create_dir(fixture.game.join("bin")).unwrap();
        let text = match form {
            "relative" => PathBuf::from("hop/../original.dll"),
            "absolute" => fixture.game.join("hop/../original.dll"),
            "chained" => PathBuf::from("bin/../hop/../original.dll"),
            _ => unreachable!(),
        };
        let target = fixture.game.join("nvngx_dlss.dll");
        symlink(&text, &target).unwrap();
        assert_eq!(
            fs::read(&target).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
        let anchor = fixture.anchor();
        // When preflight attempts to bind the raw link's referent.
        let result = anchor.preflight(&relative(b"nvngx_dlss.dll"));
        let rejected = result.is_err();
        println!(
            "S10_LINK {}",
            serde_json::json!({"case":"missing","form":form,"raw":text.as_os_str().as_bytes(),
                "kernel_dangling":true,"rejected":rejected,
                "inside_sha256":Sha256Digest::of_bytes(&fs::read(fixture.game.join("original.dll")).unwrap())})
        );
        if !rejected {
            accepted.push(form);
        }
        // Then no DLL entry or internal referent was changed.
        assert_eq!(fs::read_link(&target).unwrap(), text);
        assert_eq!(
            fs::read(fixture.game.join("original.dll")).unwrap(),
            b"inside"
        );
    }
    assert!(
        accepted.is_empty(),
        "accepted dangling canceled components: {accepted:?}"
    );
}

#[test]
fn canceled_external_referent_components_refuse_authority() {
    // Given a canceled symlink directory whose kernel meaning escapes the game.
    let mut accepted = Vec::new();
    for form in ["relative", "absolute", "chained"] {
        let fixture = Fixture::new();
        fs::write(fixture.game.join("original.dll"), b"inside").unwrap();
        fs::write(fixture.outside.join("original.dll"), b"outside").unwrap();
        fs::create_dir(fixture.outside.join("dir")).unwrap();
        fs::create_dir(fixture.game.join("bin")).unwrap();
        symlink(fixture.outside.join("dir"), fixture.game.join("hop")).unwrap();
        let text = match form {
            "relative" => PathBuf::from("hop/../original.dll"),
            "absolute" => fixture.game.join("hop/../original.dll"),
            "chained" => PathBuf::from("bin/../hop/../original.dll"),
            _ => unreachable!(),
        };
        let target = fixture.game.join("nvngx_dlss.dll");
        symlink(&text, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"outside");
        let anchor = fixture.anchor();
        // When authority is requested for that raw link.
        let result = anchor.preflight(&relative(b"nvngx_dlss.dll"));
        let rejected = result.is_err();
        println!(
            "S10_LINK {}",
            serde_json::json!({"case":"external","form":form,"raw":text.as_os_str().as_bytes(),
                "kernel_external":true,"rejected":rejected,
                "outside_sha256":Sha256Digest::of_bytes(&fs::read(fixture.outside.join("original.dll")).unwrap())})
        );
        if !rejected {
            accepted.push(form);
        }
        // Then the link and both byte sentinels remain untouched.
        assert_eq!(fs::read_link(&target).unwrap(), text);
        assert_eq!(
            fs::read(fixture.game.join("original.dll")).unwrap(),
            b"inside"
        );
        assert_eq!(
            fs::read(fixture.outside.join("original.dll")).unwrap(),
            b"outside"
        );
    }
    assert!(
        accepted.is_empty(),
        "accepted external canceled components: {accepted:?}"
    );
}

#[test]
fn existing_canceled_parent_links_preserve_raw_bytes_and_referent_on_restore() {
    // Given existing directories and a non-UTF-8 internal referent.
    for form in ["relative", "absolute", "chained"] {
        let fixture = Fixture::new();
        fs::create_dir_all(fixture.game.join("bin/deep")).unwrap();
        let referent = std::ffi::OsString::from_vec(b"original-\xff.dll".to_vec());
        fs::write(fixture.game.join(&referent), b"referent").unwrap();
        let suffix = match form {
            "relative" | "absolute" => b"bin/../original-\xff.dll".as_slice(),
            "chained" => b"bin/deep/../../original-\xff.dll".as_slice(),
            _ => unreachable!(),
        };
        let text = PathBuf::from(std::ffi::OsString::from_vec(suffix.to_vec()));
        let text = if form == "absolute" {
            fixture.game.join(text)
        } else {
            text
        };
        let target = fixture.game.join("nvngx_dlss.dll");
        symlink(&text, &target).unwrap();
        let anchor = fixture.anchor();
        let locks = fixture.lock(&anchor);
        let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
        let original = entry.before().clone();
        let referent_before = anchor
            .preflight(&relative(referent.as_bytes()))
            .unwrap()
            .before()
            .clone();
        let stage = entry
            .stage(
                &operation(),
                30,
                &regular(b"managed", 0o644),
                b"managed",
                &locks,
            )
            .unwrap();
        assert_eq!(
            entry.publish(&stage, &locks).unwrap().status,
            PublicationStatus::Verified
        );
        let managed = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
        let restore = managed
            .stage(
                &operation(),
                31,
                &original.snapshot,
                &original.bytes,
                &locks,
            )
            .unwrap();
        // When the original parent-bearing link is restored through a real exchange.
        let receipt = managed.publish(&restore, &locks).unwrap();
        // Then raw link bytes, kernel bytes and referent identity/hash/mode all survive.
        assert_eq!(receipt.status, PublicationStatus::Verified);
        assert_eq!(fs::read_link(&target).unwrap(), text);
        assert_eq!(fs::read(&target).unwrap(), b"referent");
        let referent_after = anchor
            .preflight(&relative(referent.as_bytes()))
            .unwrap()
            .before()
            .clone();
        assert_eq!(referent_before, referent_after);
        println!(
            "S10_LINK {}",
            serde_json::json!({"case":"legitimate","form":form,"raw":text.as_os_str().as_bytes(),
                "swap_verified":true,"restore_verified":true,"referent_unchanged":true,
                "referent_identity":referent_after.identity,"snapshot":original.snapshot})
        );
    }
}

#[test]
fn canceled_referent_changes_refuse_restoration_staging() {
    // Given a retained legitimate link whose canceled directory becomes unsafe.
    let mut accepted = Vec::new();
    for change in ["missing", "external", "writable"] {
        let fixture = Fixture::new();
        fs::create_dir(fixture.game.join("hop")).unwrap();
        fs::create_dir(fixture.outside.join("dir")).unwrap();
        fs::write(fixture.game.join("original.dll"), b"inside").unwrap();
        fs::write(fixture.outside.join("original.dll"), b"outside").unwrap();
        let target = fixture.game.join("nvngx_dlss.dll");
        symlink("hop/../original.dll", &target).unwrap();
        let anchor = fixture.anchor();
        let locks = fixture.lock(&anchor);
        let original = anchor
            .preflight(&relative(b"nvngx_dlss.dll"))
            .unwrap()
            .before()
            .clone();
        fs::remove_file(&target).unwrap();
        fs::write(&target, b"managed").unwrap();
        let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
        match change {
            "missing" => fs::remove_dir(fixture.game.join("hop")).unwrap(),
            "external" => {
                fs::remove_dir(fixture.game.join("hop")).unwrap();
                symlink(fixture.outside.join("dir"), fixture.game.join("hop")).unwrap();
            }
            "writable" => {
                fs::set_permissions(fixture.game.join("hop"), fs::Permissions::from_mode(0o777))
                    .unwrap()
            }
            _ => unreachable!(),
        }
        // When restoration tries to stage the saved raw representation.
        let result = entry.stage(
            &operation(),
            32,
            &original.snapshot,
            &original.bytes,
            &locks,
        );
        let rejected = result.is_err();
        println!(
            "S10_LINK {}",
            serde_json::json!({"case":"restore_stage","change":change,"rejected":rejected})
        );
        if !rejected {
            accepted.push(change);
        }
        // Then managed live bytes and both referents are preserved.
        assert_eq!(fs::read(&target).unwrap(), b"managed");
        assert_eq!(
            fs::read(fixture.game.join("original.dll")).unwrap(),
            b"inside"
        );
        assert_eq!(
            fs::read(fixture.outside.join("original.dll")).unwrap(),
            b"outside"
        );
    }
    assert!(
        accepted.is_empty(),
        "staged unsafe canceled components: {accepted:?}"
    );
}

#[test]
fn canceled_referent_changes_refuse_prepared_publication() {
    // Given a staged replacement for a previously legitimate link entry.
    let mut accepted = Vec::new();
    for change in ["missing", "external"] {
        let fixture = Fixture::new();
        fs::create_dir(fixture.game.join("hop")).unwrap();
        fs::create_dir(fixture.outside.join("dir")).unwrap();
        fs::write(fixture.game.join("original.dll"), b"inside").unwrap();
        fs::write(fixture.outside.join("original.dll"), b"outside").unwrap();
        let target = fixture.game.join("nvngx_dlss.dll");
        symlink("hop/../original.dll", &target).unwrap();
        let anchor = fixture.anchor();
        let locks = fixture.lock(&anchor);
        let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
        let stage = entry
            .stage(
                &operation(),
                33,
                &regular(b"candidate", 0o644),
                b"candidate",
                &locks,
            )
            .unwrap();
        fs::remove_dir(fixture.game.join("hop")).unwrap();
        if change == "external" {
            symlink(fixture.outside.join("dir"), fixture.game.join("hop")).unwrap();
        }
        // When publication refreshes the entry's saved link authority.
        let result = entry.publish(&stage, &locks);
        let rejected = result.is_err();
        println!(
            "S10_LINK {}",
            serde_json::json!({"case":"prepared_publish","change":change,"rejected":rejected,
            "reported_verified":result.as_ref().is_ok_and(|receipt|receipt.status == PublicationStatus::Verified)})
        );
        if !rejected {
            accepted.push(change);
        } else {
            // Then no exchange occurred and the candidate remains unpublished.
            assert_eq!(
                fs::read_link(&target).unwrap(),
                Path::new("hop/../original.dll")
            );
            assert_eq!(
                fs::read(Path::new(std::ffi::OsStr::from_bytes(
                    stage.path().as_bytes()
                )))
                .unwrap(),
                b"candidate"
            );
        }
        assert_eq!(
            fs::read(fixture.game.join("original.dll")).unwrap(),
            b"inside"
        );
        assert_eq!(
            fs::read(fixture.outside.join("original.dll")).unwrap(),
            b"outside"
        );
    }
    assert!(
        accepted.is_empty(),
        "published with unsafe canceled components: {accepted:?}"
    );
}

#[test]
fn changed_or_broken_link_referents_refuse_staging_before_live_mutation() {
    // Given retained internal-link state whose referent later changes.
    let fixture = Fixture::new();
    fs::write(fixture.game.join("original.dll"), b"referent").unwrap();
    symlink("original.dll", fixture.game.join("nvngx_dlss.dll")).unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let original = anchor
        .preflight(&relative(b"nvngx_dlss.dll"))
        .unwrap()
        .before()
        .clone();
    fs::remove_file(fixture.game.join("nvngx_dlss.dll")).unwrap();
    fs::write(fixture.game.join("nvngx_dlss.dll"), b"managed").unwrap();
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    fs::write(fixture.game.join("original.dll"), b"foreign").unwrap();
    // When restoration staging is requested with stale referent state.
    let result = entry.stage(&operation(), 8, &original.snapshot, &original.bytes, &locks);
    // Then no live entry or referent changes.
    assert!(matches!(result, Err(UpscalingError::Conflict)));
    assert_eq!(
        fs::read(fixture.game.join("nvngx_dlss.dll")).unwrap(),
        b"managed"
    );
    assert_eq!(
        fs::read(fixture.game.join("original.dll")).unwrap(),
        b"foreign"
    );
    fs::remove_file(fixture.game.join("original.dll")).unwrap();
    assert!(
        entry
            .stage(&operation(), 9, &original.snapshot, &original.bytes, &locks)
            .is_err()
    );
}

#[test]
fn unsafe_external_dangling_hardlinked_and_special_entries_are_rejected() {
    // Given unsafe links, a hard-linked DLL, a FIFO and a directory target.
    let fixture = Fixture::new();
    fs::write(fixture.outside.join("external.dll"), b"external").unwrap();
    symlink(
        fixture.outside.join("external.dll"),
        fixture.game.join("external.dll"),
    )
    .unwrap();
    symlink("missing.dll", fixture.game.join("dangling.dll")).unwrap();
    symlink("../outside/external.dll", fixture.game.join("escape.dll")).unwrap();
    fs::write(fixture.game.join("original.dll"), b"original").unwrap();
    fs::hard_link(
        fixture.game.join("original.dll"),
        fixture.game.join("hard.dll"),
    )
    .unwrap();
    linux::mknodat(
        linux::CWD,
        fixture.game.join("fifo.dll"),
        linux::FileType::Fifo,
        Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
    fs::create_dir(fixture.game.join("directory.dll")).unwrap();
    let anchor = fixture.anchor();
    // When each unsafe target is preflighted.
    for name in [
        b"external.dll".as_slice(),
        b"dangling.dll",
        b"escape.dll",
        b"hard.dll",
        b"fifo.dll",
        b"directory.dll",
    ] {
        // Then no unsafe target receives publication authority.
        assert!(anchor.preflight(&relative(name)).is_err(), "{name:?}");
    }
    assert_eq!(
        fs::read(fixture.outside.join("external.dll")).unwrap(),
        b"external"
    );
    assert_eq!(
        fs::read(fixture.game.join("original.dll")).unwrap(),
        b"original"
    );
}

#[test]
fn lossless_non_utf8_names_never_alias_their_display_replacements() {
    // Given two names with identical lossy display strings.
    let fixture = Fixture::new();
    let a = std::ffi::OsString::from_vec(b"nvngx_\xff.dll".to_vec());
    let b = std::ffi::OsString::from_vec(b"nvngx_\xfe.dll".to_vec());
    assert_eq!(a.to_string_lossy(), b.to_string_lossy());
    fs::write(fixture.game.join(&a), b"one").unwrap();
    fs::write(fixture.game.join(&b), b"two").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(a.as_bytes())).unwrap();
    let other = anchor.preflight(&relative(b.as_bytes())).unwrap();
    assert_ne!(entry.authority().entry, other.authority().entry);
    let stage = entry
        .stage(
            &operation(),
            10,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    // When exactly the first raw name is published.
    assert_eq!(
        entry.publish(&stage, &locks).unwrap().status,
        PublicationStatus::Verified
    );
    // Then the other raw identity remains untouched.
    assert_eq!(fs::read(fixture.game.join(&a)).unwrap(), b"candidate");
    assert_eq!(fs::read(fixture.game.join(&b)).unwrap(), b"two");
    assert_eq!(entry.authority().relative_path.as_bytes(), a.as_bytes());
}

#[test]
fn case_collisions_and_symlink_or_writable_ancestors_refuse_authority() {
    // Given colliding names and unsafe mutable ancestors.
    let fixture = Fixture::new();
    fs::write(fixture.game.join("NVNGX_DLSS.DLL"), b"one").unwrap();
    fs::write(fixture.game.join("nvngx_dlss.dll"), b"two").unwrap();
    fs::create_dir(fixture.game.join("writable")).unwrap();
    fs::set_permissions(
        fixture.game.join("writable"),
        fs::Permissions::from_mode(0o777),
    )
    .unwrap();
    symlink(&fixture.outside, fixture.game.join("linked")).unwrap();
    let anchor = fixture.anchor();
    // When colliding/unsafe paths are selected.
    for path in [
        b"nvngx_dlss.dll".as_slice(),
        b"NVNGX_DLSS.DLL",
        b"linked/target.dll",
        b"writable/target.dll",
    ] {
        // Then selection is refused rather than case-normalized or followed.
        assert!(anchor.preflight(&relative(path)).is_err());
    }
    assert!(anchor.preflight(&relative(b"NvNgX_DlSs.DlL")).is_err());
}

#[test]
fn malformed_raw_paths_are_rejected_at_the_boundary() {
    // Given untrusted serialized raw path bytes.
    for raw in [
        b"".as_slice(),
        b"/absolute",
        b"../escape",
        b"a/../escape",
        b"a//b",
        b"a/./b",
        b"a\0b",
        b"a\\b",
        b"C:dll",
    ] {
        // When they cross the path parser.
        let result = serde_json::from_value::<RelativePathBytes>(serde_json::json!(raw));
        // Then traversal/ambiguous paths cannot reach descriptor operations.
        assert!(result.is_err(), "{raw:?}");
    }
    assert!(
        serde_json::from_value::<AbsolutePathBytes>(serde_json::json!(b"relative".as_slice()))
            .is_err()
    );
}

#[test]
fn replaced_root_and_ancestor_after_preflight_reject_before_live_mutation() {
    // Given a preflighted nested DLL and an outside sentinel.
    for (replace_root, boundary) in [
        (false, PublicationBoundary::BeforeRevalidation),
        (true, PublicationBoundary::BeforeRevalidation),
        (false, PublicationBoundary::BeforeRename),
        (true, PublicationBoundary::BeforeRename),
    ] {
        let fixture = Fixture::new();
        fs::create_dir(fixture.game.join("bin")).unwrap();
        fs::write(fixture.game.join("bin/nvngx_dlss.dll"), b"original").unwrap();
        fs::write(fixture.outside.join("nvngx_dlss.dll"), b"outside").unwrap();
        let anchor = fixture.anchor();
        let locks = fixture.lock(&anchor);
        let entry = anchor.preflight(&relative(b"bin/nvngx_dlss.dll")).unwrap();
        let stage = entry
            .stage(
                &operation(),
                11,
                &regular(b"candidate", 0o644),
                b"candidate",
                &locks,
            )
            .unwrap();
        // When a root/ancestor is switched at the subscribed prevalidation event.
        let result = publish_at(&entry, &stage, &locks, boundary, || {
            if replace_root {
                fs::rename(&fixture.game, fixture.outside.join("old-root")).unwrap();
                symlink(&fixture.outside, &fixture.game).unwrap();
            } else {
                fs::rename(fixture.game.join("bin"), fixture.game.join("old-bin")).unwrap();
                symlink(&fixture.outside, fixture.game.join("bin")).unwrap();
            }
        });
        // Then descriptor authority is rejected and neither original nor outside bytes change.
        assert!(result.is_err());
        assert_eq!(
            fs::read(fixture.outside.join("nvngx_dlss.dll")).unwrap(),
            b"outside"
        );
        let retained = if replace_root {
            fixture.outside.join("old-root/bin/nvngx_dlss.dll")
        } else {
            fixture.game.join("old-bin/nvngx_dlss.dll")
        };
        assert_eq!(fs::read(retained).unwrap(), b"original");
    }
}

#[test]
fn same_inode_unsafe_root_mode_refuses_before_publication() {
    // Given a private root and an independently staged candidate.
    let fixture = Fixture::new();
    let target = fixture.game.join("nvngx_dlss.dll");
    fs::write(&target, b"original").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    let stage = entry
        .stage(
            &operation(),
            34,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    let before =
        linux::statat(linux::CWD, &fixture.game, linux::AtFlags::SYMLINK_NOFOLLOW).unwrap();
    fs::set_permissions(&fixture.game, fs::Permissions::from_mode(0o777)).unwrap();
    let after = linux::statat(linux::CWD, &fixture.game, linux::AtFlags::SYMLINK_NOFOLLOW).unwrap();
    assert_eq!((before.st_dev, before.st_ino), (after.st_dev, after.st_ino));
    assert!(matches!(
        AnchoredRoot::open(12345, &fixture.game),
        Err(UpscalingError::UnsafePath)
    ));
    // When publication refreshes authority after a same-inode unsafe chmod.
    let result = entry.publish(&stage, &locks);
    println!(
        "S11_META {}",
        serde_json::json!({"case":"root","same_inode":true,
        "before_mode":before.st_mode & 0o777,"after_mode":after.st_mode & 0o777,
        "fresh_open_rejected":true,"publish_rejected":result.is_err(),
        "reported_verified":result.as_ref().is_ok_and(|receipt|receipt.status == PublicationStatus::Verified)})
    );
    // Then neither live bytes nor staged bytes change.
    assert!(matches!(result, Err(UpscalingError::UnsafePath)));
    assert_eq!(fs::read(&target).unwrap(), b"original");
    assert_eq!(
        fs::read(Path::new(std::ffi::OsStr::from_bytes(
            stage.path().as_bytes()
        )))
        .unwrap(),
        b"candidate"
    );
    fs::set_permissions(&fixture.game, fs::Permissions::from_mode(0o700)).unwrap();
    entry.discard_stage(&stage, &locks).unwrap();
    drop(locks);
    fixture.lock(&anchor).revalidate().unwrap();
    println!(
        "S11_CLEANUP {}",
        serde_json::json!({"case":"root","stage_discarded":true,"lock_reacquired":true})
    );
}

#[test]
fn same_inode_unsafe_lock_directory_mode_refuses_before_publication() {
    // Given held lock authority and an independently staged candidate.
    let fixture = Fixture::new();
    let target = fixture.game.join("nvngx_dlss.dll");
    fs::write(&target, b"original").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    let stage = entry
        .stage(
            &operation(),
            35,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    let before =
        linux::statat(linux::CWD, &fixture.locks, linux::AtFlags::SYMLINK_NOFOLLOW).unwrap();
    fs::set_permissions(&fixture.locks, fs::Permissions::from_mode(0o777)).unwrap();
    let after =
        linux::statat(linux::CWD, &fixture.locks, linux::AtFlags::SYMLINK_NOFOLLOW).unwrap();
    assert_eq!((before.st_dev, before.st_ino), (after.st_dev, after.st_ino));
    assert!(matches!(
        LockSet::try_acquire(&fixture.locks, anchor.identity(), &[]),
        Err(UpscalingError::UnsafePath)
    ));
    // When publication requires the previously held lock set.
    let result = entry.publish(&stage, &locks);
    println!(
        "S11_META {}",
        serde_json::json!({"case":"lock_directory","same_inode":true,
        "before_mode":before.st_mode & 0o777,"after_mode":after.st_mode & 0o777,
        "fresh_acquire_rejected":true,"publish_rejected":result.is_err(),
        "reported_verified":result.as_ref().is_ok_and(|receipt|receipt.status == PublicationStatus::Verified)})
    );
    // Then the unchanged inode cannot confer unsafe lock authority.
    assert!(matches!(result, Err(UpscalingError::UnsafePath)));
    assert_eq!(fs::read(&target).unwrap(), b"original");
    assert_eq!(
        fs::read(Path::new(std::ffi::OsStr::from_bytes(
            stage.path().as_bytes()
        )))
        .unwrap(),
        b"candidate"
    );
    fs::set_permissions(&fixture.locks, fs::Permissions::from_mode(0o700)).unwrap();
    entry.discard_stage(&stage, &locks).unwrap();
    drop(locks);
    fixture.lock(&anchor).revalidate().unwrap();
    println!(
        "S11_CLEANUP {}",
        serde_json::json!({"case":"lock_directory","stage_discarded":true,"lock_reacquired":true})
    );
}

#[test]
fn same_inode_unsafe_held_lock_file_mode_refuses_before_publication() {
    // Given a held single-link 0600 lock file and a staged candidate.
    let fixture = Fixture::new();
    let target = fixture.game.join("nvngx_dlss.dll");
    fs::write(&target, b"original").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let lock_file = fixture.locks.join(&locks.keys()[0]);
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    let stage = entry
        .stage(
            &operation(),
            36,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    let before = linux::statat(linux::CWD, &lock_file, linux::AtFlags::SYMLINK_NOFOLLOW).unwrap();
    fs::set_permissions(&lock_file, fs::Permissions::from_mode(0o666)).unwrap();
    let after = linux::statat(linux::CWD, &lock_file, linux::AtFlags::SYMLINK_NOFOLLOW).unwrap();
    assert_eq!((before.st_dev, before.st_ino), (after.st_dev, after.st_ino));
    assert_eq!(after.st_nlink, 1);
    assert!(matches!(
        LockSet::try_acquire(&fixture.locks, anchor.identity(), &[]),
        Err(UpscalingError::UnsafePath)
    ));
    // When publication reuses the held descriptor after metadata-only mutation.
    let result = entry.publish(&stage, &locks);
    println!(
        "S11_META {}",
        serde_json::json!({"case":"held_lock_file","same_inode":true,
        "before_mode":before.st_mode & 0o777,"after_mode":after.st_mode & 0o777,
        "fresh_acquire_rejected":true,"publish_rejected":result.is_err(),
        "reported_verified":result.as_ref().is_ok_and(|receipt|receipt.status == PublicationStatus::Verified)})
    );
    // Then held identity and link count do not override the acquisition policy.
    assert!(matches!(result, Err(UpscalingError::UnsafePath)));
    assert_eq!(fs::read(&target).unwrap(), b"original");
    assert_eq!(
        fs::read(Path::new(std::ffi::OsStr::from_bytes(
            stage.path().as_bytes()
        )))
        .unwrap(),
        b"candidate"
    );
    fs::set_permissions(&lock_file, fs::Permissions::from_mode(0o600)).unwrap();
    entry.discard_stage(&stage, &locks).unwrap();
    drop(locks);
    fixture.lock(&anchor).revalidate().unwrap();
    println!(
        "S11_CLEANUP {}",
        serde_json::json!({"case":"held_lock_file","stage_discarded":true,"lock_reacquired":true})
    );
}

#[test]
fn refreshed_metadata_retains_modes_allowed_by_initial_policy() {
    // Given authority acquired under the original root and lock policies.
    let fixture = Fixture::new();
    let target = fixture.game.join("nvngx_dlss.dll");
    fs::write(&target, b"original").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    let stage = entry
        .stage(
            &operation(),
            37,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    fs::set_permissions(&fixture.game, fs::Permissions::from_mode(0o755)).unwrap();
    fs::set_permissions(&fixture.locks, fs::Permissions::from_mode(0o1700)).unwrap();
    AnchoredRoot::open(12345, &fixture.game).unwrap();
    // When publication refreshes metadata that remains within the initial policy.
    let receipt = entry.publish(&stage, &locks).unwrap();
    // Then root read/execute permissions and lock-directory sticky bit remain allowed.
    assert_eq!(receipt.status, PublicationStatus::Verified);
    assert_eq!(fs::read(&target).unwrap(), b"candidate");
    locks.revalidate().unwrap();
    drop(locks);
    fixture.lock(&anchor).revalidate().unwrap();
    println!(
        "S11_META {}",
        serde_json::json!({"case":"allowed_modes","root_mode":0o755,
        "lock_directory_mode":0o1700,"publish_verified":true,"lock_reacquired":true})
    );
}

#[test]
fn external_link_racing_exchange_is_retained_without_reading_or_writing_its_target() {
    // Given an original DLL and an external byte sentinel.
    let fixture = Fixture::new();
    let target = fixture.game.join("nvngx_dlss.dll");
    let external = fixture.outside.join("foreign.dll");
    fs::write(&target, b"original").unwrap();
    fs::write(&external, b"outside").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    let stage = entry
        .stage(
            &operation(),
            25,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    // When the original is replaced by an external symlink just before exchange.
    let receipt = publish_at(
        &entry,
        &stage,
        &locks,
        PublicationBoundary::BeforeRename,
        || {
            fs::rename(&target, fixture.game.join("retained-original")).unwrap();
            symlink(&external, &target).unwrap();
        },
    )
    .unwrap();
    // Then the link entry survives in escrow and the external referent never changes.
    assert_eq!(receipt.status, PublicationStatus::ConflictRetained);
    assert_eq!(
        fs::read_link(Path::new(std::ffi::OsStr::from_bytes(
            receipt.staging_path.as_bytes()
        )))
        .unwrap(),
        external
    );
    assert_eq!(
        fs::read(fixture.outside.join("foreign.dll")).unwrap(),
        b"outside"
    );
    assert_eq!(
        fs::read(fixture.game.join("retained-original")).unwrap(),
        b"original"
    );
}

#[test]
fn target_replacement_after_preflight_refuses_before_exchange() {
    // Given a prepared candidate and unchanged root/ancestor identities.
    let fixture = Fixture::new();
    let target = fixture.game.join("nvngx_dlss.dll");
    fs::write(&target, b"original").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    let stage = entry
        .stage(
            &operation(),
            26,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    // When a writer replaces the target at the exact prevalidation event.
    let result = publish_at(
        &entry,
        &stage,
        &locks,
        PublicationBoundary::BeforeRevalidation,
        || {
            fs::write(fixture.game.join("incoming"), b"foreign").unwrap();
            fs::rename(fixture.game.join("incoming"), &target).unwrap();
        },
    );
    // Then foreign live bytes and the unpublished candidate both remain.
    assert!(matches!(result, Err(UpscalingError::Conflict)));
    assert_eq!(fs::read(&target).unwrap(), b"foreign");
    assert_eq!(
        fs::read(Path::new(std::ffi::OsStr::from_bytes(
            stage.path().as_bytes()
        )))
        .unwrap(),
        b"candidate"
    );
}

#[test]
fn replaced_regular_ancestor_and_retargeted_whole_root_link_are_stale() {
    // Given whole-root alias authority and nested ancestor identities.
    let fixture = Fixture::new();
    fs::create_dir(fixture.game.join("bin")).unwrap();
    fs::write(fixture.game.join("bin/nvngx_dlss.dll"), b"original").unwrap();
    let linked = fixture.outside.join("linked-root");
    symlink(&fixture.game, &linked).unwrap();
    let anchor = AnchoredRoot::open(12345, &linked).unwrap();
    let entry = anchor.preflight(&relative(b"bin/nvngx_dlss.dll")).unwrap();
    fs::rename(fixture.game.join("bin"), fixture.game.join("old-bin")).unwrap();
    fs::create_dir(fixture.game.join("bin")).unwrap();
    fs::write(fixture.game.join("bin/nvngx_dlss.dll"), b"foreign").unwrap();
    // When stored authority is revalidated against a replacement directory.
    assert!(matches!(entry.revalidate(), Err(UpscalingError::StalePlan)));
    // Then no old ancestor identity is accepted; root alias retargeting is stale too.
    fs::remove_file(&linked).unwrap();
    symlink(&fixture.outside, &linked).unwrap();
    assert!(matches!(
        anchor.revalidate(),
        Err(UpscalingError::StalePlan)
    ));
    assert_eq!(
        fs::read(fixture.game.join("bin/nvngx_dlss.dll")).unwrap(),
        b"foreign"
    );
}

#[test]
fn in_place_target_changes_and_stale_stage_bytes_cannot_publish() {
    // Given expected before-state and an owned staged candidate.
    let fixture = Fixture::new();
    let target = fixture.game.join("nvngx_dlss.dll");
    fs::write(&target, b"original").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    let stage = entry
        .stage(
            &operation(),
            12,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    fs::write(
        Path::new(std::ffi::OsStr::from_bytes(stage.path().as_bytes())),
        b"stale-cache",
    )
    .unwrap();
    // When the old candidate handle is published.
    assert!(matches!(
        entry.publish(&stage, &locks),
        Err(UpscalingError::Conflict)
    ));
    // Then stale bytes stay staged and the original survives.
    assert_eq!(fs::read(&target).unwrap(), b"original");
    fs::write(&target, b"foreign-in-place").unwrap();
    assert!(matches!(entry.revalidate(), Err(UpscalingError::Conflict)));
    assert_eq!(fs::read(&target).unwrap(), b"foreign-in-place");
}

#[test]
fn unsupported_primitives_and_metadata_fail_before_live_changes() {
    // Given an unchanged game target and private probes.
    let fixture = Fixture::new();
    let target = fixture.game.join("nvngx_dlss.dll");
    fs::write(&target, b"original").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    // When either required primitive is refused at its exact probe boundary.
    for flags in [RenameFlags::EXCHANGE, RenameFlags::NOREPLACE] {
        assert!(entry.probe_refusal(&operation(), 13, flags).is_err());
        // Then probes leave the target and namespace unchanged.
        assert_eq!(fs::read(&target).unwrap(), b"original");
        assert_eq!(fs::read_dir(&fixture.game).unwrap().count(), 1);
    }
    assert!(entry.metadata_refusal(&operation(), 13).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"original");
    assert_eq!(fs::read_dir(&fixture.game).unwrap().count(), 1);
    assert!(
        entry
            .stage(
                &operation(),
                14,
                &regular(b"candidate", 0o4644),
                b"candidate",
                &locks
            )
            .is_err()
    );
    assert_eq!(fs::read(&target).unwrap(), b"original");
    // Real extended metadata cannot be represented by the mode-only storage contract.
    linux::setxattr(&target, "user.task5", b"unsupported", XattrFlags::empty()).unwrap();
    assert!(anchor.preflight(&relative(b"nvngx_dlss.dll")).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"original");
}

#[test]
fn staging_tickets_cannot_authorize_another_target_in_the_same_parent() {
    // Given two exact targets and a candidate prepared only for the first.
    let fixture = Fixture::new();
    fs::write(fixture.game.join("first.dll"), b"first").unwrap();
    fs::write(fixture.game.join("second.dll"), b"second").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let first = anchor.preflight(&relative(b"first.dll")).unwrap();
    let second = anchor.preflight(&relative(b"second.dll")).unwrap();
    let stage = first
        .stage(
            &operation(),
            28,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    // When a staging ticket is mistakenly supplied to another exact target.
    let result = second.publish(&stage, &locks);
    // Then the ticket cannot authorize either live target to change.
    assert!(matches!(result, Err(UpscalingError::UnsafePath)));
    assert_eq!(fs::read(fixture.game.join("first.dll")).unwrap(), b"first");
    assert_eq!(
        fs::read(fixture.game.join("second.dll")).unwrap(),
        b"second"
    );
}

#[test]
fn staging_tickets_cannot_authorize_a_newly_observed_before_fingerprint() {
    // Given a prepared ticket and a writer changing the same inode in place.
    let fixture = Fixture::new();
    let target = fixture.game.join("nvngx_dlss.dll");
    fs::write(&target, b"original").unwrap();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let original = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    let stage = original
        .stage(
            &operation(),
            29,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    fs::write(&target, b"foreign").unwrap();
    let fresh = anchor.preflight(&relative(b"nvngx_dlss.dll")).unwrap();
    assert_eq!(original.authority(), fresh.authority());
    // When an old ticket is presented to a fresh handle of the changed target.
    let result = fresh.publish(&stage, &locks);
    // Then a new preflight cannot silently bless stale preparation.
    assert!(matches!(result, Err(UpscalingError::Conflict)));
    assert_eq!(fs::read(&target).unwrap(), b"foreign");
}

#[test]
fn stale_predictable_stage_collision_is_not_overwritten() {
    // Given one complete unpublished staging record.
    let fixture = Fixture::new();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let entry = anchor.preflight(&relative(b"dxgi.dll")).unwrap();
    let stage = entry
        .stage(
            &operation(),
            15,
            &regular(b"first", 0o644),
            b"first",
            &locks,
        )
        .unwrap();
    // When another candidate reuses the same operation/index.
    assert!(
        entry
            .stage(
                &operation(),
                15,
                &regular(b"second", 0o644),
                b"second",
                &locks
            )
            .is_err()
    );
    // Then the original staged record is preserved and no live target exists.
    assert_eq!(
        fs::read(Path::new(std::ffi::OsStr::from_bytes(
            stage.path().as_bytes()
        )))
        .unwrap(),
        b"first"
    );
    assert!(!fixture.game.join("dxgi.dll").exists());
    entry.discard_stage(&stage, &locks).unwrap();
    assert_eq!(fs::read_dir(&fixture.game).unwrap().count(), 0);
}

#[test]
fn introduced_directories_are_owned_and_removed_only_while_empty() {
    // Given a prior-absent directory and a prepared lock.
    let fixture = Fixture::new();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let owned = anchor
        .create_directory(&relative(b"providers"), &operation(), 16, &locks)
        .unwrap();
    assert!(owned.prior_absent);
    fs::write(fixture.game.join("providers/foreign"), b"foreign").unwrap();
    // When cleanup sees foreign content.
    assert!(matches!(
        anchor.remove_directory(&owned, &operation(), 17, &locks),
        Err(UpscalingError::Conflict)
    ));
    // Then foreign content survives and only a still-owned empty directory can be removed.
    assert_eq!(
        fs::read(fixture.game.join("providers/foreign")).unwrap(),
        b"foreign"
    );
    fs::remove_file(fixture.game.join("providers/foreign")).unwrap();
    anchor
        .remove_directory(&owned, &operation(), 18, &locks)
        .unwrap();
    assert!(!fixture.game.join("providers").exists());
}

#[test]
fn replaced_introduced_directory_and_foreign_lock_files_are_not_owned() {
    // Given an owned directory later replaced by an external writer.
    let fixture = Fixture::new();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    let owned = anchor
        .create_directory(&relative(b"providers"), &operation(), 19, &locks)
        .unwrap();
    fs::rename(
        fixture.game.join("providers"),
        fixture.game.join("retained-providers"),
    )
    .unwrap();
    fs::create_dir(fixture.game.join("providers")).unwrap();
    // When cleanup checks the old ownership record.
    assert!(
        anchor
            .remove_directory(&owned, &operation(), 20, &locks)
            .is_err()
    );
    // Then the foreign directory remains and replacing a held lock invalidates authority.
    assert!(fixture.game.join("providers").is_dir());
    let key = locks.keys()[0].clone();
    fs::rename(fixture.locks.join(&key), fixture.locks.join("old-lock")).unwrap();
    fs::write(fixture.locks.join(&key), b"foreign").unwrap();
    assert!(locks.revalidate().is_err());
}

#[test]
fn locks_are_sorted_deduplicated_and_shared_across_config_inode_changes() {
    // Given two installations sharing a selected Steam config.
    let fixture = Fixture::new();
    let anchor = fixture.anchor();
    let config = fixture.outside.join("localconfig.vdf");
    let second_config = fixture.outside.join("second.vdf");
    fs::write(&config, b"selected").unwrap();
    fs::write(&second_config, b"second").unwrap();
    let configs = [
        absolute_path(&second_config),
        absolute_path(&config),
        absolute_path(&config),
    ];
    let locks = LockSet::try_acquire(&fixture.locks, anchor.identity(), &configs).unwrap();
    assert_eq!(locks.keys().len(), 3);
    assert!(locks.keys().windows(2).all(|pair| pair[0] < pair[1]));
    fs::write(fixture.outside.join("new-config"), b"new selected").unwrap();
    fs::rename(fixture.outside.join("new-config"), &config).unwrap();
    let other = AnchoredRoot::open(67890, &fixture.game).unwrap();
    // When another installation asks for the same config after VDF replacement.
    let result = LockSet::try_acquire(&fixture.locks, other.identity(), &[absolute_path(&config)]);
    // Then the stable config lock still excludes it and failed partial acquisition releases locks.
    assert!(matches!(result, Err(UpscalingError::Conflict)));
    locks.revalidate().unwrap();
    drop(locks);
    let reversed = [absolute_path(&config), absolute_path(&second_config)];
    let acquired = LockSet::try_acquire(&fixture.locks, anchor.identity(), &reversed).unwrap();
    assert_eq!(acquired.keys().len(), 3);
}

#[test]
fn installation_locks_coordinate_real_processes_without_timed_races() {
    if let Some(root) = std::env::var_os("TASK5_LOCK_CHILD") {
        // Given an installation lock held by the parent process.
        let game = PathBuf::from(root).join("game");
        let lock_root = game.parent().unwrap().join("locks");
        let anchor = AnchoredRoot::open(12345, &game).unwrap();
        // When this real child attempts nonblocking acquisition.
        let result = LockSet::try_acquire(&lock_root, anchor.identity(), &[]);
        // Then kernel interprocess contention is observable.
        assert!(matches!(result, Err(UpscalingError::Conflict)));
        println!("TASK5_CHILD {{\"interprocess_contention\":true}}");
        return;
    }
    // Given a held parent lock before creating the child.
    let fixture = Fixture::new();
    let anchor = fixture.anchor();
    let locks = fixture.lock(&anchor);
    // When the child process attempts acquisition (the response is the event).
    let output = std::process::Command::new("timeout")
        .arg("15s")
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "installation_locks_coordinate_real_processes_without_timed_races",
            "--nocapture",
        ])
        .env("TASK5_LOCK_CHILD", fixture.game.parent().unwrap())
        .output()
        .unwrap();
    // Then child assertions and exit status prove contention, not a success sentence alone.
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let claim = stdout
        .lines()
        .find_map(|line| line.strip_prefix("TASK5_CHILD "))
        .unwrap();
    let claim: serde_json::Value = serde_json::from_str(claim).unwrap();
    assert_eq!(claim["interprocess_contention"], true);
    drop(locks);
    fixture.lock(&anchor).revalidate().unwrap();
}

#[test]
fn failed_ordered_acquisition_releases_every_previously_acquired_lock() {
    // Given a shared config lock and a second config whose key sorts earlier.
    let fixture = Fixture::new();
    let anchor = fixture.anchor();
    let mut configs = [
        fixture.outside.join("first.vdf"),
        fixture.outside.join("second.vdf"),
    ];
    configs.sort_by_cached_key(|path| {
        Sha256Digest::of_bytes(path.as_os_str().as_bytes())
            .as_str()
            .to_owned()
    });
    let [earlier, shared] = configs;
    fs::write(&shared, b"shared").unwrap();
    let held =
        LockSet::try_acquire(&fixture.locks, anchor.identity(), &[absolute_path(&shared)]).unwrap();
    fs::write(&earlier, b"earlier").unwrap();
    let other = AnchoredRoot::open(67890, &fixture.game).unwrap();
    // When ordered acquisition obtains the first lock but collides on the second.
    assert!(matches!(
        LockSet::try_acquire(
            &fixture.locks,
            other.identity(),
            &[absolute_path(&shared), absolute_path(&earlier)]
        ),
        Err(UpscalingError::Conflict)
    ));
    // Then the first lock was released without waiting or a partial guard escaping.
    let independent =
        LockSet::try_acquire(&fixture.locks, other.identity(), &[absolute_path(&earlier)]).unwrap();
    independent.revalidate().unwrap();
    held.revalidate().unwrap();
}

#[test]
fn symlinked_and_hardlinked_lock_entries_refuse_without_touching_foreign_bytes() {
    // Given a stable installation lock name and foreign bytes.
    let fixture = Fixture::new();
    let anchor = fixture.anchor();
    let held = fixture.lock(&anchor);
    let key = held.keys()[0].clone();
    drop(held);
    fs::remove_file(fixture.locks.join(&key)).unwrap();
    fs::write(fixture.outside.join("foreign-lock"), b"foreign").unwrap();
    symlink(
        fixture.outside.join("foreign-lock"),
        fixture.locks.join(&key),
    )
    .unwrap();
    // When the lock namespace contains a symlink, or a multiply-linked regular file.
    assert!(LockSet::try_acquire(&fixture.locks, anchor.identity(), &[]).is_err());
    fs::remove_file(fixture.locks.join(&key)).unwrap();
    fs::hard_link(
        fixture.outside.join("foreign-lock"),
        fixture.locks.join(&key),
    )
    .unwrap();
    assert!(LockSet::try_acquire(&fixture.locks, anchor.identity(), &[]).is_err());
    // Then neither case grants a lock or changes the referent.
    assert_eq!(
        fs::read(fixture.outside.join("foreign-lock")).unwrap(),
        b"foreign"
    );
}

#[test]
fn selected_config_publication_requires_its_shared_lock_and_never_archives_profiles() {
    // Given two account configs and a selected config anchor.
    let fixture = Fixture::new();
    let installation = fixture.anchor();
    let config = fixture.outside.join("selected.vdf");
    let untouched = fixture.outside.join("other-account.vdf");
    fs::write(&config, b"selected transient bytes").unwrap();
    fs::write(&untouched, b"other-account").unwrap();
    let (anchor, name) = AnchoredRoot::open_config(&absolute_path(&config)).unwrap();
    let insufficient = fixture.lock(&installation);
    let entry = anchor.preflight(&name).unwrap();
    assert!(matches!(
        entry.stage(
            &operation(),
            21,
            &regular(b"merged", 0o600),
            b"merged",
            &insufficient
        ),
        Err(UpscalingError::MissingMutationAuthority)
    ));
    drop(insufficient);
    let locks = LockSet::try_acquire(
        &fixture.locks,
        installation.identity(),
        &[absolute_path(&config)],
    )
    .unwrap();
    let stage = entry
        .stage(
            &operation(),
            21,
            &regular(b"merged", 0o600),
            b"merged",
            &locks,
        )
        .unwrap();
    // When configuration is exchanged through its own selected-config lock.
    let receipt = entry.publish(&stage, &locks).unwrap();
    // Then only the selected config changes; its displaced file is transient beside it.
    assert_eq!(receipt.status, PublicationStatus::Verified);
    assert_eq!(fs::read(&config).unwrap(), b"merged");
    assert_eq!(fs::read(&untouched).unwrap(), b"other-account");
    assert_eq!(
        Path::new(std::ffi::OsStr::from_bytes(receipt.staging_path.as_bytes())).parent(),
        config.parent()
    );
}

#[test]
fn manual_fixture_records_real_namespace_hashes_links_identities_and_modes() {
    // Given raw Unix identity, an internal link and a legitimate linked root.
    let fixture = Fixture::new();
    let raw = std::ffi::OsString::from_vec(b"nvngx_\xff.dll".to_vec());
    fs::write(fixture.game.join(&raw), b"original").unwrap();
    fs::set_permissions(fixture.game.join(&raw), fs::Permissions::from_mode(0o640)).unwrap();
    fs::write(fixture.game.join("referent.dll"), b"referent").unwrap();
    fs::write(fixture.game.join("foreign-race.dll"), b"before-race").unwrap();
    symlink("referent.dll", fixture.game.join("link.dll")).unwrap();
    fs::write(fixture.outside.join("sentinel"), b"outside").unwrap();
    let root_link = fixture.outside.join("game-link");
    symlink(&fixture.game, &root_link).unwrap();
    let anchor = AnchoredRoot::open(12345, &root_link).unwrap();
    let locks = fixture.lock(&anchor);
    let raw_entry = anchor.preflight(&relative(raw.as_bytes())).unwrap();
    let link_entry = anchor.preflight(&relative(b"link.dll")).unwrap();
    let absent = anchor.preflight(&relative(b"dxgi.dll")).unwrap();
    let racing = anchor.preflight(&relative(b"foreign-race.dll")).unwrap();
    let before = serde_json::json!({
        "raw_path": raw.as_bytes(), "raw_authority": raw_entry.authority(),
        "raw_snapshot": raw_entry.before().snapshot, "link_authority": link_entry.authority(),
        "link_snapshot": link_entry.before().snapshot,
        "root_filesystem_identity": anchor.identity().filesystem,
        "root_link_bytes": fs::read_link(&root_link).unwrap().as_os_str().as_bytes(),
        "foreign_authority": racing.authority(),
        "foreign_snapshot": racing.before().snapshot,
        "outside_sha256": Sha256Digest::of_bytes(&fs::read(fixture.outside.join("sentinel")).unwrap())
    });
    let raw_stage = raw_entry
        .stage(
            &operation(),
            22,
            &regular(b"candidate", 0o640),
            b"candidate",
            &locks,
        )
        .unwrap();
    let link_stage = link_entry
        .stage(
            &operation(),
            23,
            &regular(b"replacement", 0o644),
            b"replacement",
            &locks,
        )
        .unwrap();
    let absent_stage = absent
        .stage(
            &operation(),
            24,
            &regular(b"proxy", 0o644),
            b"proxy",
            &locks,
        )
        .unwrap();
    let foreign_stage = racing
        .stage(
            &operation(),
            27,
            &regular(b"candidate", 0o644),
            b"candidate",
            &locks,
        )
        .unwrap();
    // When real rustix EXCHANGE and NOREPLACE operations run on this fixture.
    let exchanged = raw_entry.publish(&raw_stage, &locks).unwrap();
    let linked = link_entry.publish(&link_stage, &locks).unwrap();
    let introduced = absent.publish(&absent_stage, &locks).unwrap();
    let foreign = publish_at(
        &racing,
        &foreign_stage,
        &locks,
        PublicationBoundary::BeforeRename,
        || {
            fs::write(fixture.game.join("incoming"), b"foreign").unwrap();
            fs::rename(
                fixture.game.join("incoming"),
                fixture.game.join("foreign-race.dll"),
            )
            .unwrap();
        },
    )
    .unwrap();
    // Then the physical namespace and retained state verify before recording evidence.
    for receipt in [&exchanged, &linked, &introduced] {
        assert_eq!(receipt.status, PublicationStatus::Verified);
    }
    let raw_after = anchor.preflight(&relative(raw.as_bytes())).unwrap();
    let link_after = anchor.preflight(&relative(b"link.dll")).unwrap();
    let referent_after = anchor.preflight(&relative(b"referent.dll")).unwrap();
    let after = serde_json::json!({
        "raw_authority": raw_after.authority(), "raw_snapshot": raw_after.before().snapshot,
        "link_authority": link_after.authority(), "link_snapshot": link_after.before().snapshot,
        "displaced_raw_identity": exchanged.displaced_identity,
        "displaced_raw_sha256": Sha256Digest::of_bytes(&fs::read(Path::new(std::ffi::OsStr::from_bytes(exchanged.staging_path.as_bytes()))).unwrap()),
        "displaced_link_identity": linked.displaced_identity,
        "displaced_link_bytes": fs::read_link(Path::new(std::ffi::OsStr::from_bytes(linked.staging_path.as_bytes()))).unwrap().as_os_str().as_bytes(),
        "referent_sha256": Sha256Digest::of_bytes(&fs::read(fixture.game.join("referent.dll")).unwrap()),
        "referent_identity": referent_after.authority().entry,
        "root_filesystem_identity": anchor.identity().filesystem,
        "root_link_bytes": fs::read_link(&root_link).unwrap().as_os_str().as_bytes(),
        "foreign_displaced_identity": foreign.displaced_identity,
        "foreign_displaced_sha256": Sha256Digest::of_bytes(&fs::read(Path::new(std::ffi::OsStr::from_bytes(foreign.staging_path.as_bytes()))).unwrap()),
        "foreign_published_identity": foreign.published_identity,
        "introduced_identity": introduced.published_identity,
        "introduced_sha256": Sha256Digest::of_bytes(&fs::read(fixture.game.join("dxgi.dll")).unwrap()),
        "outside_sha256": Sha256Digest::of_bytes(&fs::read(fixture.outside.join("sentinel")).unwrap())
    });
    assert_eq!(before["outside_sha256"], after["outside_sha256"]);
    assert_eq!(
        before["raw_snapshot"]["object"],
        after["displaced_raw_sha256"]
    );
    assert_eq!(
        before["link_snapshot"]["referent_object"],
        after["referent_sha256"]
    );
    assert_eq!(
        before["link_snapshot"]["raw_link_text"],
        after["displaced_link_bytes"]
    );
    assert_eq!(
        before["link_snapshot"]["referent_identity"],
        after["referent_identity"]
    );
    assert_eq!(before["root_link_bytes"], after["root_link_bytes"]);
    assert_eq!(foreign.status, PublicationStatus::ConflictRetained);
    assert_eq!(
        after["foreign_displaced_sha256"],
        serde_json::to_value(Sha256Digest::of_bytes(b"foreign")).unwrap()
    );
    assert_eq!(after["raw_snapshot"]["mode"], 0o640);
    assert_eq!(fs::read_link(&root_link).unwrap(), fixture.game);
    println!(
        "TASK5_FIXTURE {}",
        serde_json::json!({
            "schema_version":1, "before":before, "after":after,
            "assertions":{"exchange_verified":true,"noreplace_verified":true,
                "whole_root_link_retained":true,"internal_referent_unchanged":true,
                "raw_non_utf8_identity":true,"mode_preserved":true,"no_write_escapes":true,
                "foreign_displacement_retained":true,"foreign_displacement_reports_conflict":true}
        })
    );
}
