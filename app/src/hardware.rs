//! Hardware profile detection from `sysinfo` and sysfs.
//!
//! Detection is pure file/API reads: no subprocesses (`lspci`, `glxinfo`,
//! `vulkaninfo`) are ever spawned. Every read tolerates missing or malformed
//! data and falls back to `None`/`"unknown"`.

use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use sysinfo::System;

use crate::utils::normalize_distro_id;

/// GPU details extracted from a DRM card's sysfs `uevent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuInfo {
    /// PCI ID, lowercase `"vvvv:dddd"` (e.g. `"10de:2206"`).
    pub pci_id: String,
    /// Vendor mapped from the PCI vendor hex: nvidia/amd/intel/other.
    pub vendor: String,
    /// Kernel driver name from `DRIVER=`, `"unknown"` when absent.
    pub driver: String,
    /// Driver version from `/sys/module/<driver>/version`, `"unknown"` when absent.
    pub driver_version: String,
}

/// Snapshot of the host hardware relevant to optimization decisions.
#[derive(Debug, Clone)]
pub struct HardwareProfile {
    pub cpu_brand: String,
    pub ram_total_bytes: u64,
    pub distro: String,
    pub kernel_version: String,
    pub gpu: Option<GpuInfo>,
}

/// Detect the hardware profile. Runs once per process; subsequent calls
/// return the cached profile.
pub fn detect_hardware() -> HardwareProfile {
    static CACHE: OnceLock<HardwareProfile> = OnceLock::new();
    CACHE.get_or_init(detect_hardware_uncached).clone()
}

fn detect_hardware_uncached() -> HardwareProfile {
    let sys = System::new_all();
    let cpu_brand = sys
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim().to_string())
        .filter(|brand| !brand.is_empty())
        .unwrap_or_else(|| "unknown".to_string());

    HardwareProfile {
        cpu_brand,
        ram_total_bytes: sys.total_memory(),
        distro: read_distro(),
        kernel_version: System::kernel_version()
            .filter(|version| !version.is_empty())
            .unwrap_or_else(|| "unknown".to_string()),
        gpu: detect_gpu(),
    }
}

fn read_distro() -> String {
    match fs::read_to_string("/etc/os-release") {
        Ok(content) => distro_from_os_release(&content),
        Err(_) => "unknown".to_string(),
    }
}

fn distro_from_os_release(content: &str) -> String {
    parse_os_release_id(content)
        .map(|id| normalize_distro_id(&id))
        .unwrap_or_else(|| "unknown".to_string())
}

fn parse_os_release_id(content: &str) -> Option<String> {
    for line in content.lines() {
        if let Some(value) = line.trim_start().strip_prefix("ID=") {
            let id = value.trim().trim_matches('"').trim_matches('\'');
            if !id.is_empty() {
                return Some(id.to_string());
            }
        }
    }
    None
}

/// Parsed fields of a DRM card `uevent` file. `None` when no usable
/// `PCI_ID=` line is present, i.e. there is no GPU to report.
struct UeventInfo {
    pci_id: String,
    driver: Option<String>,
}

fn parse_uevent(content: &str) -> Option<UeventInfo> {
    let mut pci_id = None;
    let mut driver = None;
    for line in content.lines() {
        if let Some(value) = line.strip_prefix("PCI_ID=") {
            let value = value.trim().to_lowercase();
            if is_valid_pci_id(&value) {
                pci_id = Some(value);
            }
        } else if let Some(value) = line.strip_prefix("DRIVER=") {
            let value = value.trim();
            if !value.is_empty() {
                driver = Some(value.to_string());
            }
        }
    }
    pci_id.map(|pci_id| UeventInfo { pci_id, driver })
}

/// Strict `VVVV:DDDD` hex shape check.
fn is_valid_pci_id(value: &str) -> bool {
    let parts: Vec<&str> = value.split(':').collect();
    parts.len() == 2
        && parts
            .iter()
            .all(|part| part.len() == 4 && part.chars().all(|c| c.is_ascii_hexdigit()))
}

/// `pci_id` must already be lowercase.
fn vendor_from_pci_id(pci_id: &str) -> &'static str {
    match pci_id.split(':').next() {
        Some("10de") => "nvidia",
        Some("1002") => "amd",
        Some("8086") => "intel",
        _ => "other",
    }
}

