use crate::models::SystemInfo;
use std::process::Command;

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
    SystemInfo {
        has_gamemode,
        has_mangohud,
    }
}
