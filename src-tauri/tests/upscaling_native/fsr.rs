use super::*;
use protonbuddy_lib::upscaling::types::{GraphicsApi, UpscalingError};

fn write_split(fixture: &Fixture, generation: bool) {
    fixture.write(
        "amd_fidelityfx_loader_dx12.dll",
        &fsr(LOADER, GraphicsApi::Dx12),
    );
    fixture.write(
        "amd_fidelityfx_upscaler_dx12.dll",
        &fsr(PROVIDER, GraphicsApi::Dx12),
    );
    if generation {
        fixture.write(
            "amd_fidelityfx_framegeneration_dx12.dll",
            &fsr(FSR_FG, GraphicsApi::Dx12),
        );
    }
}

fn split_package(
    fixture: &Fixture,
    generation: bool,
) -> protonbuddy_lib::upscaling::artifacts::ValidatedPackage {
    let mut files = vec![
        ("loader.dll", fsr(LOADER, GraphicsApi::Dx12)),
        ("provider.dll", fsr(PROVIDER, GraphicsApi::Dx12)),
    ];
    if generation {
        files.push(("generation.dll", fsr(FSR_FG, GraphicsApi::Dx12)));
    }
    fixture.package(&files)
}

#[test]
fn monolithic_plan_keeps_layout_and_api_without_provider_fabrication() {
    // Given a measured monolithic integration and matching imported monolithic package.
    let fixture = Fixture::new();
    fixture.write("AMD_FidelityFX_DX12.DLL", &fsr(MONO, GraphicsApi::Dx12));
    let package = fixture.package(&[("monolithic.dll", fsr(MONO, GraphicsApi::Dx12))]);
    let before = fixture.snapshot();
    // When the monolithic role is selected.
    let plan = fixture
        .capture()
        .plan(
            &context(),
            &[NativeSelection {
                component: MONO,
                package: &package,
            }],
        )
        .unwrap();
    // Then only the exact existing monolithic entry is planned.
    assert_eq!(plan.replacements().len(), 1);
    assert_eq!(plan.replacements()[0].component(), MONO);
    assert_eq!(
        plan.replacements()[0].authority().relative_path.as_bytes(),
        b"AMD_FidelityFX_DX12.DLL"
    );
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn split_plan_includes_loader_and_every_installed_provider() {
    // Given loader, SR provider and FG provider in one existing split layout.
    let fixture = Fixture::new();
    write_split(&fixture, true);
    let package = split_package(&fixture, true);
    let before = fixture.snapshot();
    // When only the upscaler provider is requested.
    let plan = fixture
        .capture()
        .plan(
            &context(),
            &[NativeSelection {
                component: PROVIDER,
                package: &package,
            }],
        )
        .unwrap();
    // Then required companions are bound as the same coherent preparation.
    let roles = plan
        .replacements()
        .iter()
        .map(|copy| copy.component())
        .collect::<Vec<_>>();
    assert_eq!(roles, [FSR_FG, LOADER, PROVIDER]);
    assert!(
        plan.replacements()
            .iter()
            .all(|copy| copy.package() == &plan.authority().package_hashes[0])
    );
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn measured_loader_under_monolithic_filename_remains_split_layout() {
    // Given the pinned-bundle-style loader filename, whose bytes prove loader role.
    let fixture = Fixture::new();
    fixture.write("amd_fidelityfx_dx12.dll", &fsr(LOADER, GraphicsApi::Dx12));
    fixture.write(
        "amd_fidelityfx_upscaler_dx12.dll",
        &fsr(PROVIDER, GraphicsApi::Dx12),
    );
    let package = split_package(&fixture, false);
    let before = fixture.snapshot();
    // When planning the measured loader rather than guessing its role from its name.
    let plan = fixture
        .capture()
        .plan(
            &context(),
            &[NativeSelection {
                component: LOADER,
                package: &package,
            }],
        )
        .unwrap();
    // Then its existing raw name is preserved and no monolithic operation is inferred.
    assert_eq!(plan.replacements().len(), 2);
    assert_eq!(plan.replacements()[0].component(), LOADER);
    assert_eq!(
        plan.replacements()[0].authority().relative_path.as_bytes(),
        b"amd_fidelityfx_dx12.dll"
    );
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn missing_local_provider_blocks_loader_update() {
    // Given a lone loader and a complete replacement package.
    let fixture = Fixture::new();
    fixture.write(
        "amd_fidelityfx_loader_dx12.dll",
        &fsr(LOADER, GraphicsApi::Dx12),
    );
    let package = split_package(&fixture, false);
    let before = fixture.snapshot();
    // When preparing the loader.
    let result = fixture.capture().plan(
        &context(),
        &[NativeSelection {
            component: LOADER,
            package: &package,
        }],
    );
    // Then a provider is not silently created.
    assert!(matches!(result, Err(UpscalingError::InvalidComponent)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn missing_package_provider_blocks_entire_split_set() {
    // Given an installed SR+FG split layout but a replacement lacking FG.
    let fixture = Fixture::new();
    write_split(&fixture, true);
    let package = split_package(&fixture, false);
    let before = fixture.snapshot();
    // When the SR provider is requested.
    let result = fixture.capture().plan(
        &context(),
        &[NativeSelection {
            component: PROVIDER,
            package: &package,
        }],
    );
    // Then the installed FG companion cannot be silently left out.
    assert!(matches!(result, Err(UpscalingError::InvalidComponent)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn provider_in_another_directory_does_not_complete_loader_layout() {
    // Given a loader and a provider in different integration directories.
    let fixture = Fixture::new();
    fixture.write(
        "amd_fidelityfx_loader_dx12.dll",
        &fsr(LOADER, GraphicsApi::Dx12),
    );
    fixture.write(
        "Elsewhere/amd_fidelityfx_upscaler_dx12.dll",
        &fsr(PROVIDER, GraphicsApi::Dx12),
    );
    let package = split_package(&fixture, false);
    let before = fixture.snapshot();
    // When planning the split layout.
    let result = fixture.capture().plan(
        &context(),
        &[NativeSelection {
            component: PROVIDER,
            package: &package,
        }],
    );
    // Then package-wide role presence cannot replace local companions.
    assert!(matches!(result, Err(UpscalingError::InvalidComponent)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn monolithic_to_split_layout_change_is_refused() {
    // Given an installed monolithic DLL and a split replacement.
    let fixture = Fixture::new();
    fixture.write("amd_fidelityfx_dx12.dll", &fsr(MONO, GraphicsApi::Dx12));
    let package = split_package(&fixture, false);
    let before = fixture.snapshot();
    // When trying to use split bytes for a monolithic selection.
    let result = fixture.capture().plan(
        &context(),
        &[NativeSelection {
            component: MONO,
            package: &package,
        }],
    );
    // Then layout migration is not invented.
    assert!(matches!(result, Err(UpscalingError::InvalidComponent)));
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn vulkan_package_cannot_replace_dx12_monolithic_api() {
    // Given a DX12 integration and a Vulkan monolithic package.
    let fixture = Fixture::new();
    fixture.write("amd_fidelityfx_dx12.dll", &fsr(MONO, GraphicsApi::Dx12));
    let package = fixture.package(&[("vulkan.dll", fsr(MONO, GraphicsApi::Vulkan))]);
    let before = fixture.snapshot();
    // When the role matches but backend API does not.
    let result = fixture.capture().plan(
        &context(),
        &[NativeSelection {
            component: MONO,
            package: &package,
        }],
    );
    // Then API equality remains structural even with acknowledgment.
    assert!(matches!(result, Err(UpscalingError::InvalidComponent)));
    assert_eq!(fixture.snapshot(), before);
}
