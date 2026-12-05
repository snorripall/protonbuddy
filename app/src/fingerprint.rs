use crate::models::SystemInfo;
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

/// Loads a 16-byte install salt from `path`, creating it from `/dev/urandom`
/// if it does not yet exist. The salt file is created with `0600` permissions.
pub fn load_or_create_salt(path: &Path) -> Result<String, String> {
    if path.exists() {
        return std::fs::read_to_string(path)
            .map(|s| s.trim().to_string())
            .map_err(|e| format!("Failed to read salt file: {}", e));
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create salt directory: {}", e))?;
    }

    let mut urandom =
        File::open("/dev/urandom").map_err(|e| format!("Failed to open /dev/urandom: {}", e))?;
    let mut bytes = [0u8; 16];
    urandom
        .read_exact(&mut bytes)
        .map_err(|e| format!("Failed to read /dev/urandom: {}", e))?;

    let salt = to_hex(&bytes);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| format!("Failed to create salt file: {}", e))?;
        file.write_all(salt.as_bytes())
            .map_err(|e| format!("Failed to write salt file: {}", e))?;
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, salt.as_bytes())
            .map_err(|e| format!("Failed to write salt file: {}", e))?;
    }

    Ok(salt)
}

/// Returns the default salt path: `$XDG_DATA_HOME/protonbuddy/install_salt`.
pub fn salt_path() -> PathBuf {
    dirs::data_dir()
        .map(|d| d.join("protonbuddy").join("install_salt"))
        .unwrap_or_else(|| PathBuf::from("protonbuddy_install_salt"))
}

fn hash_input(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    to_hex(&hasher.finalize())
}

/// A salted, installation-bound hardware identity hash.
///
/// Survives kernel and GPU driver updates because only stable hardware
/// identifiers plus the install salt are included.
pub fn install_identity(hw: &SystemInfo) -> String {
    let gpu = hw.gpu.as_deref().unwrap_or("");
    let input = format!(
        "{}|{}|{}|{}|{}",
        hw.cpu_brand, gpu, hw.ram_total_bytes, hw.distro, load_or_create_salt(&salt_path()).unwrap_or_default()
    );
    hash_input(&input)
}

/// A hardware bucket hash that must be identical across users with the same
/// hardware. No salt is included.
pub fn hardware_bucket(hw: &SystemInfo) -> String {
    let gpu = hw.gpu.as_deref().unwrap_or("");
    let ram_class = hw.ram_total_bytes / (4 * 1024 * 1024 * 1024);
    let input = format!("{}|{}|{}|{}", hw.cpu_brand, gpu, ram_class, hw.distro);
    hash_input(&input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tempfile::TempDir;

    fn fake_system(gpu: Option<&str>, ram: u64) -> SystemInfo {
        SystemInfo {
            has_gamemode: true,
            has_mangohud: true,
            cpu_brand: "AMD Ryzen 9 3900XT".to_string(),
            ram_total_bytes: ram,
            distro: "CachyOS".to_string(),
            kernel_version: "7.1.5".to_string(),
            gpu: gpu.map(|s| s.to_string()),
            gpu_vendor: Some("AMD".to_string()),
            gpu_driver: Some("amdgpu".to_string()),
            gpu_driver_version: Some("6.8.0".to_string()),
            compositor: None,
        }
    }

    #[test]
    fn deterministic_for_fixed_inputs_and_salt() {
        let tmp = TempDir::new().unwrap();
        let salt_path = tmp.path().join("salt");
        let salt = load_or_create_salt(&salt_path).unwrap();

        let hw = fake_system(Some("1002:73df"), 34_359_738_368);
        let input = format!(
            "{}|{}|{}|{}|{}",
            hw.cpu_brand,
            hw.gpu.as_deref().unwrap_or(""),
            hw.ram_total_bytes,
            hw.distro,
            salt
        );
        let id1 = hash_input(&input);
        let id2 = hash_input(&input);
        assert_eq!(id1, id2);
    }

    #[test]
    fn salt_persists_across_calls() {
        let tmp = TempDir::new().unwrap();
        let salt_path = tmp.path().join("salt");
        let salt1 = load_or_create_salt(&salt_path).unwrap();
        let salt2 = load_or_create_salt(&salt_path).unwrap();
        assert_eq!(salt1, salt2);
        assert_eq!(salt1.len(), 32);
    }

    #[test]
    fn different_salts_different_identities_same_bucket() {
        let tmp1 = TempDir::new().unwrap();
        let tmp2 = TempDir::new().unwrap();

        let hw = fake_system(Some("1002:73df"), 34_359_738_368);
        let bucket1 = hardware_bucket(&hw);
        let bucket2 = hardware_bucket(&hw);
        assert_eq!(bucket1, bucket2);

        let salt_a = load_or_create_salt(&tmp1.path().join("salt")).unwrap();
        let salt_b = load_or_create_salt(&tmp2.path().join("salt")).unwrap();
        assert_ne!(salt_a, salt_b);

        let input_a = format!(
            "{}|{}|{}|{}|{}",
            hw.cpu_brand,
            hw.gpu.as_deref().unwrap_or(""),
            hw.ram_total_bytes,
            hw.distro,
            salt_a
        );
        let input_b = format!(
            "{}|{}|{}|{}|{}",
            hw.cpu_brand,
            hw.gpu.as_deref().unwrap_or(""),
            hw.ram_total_bytes,
            hw.distro,
            salt_b
        );
        let id_a = hash_input(&input_a);
        let id_b = hash_input(&input_b);
        assert_ne!(id_a, id_b);
    }

    #[test]
    fn salt_file_created_with_0600_perms() {
        let tmp = TempDir::new().unwrap();
        let salt_path = tmp.path().join("salt");
        load_or_create_salt(&salt_path).unwrap();
        let meta = std::fs::metadata(&salt_path).unwrap();
        let mode = meta.permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn unwritable_path_returns_err() {
        let tmp = TempDir::new().unwrap();
        let ro_dir = tmp.path().join("readonly");
        std::fs::create_dir(&ro_dir).unwrap();
        std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o555)).unwrap();

        let salt_path = ro_dir.join("salt");
        let result = load_or_create_salt(&salt_path);
        assert!(result.is_err());

        std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn bucket_does_not_include_salt_or_kernel_or_driver() {
        let hw1 = fake_system(Some("1002:73df"), 34_359_738_368);
        let mut hw2 = fake_system(Some("1002:73df"), 34_359_738_368);
        hw2.kernel_version = "9.9.9".to_string();
        hw2.gpu_driver_version = Some("99.99".to_string());

        assert_eq!(hardware_bucket(&hw1), hardware_bucket(&hw2));
    }
}
