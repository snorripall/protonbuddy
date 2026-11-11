use crate::models::SystemInfo;
use serde::Serialize;

mod catalog;
pub use catalog::PARAMETER_WHITELIST;

pub mod launch_options;
pub mod recommendations;
pub mod vram;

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
                _ => {}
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

/// Splits launch options outside shell quotes and escapes, preserving raw spelling.
pub fn launch_option_tokens(options: &str) -> Vec<&str> {
    launch_options::word_spans(options)
        .into_iter()
        .map(|span| &options[span])
        .collect()
}

pub fn parse_launch_options(options: &str) -> Vec<String> {
    launch_option_tokens(options)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

pub fn breakdown_launch_options(
    options: &str,
    _system_info: &SystemInfo,
    _distro: &str,
    _game_id: u32,
) -> Vec<LaunchParam> {
    let parsed = launch_options::LaunchText::parse(options);
    let mut breakdown = Vec::new();

    for token in parsed.tokens() {
        match &token.kind {
            launch_options::TokenKind::Command => continue,
            launch_options::TokenKind::Assignment { .. }
            | launch_options::TokenKind::Wrapper(_)
            | launch_options::TokenKind::Argument(_) => {}
        }
        if let Some(param) = parsed.recognized(token) {
            breakdown.push(param);
        } else {
            // Unknown parameter, add as is
            breakdown.push(LaunchParam {
                name: options[token.span.clone()].to_owned(),
                value: None,
                description: "Custom parameter".to_string(),
                requirements: vec![Requirement::Always],
            });
        }
    }

    breakdown
}

pub fn suggest_optimal_params(
    _game_id: u32,
    system_info: &SystemInfo,
    _distro: &str,
) -> Vec<String> {
    let context = recommendations::PolicyContext {
        system: system_info,
        runtime: recommendations::RuntimeEvidence::Unknown,
    };
    recommendations::recommend("%command%", &context)
        .proposals
        .iter()
        .map(recommendations::Proposal::launch_fragment)
        .collect()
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
        args_allowlist_prefixes: ARGS_ALLOWLIST_PREFIXES
            .iter()
            .map(|s| s.to_string())
            .collect(),
        max_args: MAX_ARGS,
    }
}

#[cfg(test)]
mod tests;
