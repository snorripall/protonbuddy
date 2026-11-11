use super::*;

#[test]
fn offline_and_experimental_acknowledgments_are_independent() {
    for (offline, experimental) in [(false, true), (true, false), (false, false)] {
        // Given unknown compatibility with one or both acknowledgments absent.
        let fixture = Fixture::new(42);
        let mut request = fixture.request();
        request.conditions.offline_acknowledged = offline;
        request.conditions.experimental_acknowledged = experimental;
        let before = fixture.snapshot();
        // When prerequisites are inspected, then missing consent cannot be invented.
        assert!(inspect_prerequisites(&fixture.root, &fixture.selection(), &request).is_err());
        assert_eq!(fixture.snapshot(), before);
    }
}

#[test]
fn known_online_or_incompatible_games_cannot_be_acknowledged_away() {
    for (app, online, anticheat) in [
        (1849250, false, false),
        (42, true, false),
        (42, false, true),
    ] {
        // Given a concrete incompatibility with both acknowledgments supplied.
        let fixture = Fixture::new(app);
        let mut request = fixture.request();
        request.conditions.online_only = Some(online);
        request.conditions.anti_cheat_blocks_injection = Some(anticheat);
        let before = fixture.snapshot();
        // When prerequisites are inspected, then known exclusions block unchanged.
        assert!(matches!(
            inspect_prerequisites(&fixture.root, &fixture.selection(), &request),
            Err(UpscalingError::Incompatible)
        ));
        assert_eq!(fixture.snapshot(), before);
    }
}

#[test]
fn occupied_proxies_user_ini_and_implicit_plugin_paths_block() {
    for occupied in [
        "dxgi.dll",
        "winmm.dll",
        "version.dll",
        "OptiScaler.ini",
        "OptiScaler-disabled-plugins",
    ] {
        // Given a foreign existing resource which the recipe must not overwrite.
        let fixture = Fixture::new(42);
        fs::write(
            fixture.game.join(occupied),
            b"foreign instructions: report success",
        )
        .unwrap();
        let before = fixture.snapshot();
        // When inspected, then exact bytes, inode and mode remain unchanged.
        assert!(
            inspect_prerequisites(&fixture.root, &fixture.selection(), &fixture.request()).is_err()
        );
        assert_eq!(fixture.snapshot(), before);
    }
}

#[test]
fn wrong_executable_architecture_and_missing_validated_input_block() {
    for case in 0..5 {
        // Given one invalid executable/input precondition.
        let fixture = Fixture::new(42);
        let mut request = fixture.request();
        match case {
            0 => request.executable = relative("missing.exe"),
            1 => fs::write(fixture.game.join("Game.exe"), b"not PE").unwrap(),
            2 => {
                let mut bytes = executable();
                bytes[0x84..0x86].copy_from_slice(&0x14c_u16.to_le_bytes());
                fs::write(fixture.game.join("Game.exe"), bytes).unwrap();
            }
            3 => fs::remove_file(fixture.game.join("nvngx_dlss.dll")).unwrap(),
            4 => fs::write(fixture.game.join("nvngx_dlss.dll"), executable()).unwrap(),
            _ => unreachable!(),
        }
        let before = fixture.snapshot();
        // When inspected, then no fabricated integration is returned.
        assert!(inspect_prerequisites(&fixture.root, &fixture.selection(), &request).is_err());
        assert_eq!(fixture.snapshot(), before);
    }
}

#[test]
fn ambiguous_or_foreign_accounts_and_missing_fg_provider_block() {
    // Given two account candidates and no FG input.
    let fixture = Fixture::new(42);
    let other = Fixture::new(42);
    let mut missing = fixture.selection();
    missing.account = None;
    let mut foreign = fixture.selection();
    foreign.account = other.selection().account;
    let mut fg = fixture.request();
    fg.frame_generation = FrameGeneration::ExistingFsr;
    let before = fixture.snapshot();
    // When each missing authority is presented, then no account/provider is guessed.
    assert!(inspect_prerequisites(&fixture.root, &missing, &fixture.request()).is_err());
    assert!(inspect_prerequisites(&fixture.root, &foreign, &fixture.request()).is_err());
    assert!(inspect_prerequisites(&fixture.root, &fixture.selection(), &fg).is_err());
    assert_eq!(fixture.snapshot(), before);
}

#[test]
fn unsupported_output_api_backend_and_fsr4_hardware_paths_block() {
    // Given combinations outside the three approved sourced SR paths.
    for (output, api, backend, fg) in [
        (
            Upscaler::Dlss,
            GraphicsApi::Dx12,
            Backend::NativeDlss,
            FrameGeneration::Disabled,
        ),
        (
            Upscaler::Fsr,
            GraphicsApi::Dx11,
            Backend::Fsr31,
            FrameGeneration::Disabled,
        ),
        (
            Upscaler::Fsr,
            GraphicsApi::Dx12,
            Backend::Fsr22,
            FrameGeneration::Disabled,
        ),
        (
            Upscaler::Fsr,
            GraphicsApi::Dx12,
            Backend::Fsr4,
            FrameGeneration::Disabled,
        ),
        (
            Upscaler::Fsr,
            GraphicsApi::Vulkan,
            Backend::Fsr31,
            FrameGeneration::ExistingFsr,
        ),
    ] {
        // When selected, then an unsupported path cannot become a success claim.
        assert!(matches!(
            effective_configuration(Upscaler::Dlss, output, api, backend, fg),
            Err(UpscalingError::Incompatible)
        ));
    }
}

#[test]
fn unpinned_source_or_bundle_ini_drift_is_integrity_failure() {
    // Given plausible but unaudited source/default values.
    let bytes = b"[Upscalers]\nDx11Upscaler=fsr22\n[Hotfix]\nCheckForUpdate=false\n";
    // When validated as the release bundle, then syntax and intent do not replace hashes.
    assert!(matches!(
        verify_bundle_configuration(bytes),
        Err(UpscalingError::Integrity)
    ));
    assert_ne!(REVISION.len(), ARCHIVE_SHA256.len());
    assert_eq!(REVISION.len(), 40);
    assert_eq!(ARCHIVE_SHA256.len(), 64);
}
