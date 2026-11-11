use super::*;
use protonbuddy_lib::upscaling::native::NativeInventory;
use protonbuddy_lib::upscaling::types::UpscalingError;
use std::fs;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

#[test]
fn newly_arrived_copy_invalidates_pending_inventory() {
    // Given a captured SR choice before a new Development copy appears.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", &dlss(SR, 9, false));
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let captured = fixture.capture();
    fixture.write("Development/nvngx_dlss.dll", &dlss(SR, 9, true));
    let before = fixture.snapshot();
    // When the pending selection is planned.
    let result = captured.plan(
        &context(),
        &[NativeSelection {
            component: SR,
            package: &package,
        }],
    );
    // Then a stale narrowed set cannot be silently refreshed.
    assert!(matches!(result, Err(UpscalingError::StalePlan)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn removed_copy_invalidates_pending_inventory() {
    // Given two captured matching copies and one external removal.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", &dlss(SR, 9, false));
    fixture.write("Development/nvngx_dlss.dll", &dlss(SR, 9, true));
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let captured = fixture.capture();
    fs::remove_file(fixture.game.join("Development/nvngx_dlss.dll")).unwrap();
    let before = fixture.snapshot();
    // When planning the formerly complete set.
    let result = captured.plan(
        &context(),
        &[NativeSelection {
            component: SR,
            package: &package,
        }],
    );
    // Then removal is stale, not permission to narrow.
    assert!(matches!(result, Err(UpscalingError::StalePlan)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn same_bytes_foreign_inode_invalidates_before_binding() {
    // Given a captured file whose old inode stays pinned during external replacement.
    let fixture = Fixture::new();
    let bytes = dlss(SR, 9, false);
    fixture.write("nvngx_dlss.dll", &bytes);
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let captured = fixture.capture();
    let path = fixture.game.join("nvngx_dlss.dll");
    let held = fs::File::open(&path).unwrap();
    fs::remove_file(&path).unwrap();
    fs::write(&path, &bytes).unwrap();
    let before = fixture.snapshot();
    // When planning identical bytes on a foreign entry.
    let result = captured.plan(
        &context(),
        &[NativeSelection {
            component: SR,
            package: &package,
        }],
    );
    // Then the inode replacement is detected without overwriting it.
    assert!(matches!(result, Err(UpscalingError::StalePlan)));
    assert_eq!(fixture.snapshot(), before);
    drop(held);
}

#[test]
fn changed_before_mode_invalidates_pending_inventory() {
    // Given a captured entry whose supported permission mode changes externally.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", &dlss(SR, 9, false));
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let captured = fixture.capture();
    fs::set_permissions(
        fixture.game.join("nvngx_dlss.dll"),
        fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    let before = fixture.snapshot();
    // When planning from the original mode.
    let result = captured.plan(
        &context(),
        &[NativeSelection {
            component: SR,
            package: &package,
        }],
    );
    // Then supported metadata is still part of the before identity.
    assert!(matches!(result, Err(UpscalingError::StalePlan)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn changed_package_bytes_invalidate_retained_plan() {
    // Given a bound plan followed by a cache payload change.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", &dlss(SR, 9, false));
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let plan = fixture
        .capture()
        .plan(
            &context(),
            &[NativeSelection {
                component: SR,
                package: &package,
            }],
        )
        .unwrap();
    fs::write(package.cache_path().join("sr.dll"), dlss(SR, 3, false)).unwrap();
    let before = fixture.snapshot();
    // When the retained plan is revalidated.
    let result = plan.revalidate(&[&package]);
    // Then stale cache data cannot become replacement authority.
    assert!(matches!(result, Err(UpscalingError::Integrity)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn wrong_package_binding_cannot_satisfy_revalidation() {
    // Given a plan and a separately imported valid release.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", &dlss(SR, 9, false));
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let other = fixture.package(&[("sr.dll", dlss(SR, 3, false))]);
    let plan = fixture
        .capture()
        .plan(
            &context(),
            &[NativeSelection {
                component: SR,
                package: &package,
            }],
        )
        .unwrap();
    let before = fixture.snapshot();
    // When only the different package is supplied.
    let result = plan.revalidate(&[&other]);
    // Then role equality is not package identity.
    assert!(matches!(result, Err(UpscalingError::StalePlan)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn canceled_plans_can_be_dropped_and_reprepared_without_filesystem_effects() {
    // Given a pending fixture and a verified older replacement.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", &dlss(SR, 9, true));
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let before = fixture.snapshot();
    // When three canceled preparations are independently recaptured.
    let mut ids = Vec::new();
    for _ in 0..3 {
        let plan = fixture
            .capture()
            .plan(
                &context(),
                &[NativeSelection {
                    component: SR,
                    package: &package,
                }],
            )
            .unwrap();
        ids.push(plan.id().clone());
        drop(plan);
    }
    // Then exact bindings are deterministic and cancellation needs no recovery writes.
    assert!(ids.windows(2).all(|pair| pair[0] == pair[1]));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn matching_socket_cannot_become_narrowed_native_authority() {
    // Given one valid DLL and a matching Development socket.
    let fixture = Fixture::new();
    let bytes = dlss(SR, 9, false);
    fixture.write("nvngx_dlss.dll", &bytes);
    fs::create_dir(fixture.game.join("Development")).unwrap();
    let path = fixture.game.join("Development/nvngx_dlss.dll");
    let parent = fs::File::open(fixture.game.join("Development")).unwrap();
    let address = format!("/proc/self/fd/{}/nvngx_dlss.dll", parent.as_raw_fd());
    let listener = std::os::unix::net::UnixListener::bind(address).unwrap();
    let inode = fs::symlink_metadata(&path).unwrap().ino();
    // When native authority captures the complete matching set.
    let result = NativeInventory::capture(42, &fixture.game);
    // Then the socket blocks capture rather than disappearing from a successful plan.
    assert!(matches!(result, Err(UpscalingError::StalePlan)));
    assert_eq!(
        fs::read(fixture.game.join("nvngx_dlss.dll")).unwrap(),
        bytes
    );
    assert_eq!(fs::symlink_metadata(&path).unwrap().ino(), inode);
    drop(listener);
}
