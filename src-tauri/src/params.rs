use crate::models::SystemInfo;
use lazy_static::lazy_static;
use serde::Serialize;

#[derive(Debug, Clone)]
pub struct LaunchParam {
    pub name: String,
    pub value: Option<String>,
    pub description: String,
    pub requirements: Vec<Requirement>,
}

#[derive(Debug, Clone)]
pub enum Requirement {
    Distro(String),
    Graphics(String),
    Package(String),
    GameId(u32),
    Always,
}

impl LaunchParam {
    pub fn is_applicable(&self, system_info: &SystemInfo, distro: &str, game_id: u32) -> bool {
        for req in &self.requirements {
            match req {
                Requirement::Distro(d) if d != distro => return false,
                Requirement::Graphics(g) if !self.check_graphics(g, system_info) => return false,
                Requirement::Package(p) if !self.check_package(p, system_info) => return false,
                Requirement::GameId(id) if *id != game_id => return false,
                _ => {},
            }
        }
        true
    }

    fn check_graphics(&self, required: &str, system_info: &SystemInfo) -> bool {
        system_info
            .gpu_vendor
            .as_deref()
            .map(|vendor| vendor.eq_ignore_ascii_case(required))
            .unwrap_or(false)
    }

    fn check_package(&self, package: &str, system_info: &SystemInfo) -> bool {
        match package {
            "gamemode" => system_info.has_gamemode,
            "mangohud" => system_info.has_mangohud,
            _ => false,
        }
    }
}

