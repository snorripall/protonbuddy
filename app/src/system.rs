use crate::hardware;
use crate::models::SystemInfo;
use std::collections::HashMap;
use std::process::Command;

pub mod vram;

#[derive(Debug)]
pub struct ParameterInfo {
    pub description: String,
    pub optimal_for: Vec<String>,
    pub requirements: Vec<String>,
}

pub fn get_parameter_descriptions() -> HashMap<&'static str, ParameterInfo> {
    let mut descriptions = HashMap::new();

    descriptions.insert(
        "gamemoderun",
        ParameterInfo {
            description: "GameMode integration that optimizes system performance for gaming by adjusting CPU governor and I/O priority".to_string(),
            optimal_for: vec!["All games".to_string(), "Performance-critical applications".to_string()],
            requirements: vec!["gamemoded service running".to_string()],
        },
    );

    descriptions.insert(
        "mangohud",
        ParameterInfo {
            description: "Vulkan/OpenGL overlay for monitoring FPS, CPU/GPU usage, temperatures, and other system metrics".to_string(),
            optimal_for: vec!["Performance testing".to_string(), "Debugging".to_string(), "Benchmarking".to_string()],
            requirements: vec!["Vulkan or OpenGL game".to_string(), "mangohud installed".to_string()],
        },
    );

    descriptions.insert(
        "PROTON_USE_WINED3D",
        ParameterInfo {
            description: "Forces Proton to use OpenGL instead of Vulkan, useful for games with Vulkan compatibility issues".to_string(),
            optimal_for: vec!["Games with Vulkan driver issues".to_string(), "Older DirectX games".to_string()],
            requirements: vec!["Proton".to_string(), "OpenGL drivers".to_string()],
        },
    );

    descriptions.insert(
        "PROTON_NO_ESYNC",
        ParameterInfo {
            description: "Disables esync for compatibility with systems that don't support it"
                .to_string(),
            optimal_for: vec!["Systems without esync support".to_string()],
            requirements: vec!["Proton".to_string()],
        },
    );

    descriptions.insert(
        "__GL_SHADER_DISK_CACHE=1",
        ParameterInfo {
            description: "Enables OpenGL shader disk caching to improve loading times".to_string(),
            optimal_for: vec![
                "OpenGL games".to_string(),
                "Games with complex shaders".to_string(),
            ],
            requirements: vec!["OpenGL drivers".to_string()],
        },
    );

    descriptions
}

pub fn is_package_installed_generic(pkg: &str) -> bool {
    Command::new("which")
        .arg(pkg)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn get_system_info() -> SystemInfo {
    let has_gamemode = is_package_installed_generic("gamemoded");
    let has_mangohud = is_package_installed_generic("mangohud");
    let hw = hardware::detect_hardware();
    SystemInfo {
        has_gamemode,
        has_mangohud,
        cpu_brand: hw.cpu_brand,
        ram_total_bytes: hw.ram_total_bytes,
        distro: hw.distro,
        kernel_version: hw.kernel_version,
        gpu: hw.gpu.as_ref().map(|gpu| gpu.pci_id.clone()),
        gpu_vendor: hw.gpu.as_ref().map(|gpu| gpu.vendor.clone()),
        gpu_driver: hw.gpu.as_ref().map(|gpu| gpu.driver.clone()),
        gpu_driver_version: hw.gpu.as_ref().map(|gpu| gpu.driver_version.clone()),
        compositor: crate::compat_facts::detect_compositor(),
    }
}

pub fn get_optimal_configurations(system_info: &SystemInfo) -> Vec<(&'static str, String)> {
    let mut configs = Vec::new();

    // Always recommend GameMode if available
    if system_info.has_gamemode {
        configs.push(("gamemoderun", "gamemoderun %command%".to_string()));
    }

    // Recommend MangoHUD for monitoring if available
    if system_info.has_mangohud {
        configs.push(("mangohud", "mangohud %command%".to_string()));
    }

    // General OpenGL optimizations
    configs.push((
        "__GL_SHADER_DISK_CACHE",
        "__GL_SHADER_DISK_CACHE=1 %command%".to_string(),
    ));

    // Vulkan optimizations for AMD GPUs (common in Linux gaming)
    configs.push(("RADV_PERFTEST", "RADV_PERFTEST=all %command%".to_string()));

    configs
}
