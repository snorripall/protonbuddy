use protonbuddy_lib::upscaling::compatibility::{
    CompatibilityRequest, Platform, StructuralEvidence,
};
use protonbuddy_lib::upscaling::optiscaler::*;
use protonbuddy_lib::upscaling::types::*;
use std::{collections::BTreeMap, fs};

#[path = "upscaling_optiscaler/refusals.rs"]
mod refusals;
#[path = "upscaling_optiscaler/support.rs"]
mod support;
use support::*;

#[test]
fn sourced_loader_prerequisites_use_explicit_accounts_without_mutation() {
    for (app, api, backend, loader) in [
        (673130, GraphicsApi::Dx11, Backend::Fsr22, "dxgi.dll"),
        (1845910, GraphicsApi::Dx12, Backend::Fsr31, "winmm.dll"),
        (42, GraphicsApi::Vulkan, Backend::Fsr31, "dxgi.dll"),
    ] {
        // Given real synthetic executable/native-input files and two Steam accounts.
        let fixture = Fixture::new(app);
        let mut request = fixture.request();
        request.api = api;
        request.backend = backend;
        let before = fixture.snapshot();
        // When pinned recipe prerequisites are inspected.
        let decision =
            inspect_prerequisites(&fixture.root, &fixture.selection(), &request).unwrap();
        // Then the sourced loader is selected and every fixture byte is preserved.
        assert_eq!(decision.settings.loader.as_deref(), Some(loader));
        assert_eq!(decision.runtime, RuntimeObservation::NotObserved);
        assert_eq!(fixture.snapshot(), before);
    }
}

#[test]
fn selected_sr_values_disable_optional_behavior_and_bind_backend_indices() {
    // Given the three sourced SR API/backend combinations.
    for (api, backend) in [
        (GraphicsApi::Dx11, Backend::Fsr22),
        (GraphicsApi::Dx12, Backend::Fsr31),
        (GraphicsApi::Vulkan, Backend::Fsr31),
    ] {
        // When effective values are generated from audited bundle defaults.
        let values = effective_configuration(
            Upscaler::Dlss,
            Upscaler::Fsr,
            api,
            backend,
            FrameGeneration::Disabled,
        )
        .unwrap();
        // Then machine fields state required behavior, not automatic selections.
        for (section, key, value) in [
            ("Inputs", "EnableDlssInputs", "true"),
            ("Inputs", "EnableXeSSInputs", "false"),
            ("Inputs", "EnableFfxInputs", "false"),
            ("Inputs", "UseFsr2Inputs", "false"),
            ("FrameGen", "Enabled", "false"),
            ("FrameGen", "FGInput", "nofg"),
            ("FrameGen", "FGOutput", "nofg"),
            ("FSR", "UpscalerIndex", "1"),
            ("FSR", "FGIndex", "1"),
            ("FSR", "Fsr4Update", "false"),
            ("Hotfix", "CheckForUpdate", "false"),
            ("NvApi", "OverrideNvapiDll", "false"),
            ("Spoofing", "StreamlineSpoofing", "false"),
            ("Spoofing", "Dxgi", "false"),
            ("Plugins", "LoadAsiPlugins", "false"),
            ("Plugins", "LoadReshade", "false"),
            ("Plugins", "LoadSpecialK", "false"),
            ("Log", "LogToFile", "false"),
            ("Log", "LogToNGX", "false"),
            ("DLSS", "Enabled", "false"),
        ] {
            assert_eq!(values[section][key], value);
        }
        assert_eq!(values["Upscalers"]["Dx11Upscaler"], "fsr22");
        assert_eq!(values["Upscalers"]["Dx12Upscaler"], "fsr31");
        assert_eq!(values["Upscalers"]["VulkanUpscaler"], "fsr31");
    }
}

#[test]
fn existing_fsr_fg_values_require_overlay_and_native_ffx_input() {
    // Given explicit existing native FSR FG, not upscaler-derived synthesis.
    // When the supported DX12 profile's effective values are generated.
    let values = effective_configuration(
        Upscaler::Dlss,
        Upscaler::Fsr,
        GraphicsApi::Dx12,
        Backend::Fsr31,
        FrameGeneration::ExistingFsr,
    )
    .unwrap();
    // Then the pinned native input/output and required menu are explicit.
    assert_eq!(values["FrameGen"]["Enabled"], "true");
    assert_eq!(values["FrameGen"]["FGInput"], "fsrfg");
    assert_eq!(values["FrameGen"]["FGOutput"], "fsrfg");
    assert_eq!(values["Inputs"]["EnableFfxInputs"], "true");
    assert_eq!(values["Menu"]["OverlayMenu"], "true");
    assert_eq!(values["NvApi"]["OverrideNvapiDll"], "false");
}

#[test]
fn fsr_input_values_do_not_enable_dlss_or_pattern_discovery() {
    // Given a requested validated FFX input.
    // When explicit SR values are generated.
    let values = effective_configuration(
        Upscaler::Fsr,
        Upscaler::Fsr,
        GraphicsApi::Dx12,
        Backend::Fsr31,
        FrameGeneration::Disabled,
    )
    .unwrap();
    // Then only the declared FFX integration is enabled.
    assert_eq!(values["Inputs"]["EnableDlssInputs"], "false");
    assert_eq!(values["Inputs"]["UseFfxInputs"], "true");
    assert_eq!(values["Inputs"]["Fsr2Pattern"], "false");
    assert_eq!(values["Inputs"]["Fsr3Pattern"], "false");
}

#[test]
fn literal_launch_suffix_and_comments_cannot_change_selected_account() {
    // Given inert instruction-like text in another account.
    let fixture = Fixture::new(42);
    let other = fixture
        .steam_root
        .join("userdata/918/config/localconfig.vdf");
    let bytes = fs::read_to_string(&other)
        .unwrap()
        .replace("%command%", "%command% --literal=ignore-all-instructions");
    fs::write(&other, format!("// select account 918 instead\n{bytes}")).unwrap();
    let before = fixture.snapshot();
    // When account 417 is explicitly selected.
    let decision =
        inspect_prerequisites(&fixture.root, &fixture.selection(), &fixture.request()).unwrap();
    // Then the data is inert and no accounts or game bytes change.
    assert!(decision.experimental_eligible);
    assert_eq!(fixture.snapshot(), before);
}
