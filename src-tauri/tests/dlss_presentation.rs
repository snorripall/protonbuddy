use protonbuddy_lib::dlss::{
    DlssFeature, DlssInfo, DlssLibrary, DlssMode,
    gpu::GpuProfile,
    presentation::{Generation, ReleaseChoice, generation},
};

#[test]
fn installed_choice_requires_all_copies_to_match_its_generation() {
    // Given copies in normal/development directories, including mixed or unknown versions.
    let choice = ReleaseChoice {
        package_id: "test-dlss-four".to_owned(),
        feature: DlssFeature::SuperResolution,
        generation: Generation::Four,
        version: "310.4.0.0".to_owned(),
    };
    let cases: &[(&[Option<&str>], bool)] = &[
        (&[], false),
        (&[Some("310.2.1.0")], true),
        (&[Some("310.2.1.0"), Some("310.4.0.0")], true),
        (&[Some("310.2.1.0"), Some("3.1.30.0")], false),
        (&[Some("310.2.1.0"), None], false),
        (&[Some("310.99.0.0")], false),
    ];
    for (versions, expected) in cases {
        let info = DlssInfo {
            libraries: versions
                .iter()
                .enumerate()
                .map(|(index, version)| DlssLibrary {
                    feature: DlssFeature::SuperResolution,
                    path: format!("{index}/nvngx_dlss.dll"),
                    version: version.map(str::to_owned),
                })
                .collect(),
            ..Default::default()
        };
        // When the picker reconstructs its installed generation after reopening.
        let installed = choice.is_installed(&info);
        // Then a single matching copy cannot hide an unchanged or unreadable copy.
        assert_eq!(installed, *expected, "{versions:?}");
    }
}

#[test]
fn installed_choice_does_not_use_another_features_version() {
    // Given only a reconstruction DLL matching the upscaler choice's generation.
    let info = DlssInfo {
        libraries: vec![DlssLibrary {
            feature: DlssFeature::RayReconstruction,
            path: "nvngx_dlssd.dll".to_owned(),
            version: Some("310.2.1.0".to_owned()),
        }],
        ..Default::default()
    };
    let choice = ReleaseChoice {
        package_id: "test-dlss-four".to_owned(),
        feature: DlssFeature::SuperResolution,
        generation: Generation::Four,
        version: "310.4.0.0".to_owned(),
    };
    // When the upscaler generation is reconstructed.
    let installed = choice.is_installed(&info);
    // Then another feature does not make the upscaler appear installed.
    assert!(!installed);
}

#[test]
fn maps_verified_releases_by_component_not_dll_major() {
    // Given SDK releases whose DLL major is not the marketing generation.
    let cases = [
        (
            "3.1.30.0",
            DlssFeature::SuperResolution,
            Some(Generation::Three),
        ),
        (
            "3.7.20.0",
            DlssFeature::SuperResolution,
            Some(Generation::ThreePointFive),
        ),
        (
            "310.2.1.0",
            DlssFeature::SuperResolution,
            Some(Generation::Four),
        ),
        (
            "310.7.0.0",
            DlssFeature::SuperResolution,
            Some(Generation::FourPointFive),
        ),
        (
            "310.7.0.0",
            DlssFeature::RayReconstruction,
            Some(Generation::Four),
        ),
        (
            "310.9.1.0",
            DlssFeature::RayReconstruction,
            Some(Generation::FourPointFive),
        ),
        (
            "310.9.1.0",
            DlssFeature::FrameGeneration,
            Some(Generation::FourPointFive),
        ),
        ("310.99.0.0", DlssFeature::SuperResolution, None),
        ("5.0.0.0", DlssFeature::SuperResolution, None),
        ("310.9.1.2", DlssFeature::SuperResolution, None),
        ("invalid", DlssFeature::SuperResolution, None),
    ];
    for (version, feature, expected) in cases {
        // When the presentation mapping is resolved.
        let actual = generation(version, feature);
        // Then unknown future and modified builds are never advertised as a generation.
        assert_eq!(actual, expected, "{version}: {feature:?}");
    }
}

