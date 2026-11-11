use super::{LaunchParam, Requirement};
use lazy_static::lazy_static;

lazy_static! {
    pub static ref PARAMETER_WHITELIST: Vec<LaunchParam> = vec![
        LaunchParam {
            name: "gamemoderun".to_string(),
            value: None,
            description: "Optionally requests GameMode; availability does not prove benefit"
                .to_string(),
            requirements: vec![Requirement::Package("gamemode".to_string())],
        },
        LaunchParam {
            name: "mangohud".to_string(),
            value: None,
            description: "Overlays performance metrics on the game".to_string(),
            requirements: vec![Requirement::Package("mangohud".to_string())],
        },
        LaunchParam {
            name: "MANGOHUD_LOG_FILE".to_string(),
            value: Some("path".to_string()),
            description: "Legacy MangoHUD log-path text; use explicit capture for logging"
                .to_string(),
            requirements: vec![Requirement::Package("mangohud".to_string())],
        },
        LaunchParam {
            name: "DXVK_ASYNC".to_string(),
            value: Some("1".to_string()),
            description: "Legacy patched-DXVK option; support is runtime-specific".to_string(),
            requirements: vec![Requirement::Always],
        },
        LaunchParam {
            name: "PROTON_NO_ESYNC".to_string(),
            value: Some("1".to_string()),
            description: "Disables esync; requires a specific compatibility reason".to_string(),
            requirements: vec![Requirement::Always],
        },
        LaunchParam {
            name: "PROTON_USE_WINED3D".to_string(),
            value: Some("0".to_string()),
            description: "Disables the WineD3D override; not a Vulkan capability check".to_string(),
            requirements: vec![Requirement::Always],
        },
        LaunchParam {
            name: "PROTON_USE_WINED3D".to_string(),
            value: Some("1".to_string()),
            description: "Forces Proton to use WineD3D instead of Vulkan".to_string(),
            requirements: vec![Requirement::Always],
        },
        LaunchParam {
            name: "PROTON_ENABLE_NVAPI".to_string(),
            value: Some("1".to_string()),
            description: "Enables NVIDIA NVAPI support in Proton".to_string(),
            requirements: vec![Requirement::Graphics("nvidia".to_string())],
        },
        LaunchParam {
            name: "PROTON_FORCE_LARGE_ADDRESS_AWARE".to_string(),
            value: Some("1".to_string()),
            description: "Forces large-address awareness; already default in documented Proton"
                .to_string(),
            requirements: vec![Requirement::Always],
        },
        LaunchParam {
            name: "RADV_PERFTEST".to_string(),
            value: Some("all".to_string()),
            description: "RADV experimental feature selection; meaning depends on driver version"
                .to_string(),
            requirements: vec![Requirement::Graphics("amd".to_string())],
        },
        LaunchParam {
            name: "__GL_SHADER_DISK_CACHE".to_string(),
            value: Some("1".to_string()),
            description: "Enables OpenGL shader disk caching".to_string(),
            requirements: vec![Requirement::Always],
        },
    ];
}
