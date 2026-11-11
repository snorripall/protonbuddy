use super::*;
use crate::dlss::swap::support::{Fixture, dll};
use std::fs;
use std::os::unix::fs::PermissionsExt;

#[path = "swap_feature_refusal_tests.rs"]
mod refusals;

const RELEASE: &str = "local validated fixture";
const FEATURE: DlssFeature = DlssFeature::SuperResolution;

#[test]
fn swap_manager_supports_shared_background_ownership() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<SwapManager>();
}

fn duplicate(f: &Fixture) -> PathBuf {
    let directory = Path::new(&f.game.path).join("Development");
    fs::create_dir(&directory).unwrap();
    let path = directory.join("nvngx_dlss.dll");
    fs::write(&path, dll("nvngx_dlss.dll", 19 << 16)).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    path
}

fn cache(f: &Fixture) {
    f.manager
        .cached_release(
            RELEASE,
            || Ok(f.package("nvngx_dlss.dll", 21 << 16)),
            |_| Ok::<_, UpscalingError>(()),
        )
        .unwrap();
}

fn collision(f: &Fixture, relative: &[u8], index: usize) -> PathBuf {
    let root = validate::root(&f.game).unwrap();
    let path = RelativePathBytes::try_from(relative.to_vec()).unwrap();
    let id = mutation::operation_id(root.identity(), &path, 1);
    let directory = Path::new(&f.game.path)
        .join(OsStr::from_bytes(relative))
        .parent()
        .unwrap()
        .to_path_buf();
    let path = directory.join(format!(".protonbuddy-{}-{index}.stage", id.as_str()));
    fs::write(&path, b"foreign escrow").unwrap();
    path
}