#[test]
fn separates_mixed_component_generations() {
    // Given an older upscaler and a newer reconstruction library.
    let mut info = DlssInfo {
        libraries: vec![
            DlssLibrary {
                feature: DlssFeature::SuperResolution,
                path: "nvngx_dlss.dll".to_owned(),
                version: Some("310.2.1.0".to_owned()),
            },
            DlssLibrary {
                feature: DlssFeature::RayReconstruction,
                path: "nvngx_dlssd.dll".to_owned(),
                version: Some("310.9.1.0".to_owned()),
            },
        ],
        ..Default::default()
    };
    // When another upscaler with a different generation is discovered.
    info.libraries.push(DlssLibrary {
        feature: DlssFeature::SuperResolution,
        path: "bin/nvngx_dlss.dll".to_owned(),
        version: Some("3.1.30.0".to_owned()),
    });
    // Then the underlying per-copy generations remain distinct.
    let generations = info
        .libraries
        .iter()
        .filter_map(|library| generation(library.version.as_deref()?, library.feature))
        .collect::<Vec<_>>();
    assert_eq!(
        generations,
        vec![
            Generation::Four,
            Generation::FourPointFive,
            Generation::Three
        ]
    );
}

#[test]
fn recommends_only_verified_rtx_hardware_features() {
    // Given physical GPUs rather than the app's software Vulkan renderer.
    let cases = [
        (
            "NVIDIA GeForce RTX 3080",
            DlssFeature::SuperResolution,
            Some(Generation::Four),
            Some(true),
        ),
        (
            "NVIDIA GeForce RTX 3080",
            DlssFeature::FrameGeneration,
            None,
            Some(false),
        ),
        (
            "NVIDIA GeForce RTX 3080",
            DlssFeature::RayReconstruction,
            None,
            Some(true),
        ),
        (
            "NVIDIA GeForce RTX 4080",
            DlssFeature::SuperResolution,
            Some(Generation::FourPointFive),
            Some(true),
        ),
        (
            "NVIDIA GeForce RTX 5090",
            DlssFeature::FrameGeneration,
            Some(Generation::FourPointFive),
            Some(true),
        ),
        (
            "NVIDIA GeForce GTX 1080",
            DlssFeature::SuperResolution,
            None,
            None,
        ),
        ("llvmpipe", DlssFeature::SuperResolution, None, None),
        (
            "Multiple NVIDIA GPUs detected",
            DlssFeature::FrameGeneration,
            None,
            None,
        ),
    ];
    for (name, feature, recommendation, supported) in cases {
        // When recommendations are assessed.
        let gpu = GpuProfile::from_name(name.to_owned());
        // Then unsupported and unknown GPUs are not treated as RTX capabilities.
        assert_eq!(
            (gpu.recommended(feature), gpu.supports(feature)),
            (recommendation, supported)
        );
    }
}

#[test]
fn legacy_cache_does_not_invent_a_quality_mode() {
    // Given a cache entry created before quality-mode detection.
    let json = r#"{"scan":"complete","libraries":[],"super_resolution":"enabled",
        "frame_generation":"unknown","ray_reconstruction":"unknown","settings_source":null}"#;
    // When old cache metadata is loaded.
    let info: DlssInfo = serde_json::from_str(json).unwrap();
    // Then enabled support does not imply Quality or a model preset.
    assert_eq!(info.mode, DlssMode::Unknown);
}

#[test]
fn selectable_families_use_real_catalog_packages_and_latest_verified_members() {
    // Given the shipped integrity-checked catalog.
    let catalog = protonbuddy_lib::upscaling::artifacts::catalog().unwrap();
    // When picker choices are grouped by feature and marketing family.
    let choices = protonbuddy_lib::dlss::presentation::choices().unwrap();
    // Then every selection is a real matching package, and SR offers distinct generations.
    for choice in &choices {
        let package = catalog
            .packages
            .iter()
            .find(|package| package.id == choice.package_id)
            .unwrap();
        assert!(package.members.iter().any(|member| {
            member.file_version.as_ref() == Some(&choice.version)
                && member.component
                    == Some(protonbuddy_lib::dlss::presentation::component(
                        choice.feature,
                    ))
        }));
    }
    let sr = choices
        .iter()
        .filter(|choice| choice.feature == DlssFeature::SuperResolution)
        .map(|choice| (choice.generation, choice.version.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        sr,
        vec![
            (Generation::Three, "3.1.30.0"),
            (Generation::Four, "310.4.0.0"),
            (Generation::FourPointFive, "310.9.1.0"),
        ]
    );
}
