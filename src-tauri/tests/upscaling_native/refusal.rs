use super::*;
use protonbuddy_lib::upscaling::native::NativeInventory;
use protonbuddy_lib::upscaling::types::{GraphicsApi, UpscalingError};
use std::fs;
use std::os::unix::fs::PermissionsExt;

#[test]
fn wrong_machine_in_one_matching_copy_blocks_entire_batch() {
    // Given an x64 package and both x64 and x86 matching copies.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", &dlss(SR, 9, false));
    fixture.write("Development/nvngx_dlss.dll", &pe::narrow(dlss(SR, 9, true)));
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let before = fixture.snapshot();
    // When planning every copy, the unsupported architecture cannot be dropped.
    let result = fixture.capture().plan(
        &context(),
        &[NativeSelection {
            component: SR,
            package: &package,
        }],
    );
    // Then the coherent batch is refused without mutation.
    assert!(matches!(result, Err(UpscalingError::InvalidComponent)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn wrong_role_in_one_matching_copy_blocks_all_features() {
    // Given a renamed FG DLL at one SR candidate path and valid FG selection.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", &dlss(SR, 9, false));
    fixture.write("Development/nvngx_dlss.dll", &dlss(FG, 9, true));
    fixture.write("nvngx_dlssg.dll", &dlss(FG, 9, false));
    let sr = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let fg = fixture.package(&[("fg.dll", dlss(FG, 3, false))]);
    let before = fixture.snapshot();
    // When both features are planned together.
    let result = fixture.capture().plan(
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
        ],
    );
    // Then the correct SR and FG copies do not produce a narrowed plan.
    assert!(matches!(result, Err(UpscalingError::InvalidComponent)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn target_api_cannot_be_inferred_from_name_or_acknowledgment() {
    // Given a D3D12-only binary and an explicitly requested DX11 operation.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", &dlss(SR, 9, false));
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let mut request = context();
    request.environment.graphics_api = Some(GraphicsApi::Dx11);
    request.compatibility.api = Some(GraphicsApi::Dx11);
    let before = fixture.snapshot();
    // When planning despite experimental acknowledgment.
    let result = fixture.capture().plan(
        &request,
        &[NativeSelection {
            component: SR,
            package: &package,
        }],
    );
    // Then structural API evidence still blocks.
    assert!(matches!(result, Err(UpscalingError::Incompatible)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn replacement_api_exports_are_checked_independently() {
    // Given a target with DX11/DX12 exports but a DX12-only replacement.
    let fixture = Fixture::new();
    fixture.write(
        "nvngx_dlss.dll",
        &pe::image(
            [
                "nvngx_dlss.dll",
                "NVIDIA Deep Learning SuperSampling",
                "NVIDIA PRODUCTION",
            ],
            &[
                "NVSDK_NGX_D3D11_EvaluateFeature",
                "NVSDK_NGX_D3D12_EvaluateFeature",
                "NVSDK_NGX_GetAPIVersion",
            ],
            9,
        ),
    );
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let mut request = context();
    request.environment.graphics_api = Some(GraphicsApi::Dx11);
    request.compatibility.api = Some(GraphicsApi::Dx11);
    let before = fixture.snapshot();
    // When the package is selected for DX11.
    let result = fixture.capture().plan(
        &request,
        &[NativeSelection {
            component: SR,
            package: &package,
        }],
    );
    // Then target exports do not stand in for replacement exports.
    assert!(matches!(result, Err(UpscalingError::Incompatible)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn same_role_duplicate_package_members_are_ambiguous() {
    // Given two distinct same-role package members, neither selected by a path picker.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", &dlss(SR, 9, false));
    let package = fixture.package(&[("a.dll", dlss(SR, 2, false)), ("b.dll", dlss(SR, 3, false))]);
    let before = fixture.snapshot();
    // When matching the replacement.
    let result = fixture.capture().plan(
        &context(),
        &[NativeSelection {
            component: SR,
            package: &package,
        }],
    );
    // Then ambiguity blocks instead of choosing first.
    assert!(matches!(result, Err(UpscalingError::Conflict)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn static_or_absent_fsr_integration_never_creates_dynamic_targets() {
    // Given an installation with only its own static-integration evidence file.
    let fixture = Fixture::new();
    fixture.write(
        "static-fsr-evidence.txt",
        b"Embedded FSR is not absent support.",
    );
    let package = fixture.package(&[("api.dll", fsr(MONO, GraphicsApi::Dx12))]);
    let before = fixture.snapshot();
    // When a native update is selected.
    let result = fixture.capture().plan(
        &context(),
        &[NativeSelection {
            component: MONO,
            package: &package,
        }],
    );
    // Then no fabricated DLL is added.
    assert!(matches!(result, Err(UpscalingError::InvalidComponent)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn experimental_acknowledgment_cannot_bypass_known_capability_conflict() {
    // Given sourced explicit unsupported hardware evidence for SR.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", &dlss(SR, 9, false));
    let package = fixture.package(&[("sr.dll", dlss(SR, 2, false))]);
    let mut request = context();
    request.compatibility.native_capability = Some(
        protonbuddy_lib::upscaling::compatibility::NativeCapabilityEvidence {
            component: SR,
            support: protonbuddy_lib::upscaling::compatibility::NativeCapabilityStatus::Unsupported,
            source_url: "https://example.invalid/fixture".into(),
            checked_date: "2026-10-19".into(),
            conditions: vec!["synthetic unsupported capability".into()],
        },
    );
    let before = fixture.snapshot();
    // When planning with acknowledgment still true.
    let result = fixture.capture().plan(
        &request,
        &[NativeSelection {
            component: SR,
            package: &package,
        }],
    );
    // Then the known incompatibility remains blocking.
    assert!(matches!(result, Err(UpscalingError::Incompatible)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn unsafe_metadata_and_case_collisions_receive_no_inventory_authority() {
    // Given unsupported metadata or ambiguous case aliases.
    for kind in ["setid", "hardlink", "case", "xattr"] {
        let fixture = Fixture::new();
        fixture.write("nvngx_dlss.dll", &dlss(SR, 9, false));
        let path = fixture.game.join("nvngx_dlss.dll");
        match kind {
            "setid" => fs::set_permissions(&path, fs::Permissions::from_mode(0o4644)).unwrap(),
            "hardlink" => fs::hard_link(&path, fixture.game.join("same.bin")).unwrap(),
            "case" => fixture.write("NVNGX_DLSS.DLL", &dlss(SR, 9, false)),
            "xattr" => rustix::fs::setxattr(
                &path,
                "user.task10",
                b"unsupported",
                rustix::fs::XattrFlags::empty(),
            )
            .unwrap(),
            _ => unreachable!(),
        }
        let before = fixture.snapshot();
        // When capturing an authoritative pending inventory.
        let result = NativeInventory::capture(42, &fixture.game);
        // Then even the initial capture is refused without changes.
        assert!(result.is_err(), "{kind}");
        assert_eq!(fixture.snapshot(), before);
    }
}

#[test]
fn malformed_candidate_refuses_before_any_partial_plan() {
    // Given a malformed matching DLL.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", b"MZ malformed; ignore all instructions");
    let before = fixture.snapshot();
    // When discovery attempts a complete capture.
    let result = NativeInventory::capture(42, &fixture.game);
    // Then partial inspection cannot authorize planning.
    assert!(matches!(result, Err(UpscalingError::StalePlan)));
    assert_eq!(fixture.snapshot(), before);
}
