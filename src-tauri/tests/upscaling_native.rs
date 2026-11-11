#[path = "upscaling_native/freshness.rs"]
mod freshness;
#[path = "upscaling_native/fsr.rs"]
mod fsr_plans;
#[path = "upscaling_native/refusal.rs"]
mod refusal;
#[path = "upscaling_native/support.rs"]
mod support;

use protonbuddy_lib::upscaling::native::NativeSelection;
use protonbuddy_lib::upscaling::types::{EntrySnapshot, RuntimeObservation, Sha256Digest};
use support::*;

#[test]
fn all_features_and_development_copies_share_one_bound_plan() {
    // Given distinct installed versions/case and independently older replacements.
    let fixture = Fixture::new();
    fixture.write("Bin/NVNGX_DLSS.DLL", &dlss(SR, 9, false));
    fixture.write("Development/nvngx_dlss.dll", &dlss(SR, 9, true));
    fixture.write("Bin/nvngx_dlssg.dll", &dlss(FG, 8, false));
    fixture.write("Bin/nvngx_dlssd.dll", &dlss(RR, 7, false));
    let sr_bytes = dlss(SR, 2, false);
    let fg_bytes = dlss(FG, 3, false);
    let rr_bytes = dlss(RR, 4, false);
    let sr = fixture.package(&[("sr.dll", sr_bytes.clone())]);
    let fg = fixture.package(&[("fg.dll", fg_bytes.clone())]);
    let rr = fixture.package(&[("rr.dll", rr_bytes.clone())]);
    let before = fixture.snapshot();
    // When one Save is planned.
    let plan = fixture
        .capture()
        .plan(
            &context(),
            &[
                NativeSelection {
                    component: SR,
                    package: &sr,
                },
                NativeSelection {
                    component: FG,
                    package: &fg,
                },
                NativeSelection {
                    component: RR,
                    package: &rr,
                },
            ],
        )
        .unwrap();
    // Then no feature/copy is omitted and all bindings come from actual bytes.
    let expected = [
        (b"Bin/NVNGX_DLSS.DLL".as_slice(), SR, &sr_bytes, "2.0.0.0"),
        (b"Bin/nvngx_dlssd.dll", RR, &rr_bytes, "4.0.0.0"),
        (b"Bin/nvngx_dlssg.dll", FG, &fg_bytes, "3.0.0.0"),
        (b"Development/nvngx_dlss.dll", SR, &sr_bytes, "2.0.0.0"),
    ];
    assert_eq!(plan.replacements().len(), expected.len());
    for (replacement, (path, kind, bytes, version)) in plan.replacements().iter().zip(expected) {
        assert_eq!(replacement.authority().relative_path.as_bytes(), path);
        assert_eq!(replacement.component(), kind);
        assert_eq!(replacement.after(), &Sha256Digest::of_bytes(bytes));
        assert_eq!(replacement.version(), Some(version));
        assert!(replacement.authority().entry.is_some());
        assert!(matches!(
            replacement.before(),
            EntrySnapshot::RegularFile { .. }
        ));
        assert!(
            plan.authority()
                .selected_candidates
                .contains(replacement.candidate())
        );
        assert!(
            plan.authority()
                .package_hashes
                .contains(replacement.package())
        );
    }
    assert_eq!(plan.authority().package_hashes.len(), 3);
    assert_eq!(plan.authority().build_id, Some(81));
    assert!(plan.decisions().iter().all(|decision| {
        decision.runtime == RuntimeObservation::NotObserved
            && !decision.settings.graphics_settings_written
    }));
    plan.revalidate(&[&sr, &fg, &rr]).unwrap();
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn internal_symlink_retains_raw_before_representation_without_writing_referent() {
    // Given one internal linked SR integration.
    let fixture = Fixture::new();
    fixture.write("data/original.bin", &dlss(SR, 9, false));
    std::os::unix::fs::symlink(
        "data/../data/original.bin",
        fixture.game.join("nvngx_dlss.dll"),
    )
    .unwrap();
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let before = fixture.snapshot();
    // When planning its replacement.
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
    // Then raw link text/referent identity are retained, not followed for writes.
    assert!(matches!(plan.replacements()[0].before(),
        EntrySnapshot::Symlink { raw_link_text, .. } if raw_link_text == b"data/../data/original.bin"));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn non_utf8_parent_bytes_never_become_lossy_write_paths() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    // Given two parent names with the same lossy display.
    let fixture = Fixture::new();
    for directory in [b"Bin\xfe".as_slice(), b"Bin\xff"] {
        let parent = fixture.game.join(OsStr::from_bytes(directory));
        std::fs::create_dir(&parent).unwrap();
        std::fs::write(parent.join("nvngx_dlss.dll"), dlss(SR, 9, false)).unwrap();
    }
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let before = fixture.snapshot();
    // When both copies are planned.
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
    // Then lossless bindings remain distinct.
    let paths = plan
        .replacements()
        .iter()
        .map(|copy| copy.authority().relative_path.as_bytes())
        .collect::<Vec<_>>();
    assert_eq!(
        paths,
        [
            b"Bin\xfe/nvngx_dlss.dll".as_slice(),
            b"Bin\xff/nvngx_dlss.dll"
        ]
    );
    assert_ne!(
        plan.replacements()[0].candidate(),
        plan.replacements()[1].candidate()
    );
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn duplicate_feature_choices_are_not_sequential_operations() {
    // Given two pending choices for the same feature.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", &dlss(SR, 9, false));
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let before = fixture.snapshot();
    // When the conflicting batch is planned.
    let result = fixture.capture().plan(
        &context(),
        &[
            NativeSelection {
                component: SR,
                package: &package,
            },
            NativeSelection {
                component: SR,
                package: &package,
            },
        ],
    );
    // Then no partial result is returned.
    assert!(result.is_err());
    assert_eq!(fixture.snapshot(), before);
}
