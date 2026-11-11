//! Physical GPU memory detection, called on the background executor.

use std::{fs, path::Path, process::Command};

/// Largest individual GPU capacity in MiB, never the sum of multiple GPUs.
/// Unknown capacity stays unknown rather than inventing a slider ceiling.
pub fn detect_max_mb() -> Option<u32> {
    let drm_max = drm_max_mb(Path::new("/sys/class/drm"));
    let nvidia_max = Command::new("nvidia-smi")
        .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| nvidia_max_mb(&String::from_utf8_lossy(&output.stdout)));
    drm_max.into_iter().chain(nvidia_max).max()
}

fn drm_max_mb(root: &Path) -> Option<u32> {
    fs::read_dir(root)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .strip_prefix("card")
                .is_some_and(|suffix| {
                    !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
                })
        })
        .filter_map(|entry| {
            let text = fs::read_to_string(entry.path().join("device/mem_info_vram_total")).ok()?;
            let bytes = text.trim().parse::<u64>().ok()?;
            u32::try_from(bytes / (1024 * 1024)).ok()
        })
        .filter(|mb| *mb > 0)
        .max()
}

fn nvidia_max_mb(output: &str) -> Option<u32> {
    output
        .lines()
        .filter_map(|line| line.trim().parse::<u32>().ok())
        .filter(|mb| *mb > 0)
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_uses_largest_capacity_not_sum() {
        // Given several devices, including an unsupported memory query.
        let output = "8192\n24576\n[N/A]\n10240\n";
        // When reading their capacities.
        let max = nvidia_max_mb(output);
        // Then only the largest individual capacity is offered.
        assert_eq!(max, Some(24576));
    }

    #[test]
    fn nvidia_unknown_capacity_has_no_ceiling() {
        // Given missing, malformed, or zero memory.
        for output in ["", "[N/A]\n", "0\n", "-1\n", "4294967296\n"] {
            // When reading the capacity.
            let max = nvidia_max_mb(output);
            // Then no capacity is invented.
            assert_eq!(max, None);
        }
    }

    #[test]
    fn drm_uses_largest_card_and_converts_bytes_to_mib() {
        // Given a mixed DRM directory with non-card and unreadable entries.
        let root = tempfile::tempdir().unwrap();
        for (card, memory) in [
            ("card0", "8589934592\n"),
            ("card1", "51539607552\n"),
            ("card2", "invalid"),
            ("card3", "0"),
            ("card1-DP-1", "103079215104"),
            ("renderD128", "103079215104"),
        ] {
            let device = root.path().join(card).join("device");
            fs::create_dir_all(&device).unwrap();
            fs::write(device.join("mem_info_vram_total"), memory).unwrap();
        }
        // When reading physical memory.
        let max = drm_max_mb(root.path());
        // Then 48 GiB is supported without a fixed 32 GiB ceiling.
        assert_eq!(max, Some(49152));
    }

    #[test]
    fn drm_missing_capacity_stays_unknown() {
        // Given a DRM directory without memory information.
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("card0")).unwrap();
        // When reading physical memory.
        let max = drm_max_mb(root.path());
        // Then there is no usable ceiling.
        assert_eq!(max, None);
    }
}