lazy_static! {
    pub static ref PARAMETER_WHITELIST: Vec<LaunchParam> = vec![
        LaunchParam {
            name: "gamemoderun".to_string(),
            value: None,
            description: "Runs the game with GameMode for improved performance".to_string(),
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
            description: "Specifies log file for MangoHUD data".to_string(),
            requirements: vec![Requirement::Package("mangohud".to_string())],
        },
        LaunchParam {
            name: "DXVK_ASYNC".to_string(),
            value: Some("1".to_string()),
            description: "Enables asynchronous DXVK shader compilation".to_string(),
            requirements: vec![Requirement::Always],
        },
        LaunchParam {
            name: "PROTON_NO_ESYNC".to_string(),
            value: Some("1".to_string()),
            description: "Disables esync for compatibility".to_string(),
            requirements: vec![Requirement::Always],
        },
        LaunchParam {
            name: "PROTON_USE_WINED3D".to_string(),
            value: Some("0".to_string()),
            description: "Forces Proton to use WineD3D (0 = disabled)".to_string(),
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
            description: "Allows 32-bit games to use more than 2GB of RAM".to_string(),
            requirements: vec![Requirement::Always],
        },
        LaunchParam {
            name: "RADV_PERFTEST".to_string(),
            value: Some("all".to_string()),
            description: "Enables all RADV performance experiments for AMD GPUs".to_string(),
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

pub fn parse_launch_options(options: &str) -> Vec<String> {
    let mut params = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;

    for ch in options.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ' ' if !in_quotes => {
                if !current.is_empty() {
                    params.push(current.clone());
                    current.clear();
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        params.push(current);
    }
    params
}

pub fn breakdown_launch_options(options: &str, system_info: &SystemInfo, distro: &str, game_id: u32) -> Vec<LaunchParam> {
    let parsed = parse_launch_options(options);
    let mut breakdown = Vec::new();

    for param_str in parsed {
        if param_str == "%command%" {
            continue; // Skip the command placeholder
        }

        // Try to match against whitelist
        if let Some(param) = PARAMETER_WHITELIST.iter().find(|p| param_str.starts_with(&p.name)) {
            if param.is_applicable(system_info, distro, game_id) {
                breakdown.push(param.clone());
            }
        } else {
            // Unknown parameter, add as is
            breakdown.push(LaunchParam {
                name: param_str.clone(),
                value: None,
                description: "Custom parameter".to_string(),
                requirements: vec![Requirement::Always],
            });
        }
    }

    breakdown
}

pub fn suggest_optimal_params(game_id: u32, system_info: &SystemInfo, distro: &str) -> Vec<String> {
    let mut suggestions = Vec::new();

    for param in PARAMETER_WHITELIST.iter() {
        if param.is_applicable(system_info, distro, game_id) {
            let param_str = if let Some(val) = &param.value {
                format!("{}={}", param.name, val)
            } else {
                param.name.clone()
            };
            suggestions.push(param_str);
        }
    }

    suggestions
}

pub const WHITELIST_VERSION: u32 = 3;
pub const ARGS_ALLOWLIST_PREFIXES: &[&str] = &["--", "-"];
pub const MAX_ARGS: usize = 32;

#[derive(Serialize)]
pub struct WhitelistExport {
    pub version: u32,
    pub wrappers: Vec<String>,
    pub env_vars: Vec<String>,
    pub args_allowlist_prefixes: Vec<String>,
    pub max_args: usize,
}

/// Serializes the canonical parameter whitelist into the `whitelist.json` shape.
pub fn export_whitelist() -> WhitelistExport {
    let mut wrappers = Vec::new();
    let mut env_vars = Vec::new();

    for param in PARAMETER_WHITELIST.iter() {
        let target = if param.value.is_none() {
            &mut wrappers
        } else {
            &mut env_vars
        };
        if !target.contains(&param.name) {
            target.push(param.name.clone());
        }
    }

    WhitelistExport {
        version: WHITELIST_VERSION,
        wrappers,
        env_vars,
        args_allowlist_prefixes: ARGS_ALLOWLIST_PREFIXES.iter().map(|s| s.to_string()).collect(),
        max_args: MAX_ARGS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_system_info(
        gpu_vendor: Option<&str>,
        has_gamemode: bool,
        has_mangohud: bool,
    ) -> SystemInfo {
        SystemInfo {
            has_gamemode,
            has_mangohud,
            cpu_brand: "test".to_string(),
            ram_total_bytes: 0,
            distro: "arch".to_string(),
            kernel_version: "1".to_string(),
            gpu: None,
            gpu_vendor: gpu_vendor.map(|s| s.to_string()),
            gpu_driver: None,
            gpu_driver_version: None,
        }
    }

    #[test]
    fn whitelist_export_contains_expected_entries() {
        let json = serde_json::to_value(export_whitelist()).unwrap();
        let wrappers = json["wrappers"].as_array().unwrap();
        let env_vars = json["env_vars"].as_array().unwrap();

        assert!(
            wrappers.iter().any(|v| v.as_str() == Some("gamemoderun")),
            "wrappers should contain gamemoderun"
        );
        assert!(
            env_vars.iter().any(|v| v.as_str() == Some("PROTON_FORCE_LARGE_ADDRESS_AWARE")),
            "env_vars should contain PROTON_FORCE_LARGE_ADDRESS_AWARE"
        );
        assert!(
            env_vars.iter().any(|v| v.as_str() == Some("DXVK_ASYNC")),
            "env_vars should contain DXVK_ASYNC"
        );
        assert!(
            env_vars.iter().any(|v| v.as_str() == Some("RADV_PERFTEST")),
            "env_vars should contain RADV_PERFTEST"
        );
    }

    #[test]
    fn suggest_optimal_params_nvidia_includes_nvapi_excludes_radv() {
        let info = test_system_info(Some("nvidia"), false, false);
        let suggestions = suggest_optimal_params(12345, &info, "arch");
        assert!(
            suggestions.contains(&"PROTON_ENABLE_NVAPI=1".to_string()),
            "nvidia vendor should enable PROTON_ENABLE_NVAPI=1"
        );
        assert!(
            !suggestions.contains(&"RADV_PERFTEST=all".to_string()),
            "nvidia vendor should not enable RADV_PERFTEST=all"
        );
        assert!(
            !suggestions.contains(&"gamemoderun".to_string()),
            "gamemoderun should be excluded when gamemode is absent"
        );
    }

    #[test]
    fn absent_gamemode_excludes_gamemoderun() {
        let info = test_system_info(Some("amd"), false, true);
        let suggestions = suggest_optimal_params(12345, &info, "arch");
        assert!(
            !suggestions.contains(&"gamemoderun".to_string()),
            "gamemoderun should be excluded when gamemode is absent"
        );
        assert!(
            suggestions.contains(&"mangohud".to_string()),
            "mangohud should be included when installed"
        );
        assert!(
            suggestions.contains(&"RADV_PERFTEST=all".to_string()),
            "amd vendor should enable RADV_PERFTEST=all"
        );
        assert!(
            !suggestions.contains(&"PROTON_ENABLE_NVAPI=1".to_string()),
            "amd vendor should not enable PROTON_ENABLE_NVAPI=1"
        );
    }

    #[test]
    fn full_system_info_gamemode_mangohud_amd_expected_order() {
        let info = test_system_info(Some("amd"), true, true);
        let suggestions = suggest_optimal_params(12345, &info, "arch");
        let expected = vec![
            "gamemoderun".to_string(),
            "mangohud".to_string(),
            "MANGOHUD_LOG_FILE=path".to_string(),
            "DXVK_ASYNC=1".to_string(),
            "PROTON_NO_ESYNC=1".to_string(),
            "PROTON_USE_WINED3D=0".to_string(),
            "PROTON_USE_WINED3D=1".to_string(),
            "PROTON_FORCE_LARGE_ADDRESS_AWARE=1".to_string(),
            "RADV_PERFTEST=all".to_string(),
            "__GL_SHADER_DISK_CACHE=1".to_string(),
        ];
        assert_eq!(suggestions, expected);
    }

    #[test]
    fn empty_system_info_only_always_params() {
        let info = test_system_info(None, false, false);
        let suggestions = suggest_optimal_params(12345, &info, "arch");
        let expected = vec![
            "DXVK_ASYNC=1".to_string(),
            "PROTON_NO_ESYNC=1".to_string(),
            "PROTON_USE_WINED3D=0".to_string(),
            "PROTON_USE_WINED3D=1".to_string(),
            "PROTON_FORCE_LARGE_ADDRESS_AWARE=1".to_string(),
            "__GL_SHADER_DISK_CACHE=1".to_string(),
        ];
        assert_eq!(suggestions, expected);
    }

    #[test]
    fn breakdown_classifies_mixed_options_into_recognized_and_unrecognized() {
        let info = test_system_info(Some("amd"), true, true);
        let options = "DXVK_ASYNC=1 customwrapper %command% --flag";
        let breakdown = breakdown_launch_options(options, &info, "arch", 12345);

        let recognized: Vec<_> = breakdown
            .iter()
            .filter(|p| p.description != "Custom parameter")
            .collect();
        let unrecognized: Vec<_> = breakdown
            .iter()
            .filter(|p| p.description == "Custom parameter")
            .collect();

        assert_eq!(recognized.len(), 1, "expected exactly one recognized token");
        assert_eq!(recognized[0].name, "DXVK_ASYNC");
        assert_eq!(unrecognized.len(), 2, "expected two unrecognized tokens");
        assert!(
            unrecognized.iter().any(|p| p.name == "customwrapper"),
            "customwrapper should be unrecognized"
        );
        assert!(
            unrecognized.iter().any(|p| p.name == "--flag"),
            "--flag should be unrecognized"
        );
    }

    #[test]
    fn breakdown_fully_whitelisted_string_has_zero_unrecognized() {
        let info = test_system_info(Some("amd"), true, true);
        let options = "DXVK_ASYNC=1 gamemoderun mangohud RADV_PERFTEST=all %command%";
        let breakdown = breakdown_launch_options(options, &info, "arch", 12345);
        let unrecognized: Vec<_> = breakdown
            .iter()
            .filter(|p| p.description == "Custom parameter")
            .collect();
        assert!(
            unrecognized.is_empty(),
            "all tokens in a fully-whitelisted string should be recognized, got {:?}",
            unrecognized
        );
    }
}