fn detect_gpu() -> Option<GpuInfo> {
    let mut cards: Vec<_> = fs::read_dir("/sys/class/drm")
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter(|entry| is_card_dir(&entry.file_name().to_string_lossy()))
        .collect();
    cards.sort_by_key(|entry| entry.file_name());

    for card in cards {
        let uevent_path = card.path().join("device").join("uevent");
        let Ok(content) = fs::read_to_string(uevent_path) else {
            continue;
        };
        if let Some(uevent) = parse_uevent(&content) {
            let driver = uevent.driver.unwrap_or_else(|| "unknown".to_string());
            return Some(GpuInfo {
                vendor: vendor_from_pci_id(&uevent.pci_id).to_string(),
                pci_id: uevent.pci_id,
                driver_version: read_driver_version(&driver),
                driver,
            });
        }
    }
    None
}

/// Matches `card<N>` only, excluding connector entries like `card1-DP-1`.
fn is_card_dir(name: &str) -> bool {
    match name.strip_prefix("card") {
        Some(rest) => !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()),
        None => false,
    }
}

fn read_driver_version(driver: &str) -> String {
    let path = Path::new("/sys/module").join(driver).join("version");
    fs::read_to_string(path)
        .map(|version| version.trim().to_string())
        .ok()
        .filter(|version| !version.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_os_release_and_normalizes_distro() {
        let content = "NAME=\"CachyOS Linux\"\nPRETTY_NAME=\"CachyOS\"\nID=cachyos\nID_LIKE=arch\n";
        assert_eq!(distro_from_os_release(content), "arch");
    }

    #[test]
    fn parses_quoted_os_release_id() {
        assert_eq!(distro_from_os_release("ID=\"ubuntu\"\n"), "ubuntu");
    }

    #[test]
    fn malformed_os_release_falls_back_to_unknown() {
        assert_eq!(
            distro_from_os_release("PRETTY_NAME=\"Mystery OS\"\nVERSION_ID=1\n"),
            "unknown"
        );
        assert_eq!(distro_from_os_release(""), "unknown");
        assert_eq!(distro_from_os_release("ID=\n"), "unknown");
    }

    #[test]
    fn parses_uevent_pci_id_and_driver() {
        let content = "DRIVER=nvidia\nPCI_CLASS=30000\nPCI_ID=10DE:2206\nPCI_SUBSYS_ID=1043:87B0\nPCI_SLOT_NAME=0000:0b:00.0\n";
        let uevent = parse_uevent(content).expect("uevent with PCI_ID");
        assert_eq!(uevent.pci_id, "10de:2206");
        assert_eq!(uevent.driver.as_deref(), Some("nvidia"));
    }

    #[test]
    fn uevent_missing_pci_id_yields_no_gpu() {
        let content = "DRIVER=simpledrm\nPCI_CLASS=30000\n";
        assert!(parse_uevent(content).is_none());
    }

    #[test]
    fn uevent_malformed_pci_id_yields_no_gpu() {
        assert!(parse_uevent("PCI_ID=garbage\n").is_none());
        assert!(parse_uevent("PCI_ID=10DE\n").is_none());
        assert!(parse_uevent("PCI_ID=10DE:2206:extra\n").is_none());
    }

    #[test]
    fn maps_vendor_ids() {
        assert_eq!(vendor_from_pci_id("10de:2206"), "nvidia");
        assert_eq!(vendor_from_pci_id("1002:67df"), "amd");
        assert_eq!(vendor_from_pci_id("8086:4680"), "intel");
        assert_eq!(vendor_from_pci_id("1af4:1050"), "other");
    }

    #[test]
    fn filters_drm_card_dirs() {
        assert!(is_card_dir("card0"));
        assert!(is_card_dir("card12"));
        assert!(!is_card_dir("card1-DP-1"));
        assert!(!is_card_dir("renderD128"));
        assert!(!is_card_dir("card"));
        assert!(!is_card_dir("version"));
    }

    #[test]
    fn missing_driver_version_is_unknown() {
        assert_eq!(
            read_driver_version("no_such_driver_protonbuddy_test"),
            "unknown"
        );
    }

    #[test]
    fn live_host_detection_returns_cpu_and_ram() {
        let hw = detect_hardware();
        assert!(
            !hw.cpu_brand.is_empty(),
            "cpu_brand must be non-empty on the live host"
        );
        assert!(
            hw.ram_total_bytes > 0,
            "ram_total_bytes must be > 0 on the live host"
        );
    }

    #[test]
    fn detection_is_cached() {
        let first = detect_hardware();
        let second = detect_hardware();
        assert_eq!(first.cpu_brand, second.cpu_brand);
        assert_eq!(first.ram_total_bytes, second.ram_total_bytes);
    }
}