#[test]
fn updates_every_copy_including_development_without_changing_other_features() {
    // Given duplicate SR DLLs and independent FG/RR DLLs.
    let f = Fixture::new();
    let development = duplicate(&f);
    let others = ["nvngx_dlssg.dll", "nvngx_dlssd.dll"].map(|name| {
        let path = Path::new(&f.game.path).join(name);
        let bytes = dll(name, 18 << 16);
        fs::write(&path, &bytes).unwrap();
        (path, bytes)
    });
    cache(&f);
    // When the feature API installs without a candidate or path selection.
    assert_eq!(
        f.manager
            .install_feature(&f.game, FEATURE, RELEASE)
            .unwrap(),
        2
    );
    // Then all SR copies change, and unrelated feature bytes/modes stay intact.
    for path in [&f.target, &development] {
        assert_eq!(fs::read(path).unwrap(), dll("nvngx_dlss.dll", 21 << 16));
    }
    for (path, bytes) in others {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    assert_eq!(
        fs::metadata(&f.target).unwrap().permissions().mode() & 0o777,
        0o751
    );
    assert_eq!(
        fs::metadata(development).unwrap().permissions().mode() & 0o777,
        0o640
    );
}

#[test]
fn restores_each_immutable_original_after_sequential_updates_and_restart() {
    // Given two differently versioned originals and two feature-wide updates.
    let f = Fixture::new();
    let development = duplicate(&f);
    let development_original = fs::read(&development).unwrap();
    cache(&f);
    f.manager
        .install_feature(&f.game, FEATURE, RELEASE)
        .unwrap();
    f.manager
        .cached_release(
            "second fixture",
            || Ok(f.package("nvngx_dlss.dll", 22 << 16)),
            |_| Ok::<_, UpscalingError>(()),
        )
        .unwrap();
    f.manager
        .install_feature(&f.game, FEATURE, "second fixture")
        .unwrap();
    let manager = SwapManager::with_roots(&f.manager.data.path, &f.manager.cache.path).unwrap();
    // When restoring with no candidate picker using a newly opened manager.
    assert_eq!(manager.restore_feature(&f.game, FEATURE).unwrap(), 2);
    // Then each first original and mode is restored, not the preceding release.
    assert_eq!(fs::read(&f.target).unwrap(), f.original);
    assert_eq!(fs::read(&development).unwrap(), development_original);
    assert_eq!(
        fs::metadata(&f.target).unwrap().permissions().mode() & 0o777,
        0o751
    );
    assert_eq!(
        fs::metadata(development).unwrap().permissions().mode() & 0o777,
        0o640
    );
    assert!(
        manager
            .inspect(&f.game)
            .unwrap()
            .management
            .iter()
            .all(|m| m.state == SwapState::Restored)
    );
}

#[test]
fn raw_path_authority_distinguishes_identical_lossy_display_paths() {
    // Given two different raw directory names with the same display projection.
    let f = Fixture::new();
    let targets = [b"bin-\xfe", b"bin-\xff"].map(|name| {
        let directory = Path::new(&f.game.path).join(OsStr::from_bytes(name));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("nvngx_dlss.dll");
        fs::write(&path, &f.original).unwrap();
        path
    });
    cache(&f);
    // When applying the public feature API.
    assert_eq!(
        f.manager
            .install_feature(&f.game, FEATURE, RELEASE)
            .unwrap(),
        3
    );
    // Then neither raw copy is lost or conflated by its display string.
    for path in targets {
        assert_eq!(fs::read(path).unwrap(), dll("nvngx_dlss.dll", 21 << 16));
    }
}

#[test]
fn download_then_install_reuses_one_validated_acquisition() {
    // Given a real validated local artifact acquired through the cache seam.
    let f = Fixture::new();
    duplicate(&f);
    let acquisitions = std::cell::Cell::new(0);
    let acquire = || {
        acquisitions.set(acquisitions.get() + 1);
        Ok(f.package("nvngx_dlss.dll", 21 << 16))
    };
    f.manager
        .cached_release(RELEASE, acquire, |_| Ok::<_, UpscalingError>(()))
        .unwrap();
    // When predownload and installation use the same manager.
    f.manager.download_release(RELEASE).unwrap();
    f.manager
        .install_feature(&f.game, FEATURE, RELEASE)
        .unwrap();
    f.manager
        .cached_release(RELEASE, acquire, |_| Ok::<_, UpscalingError>(()))
        .unwrap();
    // Then no second acquisition ran and predownload never changed originals.
    assert_eq!(acquisitions.get(), 1);
    assert_eq!(f.manager.restore_feature(&f.game, FEATURE).unwrap(), 2);
    assert_eq!(fs::read(&f.target).unwrap(), f.original);
}

#[test]
fn restore_closes_safe_prepublication_recovery_for_every_copy() {
    // Given a first-copy success and second-copy staging failure.
    let f = Fixture::new();
    let development = duplicate(&f);
    let original = fs::read(&development).unwrap();
    let escrow = collision(&f, b"nvngx_dlss.dll", 0);
    cache(&f);
    let error = f
        .manager
        .install_feature(&f.game, FEATURE, RELEASE)
        .unwrap_err();
    assert_eq!(error.completed, 1);
    // When automatically restoring all managed and recoverable copies.
    assert_eq!(f.manager.restore_feature(&f.game, FEATURE).unwrap(), 2);
    // Then both originals and the foreign staging collision survive.
    assert_eq!(fs::read(&f.target).unwrap(), f.original);
    assert_eq!(fs::read(development).unwrap(), original);
    assert_eq!(fs::read(escrow).unwrap(), b"foreign escrow");
}

#[test]
fn restore_skips_unmanaged_and_already_restored_copies() {
    // Given an unmanaged feature with no journals.
    let f = Fixture::new();
    duplicate(&f);
    // When restore has no managed work.
    assert_eq!(f.manager.restore_feature(&f.game, FEATURE).unwrap(), 0);
    // Then neither original changed and no journal was created.
    assert_eq!(fs::read(&f.target).unwrap(), f.original);
    assert!(!f.manager.data.path.join("components").exists());
}
