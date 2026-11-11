use super::*;

/// Return every effective owned override over the audited bundled defaults.
/// FSR4 has no approved pinned Linux profile/hardware evidence, so is blocked.
/// # Errors
/// Refuses unsupported output/backend/API or a missing audited key.
pub fn effective_configuration(
    input: Upscaler,
    output: Upscaler,
    api: GraphicsApi,
    backend: Backend,
    fg: FrameGeneration,
) -> Result<BTreeMap<String, BTreeMap<String, String>>, UpscalingError> {
    match (output, api, backend) {
        (Upscaler::Fsr, GraphicsApi::Dx11, Backend::Fsr22)
        | (Upscaler::Fsr, GraphicsApi::Dx12 | GraphicsApi::Vulkan, Backend::Fsr31) => {}
        _ => return Err(UpscalingError::Incompatible),
    }
    if fg == FrameGeneration::ExistingFsr && api != GraphicsApi::Dx12 {
        return Err(UpscalingError::Incompatible);
    }
    let package = bundle::pinned()?;
    let mut values: BTreeMap<String, BTreeMap<String, String>> = serde_json::from_value(
        package
            .configuration
            .as_ref()
            .and_then(|value| value.get("values"))
            .cloned()
            .ok_or(UpscalingError::Integrity)?,
    )
    .map_err(|_| UpscalingError::Integrity)?;
    let mut set = |section: &str, key: &str, value: &str| -> Result<(), UpscalingError> {
        *values
            .get_mut(section)
            .and_then(|keys| keys.get_mut(key))
            .ok_or(UpscalingError::Integrity)? = value.to_owned();
        Ok(())
    };
    for key in [
        "EnableXeSSInputs",
        "EnableFsr2Inputs",
        "UseFsr2Inputs",
        "UseFsr2Dx11Inputs",
        "UseFsr2VulkanInputs",
        "EnableFsr3Inputs",
        "UseFsr3Inputs",
        "EnableHotSwapping",
        "Fsr2Pattern",
        "Fsr3Pattern",
    ] {
        set("Inputs", key, "false")?;
    }
    set(
        "Inputs",
        "EnableDlssInputs",
        boolean(input == Upscaler::Dlss),
    )?;
    set(
        "Inputs",
        "EnableFfxInputs",
        boolean(input == Upscaler::Fsr || fg == FrameGeneration::ExistingFsr),
    )?;
    set(
        "Inputs",
        "UseFfxInputs",
        boolean(input == Upscaler::Fsr || fg == FrameGeneration::ExistingFsr),
    )?;
    set("Upscalers", "Dx11Upscaler", "fsr22")?;
    set("Upscalers", "Dx12Upscaler", "fsr31")?;
    set("Upscalers", "VulkanUpscaler", "fsr31")?;
    set("FSR", "UpscalerIndex", "1")?;
    set("FSR", "FGIndex", "1")?;
    for key in ["Fsr4Update", "Fsr4ForceEnableInt8", "FsrAgilitySDKUpgrade"] {
        set("FSR", key, "false")?;
    }
    set("FSR", "Fsr4DoNotLoadAmdxc64", "true")?;
    set(
        "FrameGen",
        "Enabled",
        boolean(fg == FrameGeneration::ExistingFsr),
    )?;
    let fg_name = match fg {
        FrameGeneration::Disabled => "nofg",
        FrameGeneration::ExistingFsr => "fsrfg",
    };
    set("FrameGen", "FGInput", fg_name)?;
    set("FrameGen", "FGOutput", fg_name)?;
    set(
        "Menu",
        "OverlayMenu",
        boolean(fg == FrameGeneration::ExistingFsr),
    )?;
    for key in [
        "StreamlineSpoofing",
        "Dxgi",
        "DxgiFactoryWrapping",
        "Vulkan",
        "VulkanExtensionSpoofing",
        "SpoofHAGS",
        "D3DFeatureLevel",
        "UEIntelAtomics",
        "Registry",
        "User32",
    ] {
        set("Spoofing", key, "false")?;
    }
    set("NvApi", "OverrideNvapiDll", "false")?;
    set("NvApi", "DisableFlipMetering", "false")?;
    set("NvApi", "DontUseFakenvapiForXeLLOnNvidia", "true")?;
    for key in ["LoadAsiPlugins", "LoadSpecialK", "LoadReshade"] {
        set("Plugins", key, "false")?;
    }
    // Same-filename proxy plugins have no enable switch in this pinned release.
    // Planning binds this explicit directory's absence, rather than trusting auto.
    set("Plugins", "Path", ".\\OptiScaler-disabled-plugins\\")?;
    for key in [
        "LogToFile",
        "LogToConsole",
        "LogToNGX",
        "LogToDebug",
        "OpenConsole",
        "LogAsync",
    ] {
        set("Log", key, "false")?;
    }
    set("Hotfix", "CheckForUpdate", "false")?;
    set("DLSS", "Enabled", "false")?;
    set("Libraries", "OptiDllPath", ".\\")?;
    Ok(values)
}

fn boolean(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

pub(super) fn encode(values: &BTreeMap<String, BTreeMap<String, String>>) -> Vec<u8> {
    let mut text = String::new();
    for (section, keys) in values {
        text.push_str(&format!("[{section}]\r\n"));
        for (key, value) in keys {
            text.push_str(&format!("{key}={value}\r\n"));
        }
    }
    text.into_bytes()
}
