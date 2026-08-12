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
                Requirement::Graphics(g) if !self.check_graphics(g) => return false,
                Requirement::Package(p) if !self.check_package(p, system_info) => return false,
                Requirement::GameId(id) if *id != game_id => return false,
                _ => {},
            }
        }
        true
    }

    fn check_graphics(&self, _required: &str) -> bool {
        // Placeholder: in real implementation, detect graphics card
        // For now, assume NVIDIA if required is NVIDIA, etc.
        // TODO: Implement actual detection
        true // Allow for now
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
            name: "PROTON_USE_WINED3D".to_string(),
            value: Some("1".to_string()),
            description: "Forces Proton to use WineD3D instead of Vulkan".to_string(),
            requirements: vec![Requirement::Always],
        },
        LaunchParam {
            name: "PROTON_FORCE_LARGE_ADDRESS_AWARE".to_string(),
            value: Some("1".to_string()),
            description: "Allows 32-bit games to use more than 2GB of RAM".to_string(),
            requirements: vec![Requirement::Always],
        },
        // Add more parameters as needed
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
    }
}