use super::*;

pub(super) fn populate_mixed(root: &Path) -> Vec<(String, ComponentKind, u16)> {
    let rows = [
        ("NVNGX_DLSS.DLL", ComponentKind::DlssSuperResolution, true),
        ("nvngx_dlss.dll", ComponentKind::DlssSuperResolution, false),
        (
            "backup/nvngx_dlss.dll",
            ComponentKind::DlssSuperResolution,
            true,
        ),
        ("nvngx_dlssg.dll", ComponentKind::DlssFrameGeneration, true),
        (
            "nvngx_dlssd.dll",
            ComponentKind::DlssRayReconstruction,
            true,
        ),
        (
            "amd_fidelityfx_dx12.dll",
            ComponentKind::FsrMonolithicApi,
            true,
        ),
        (
            "amd_fidelityfx_vk.dll",
            ComponentKind::FsrMonolithicApi,
            false,
        ),
        (
            "amd_fidelityfx_loader_dx12.dll",
            ComponentKind::FsrLoader,
            true,
        ),
        (
            "amd_fidelityfx_upscaler_dx12.dll",
            ComponentKind::FsrUpscalerProvider,
            true,
        ),
        (
            "amd_fidelityfx_framegeneration_dx12.dll",
            ComponentKind::FsrFrameGenerationProvider,
            true,
        ),
        (
            "legacy/ffx_fsr2_api_x64.dll",
            ComponentKind::FsrLegacyCandidate,
            true,
        ),
        (
            "legacy/ffx_fsr3_custom.dll",
            ComponentKind::FsrSharedCandidate,
            false,
        ),
        (
            "amd_fidelityfx_denoiser_dx12.dll",
            ComponentKind::OtherAmdEffect,
            true,
        ),
    ];
    let mut expected = Vec::new();
    for (path, kind, wide) in rows {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        fs::write(
            &path,
            common::versioned_export_dll(wide, &["ffxCreateContext"], name),
        )
        .unwrap();
        expected.push((
            path.strip_prefix(root)
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned(),
            kind,
            if wide { 0x8664 } else { 0x14c },
        ));
    }
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    expected
}

#[test]
fn mixed_inventory_keeps_exact_components_versions_and_case_variants() {
    // Given both DLSS and old/modern FSR layouts with duplicate SR filenames.
    let root = TempDir::new().unwrap();
    let expected = populate_mixed(root.path());

    // When the installed inventory is inspected once.
    let result = inspect::scan(root.path());

    // Then every candidate has its measured Machine/FileVersion, not marketing claims.
    assert_eq!(result.inventory.scan, ScanCompleteness::Complete);
    assert_eq!(result.inventory.libraries.len(), expected.len());
    for (library, (path, component, machine)) in result.inventory.libraries.iter().zip(expected) {
        assert_eq!(library.relative_display_path, path);
        assert_eq!(library.component, component);
        assert_eq!(library.machine, Some(machine));
        assert_eq!(library.file_version.as_deref(), Some("3.7.20.0"));
        assert_eq!(library.managed, InstallationState::Unknown);
        assert!(
            library
                .evidence
                .contains(&InspectionEvidence::OriginalFilename(
                    Path::new(&path)
                        .file_name()
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .to_owned()
                ))
        );
        assert!(
            library
                .evidence
                .contains(&InspectionEvidence::PeExports(vec![
                    "ffxCreateContext".into()
                ]))
        );
        assert_eq!(
            library.sha256,
            Some(Sha256Digest::of_bytes(
                &fs::read(root.path().join(&path)).unwrap()
            ))
        );
        let candidate = result.candidate(&library.id).unwrap();
        assert_eq!(
            candidate.authority.relative_path.as_bytes(),
            path.as_bytes()
        );
    }
    let ids: std::collections::HashSet<_> = result
        .inventory
        .libraries
        .iter()
        .map(|row| &row.id.0)
        .collect();
    assert_eq!(ids.len(), result.inventory.libraries.len());
    assert_eq!(result.inventory.embedded_fsr, EmbeddedFsr::Unknown);
    assert_eq!(result.inventory.saved_selection, SavedSelection::Unknown);
    assert_eq!(result.inventory.runtime, RuntimeObservation::NotObserved);
    assert_eq!(result.dlss(), dlss::detect(root.path()));
}

#[test]
fn no_replaceable_fsr_files_does_not_mean_embedded_fsr_absent() {
    // Given a readable game with only unrelated libraries.
    let root = TempDir::new().unwrap();
    fs::write(root.path().join("unrelated.dll"), b"unrelated").unwrap();

    // When no replaceable FSR candidate is found.
    let result = inspect::scan(root.path());

    // Then embedded support remains unknown and missing roots are unavailable.
    assert_eq!(result.inventory.scan, ScanCompleteness::Complete);
    assert!(result.inventory.libraries.is_empty());
    assert_eq!(result.inventory.embedded_fsr, EmbeddedFsr::Unknown);
    assert_eq!(
        inspect::scan(&root.path().join("missing")).inventory.scan,
        ScanCompleteness::Unavailable
    );
}
