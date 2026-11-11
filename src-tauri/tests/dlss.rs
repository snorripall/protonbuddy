#[path = "common/dlss.rs"]
mod common;

use protonbuddy_lib::dlss::{self, DlssFeature, DlssScanStatus, DlssStatus};
use protonbuddy_lib::{performance, steam};
use std::fs;
use tempfile::TempDir;

#[test]
fn reads_file_versions_for_both_pe_architectures() {
    // Given nested DLLs with different PE formats and unrelated DLLs.
    let root = TempDir::new().unwrap();
    fs::create_dir(root.path().join("bin")).unwrap();
    fs::write(
        root.path().join("bin/NVNGX_DLSS.DLL"),
        common::versioned_dll(true),
    )
    .unwrap();
    fs::write(
        root.path().join("nvngx_dlssg.dll"),
        common::versioned_dll(false),
    )
    .unwrap();
    fs::write(
        root.path().join("nvngx_dlssd.dll"),
        common::versioned_dll(true),
    )
    .unwrap();
    fs::write(root.path().join("sl.interposer.dll"), b"not DLSS").unwrap();

    // When the installation is scanned.
    let info = dlss::detect(root.path());

    // Then each component has its own FileVersion, not ProductVersion.
    assert_eq!(info.scan, DlssScanStatus::Complete);
    assert_eq!(info.libraries.len(), 3);
    for feature in DlssFeature::ALL {
        let library = info
            .libraries
            .iter()
            .find(|dll| dll.feature == feature)
            .unwrap();
        assert_eq!(library.version.as_deref(), Some("3.7.20.0"));
        assert_eq!(info.status(feature), DlssStatus::Unknown);
    }
    assert_eq!(info.libraries[0].path, "bin/NVNGX_DLSS.DLL");
}

#[test]
fn retains_unknown_versions_and_multiple_copies() {
    // Given one valid and one corrupt Super Resolution DLL.
    let root = TempDir::new().unwrap();
    fs::create_dir(root.path().join("backup")).unwrap();
    fs::write(
        root.path().join("nvngx_dlss.dll"),
        common::versioned_dll(true),
    )
    .unwrap();
    fs::write(root.path().join("backup/nvngx_dlss.dll"), b"corrupt").unwrap();

    // When both copies are scanned.
    let info = dlss::detect(root.path());

    // Then neither copy is discarded or selected as the active runtime version.
    assert_eq!(info.libraries.len(), 2);
    assert_eq!(info.libraries[0].version, None);
    assert_eq!(info.libraries[1].version.as_deref(), Some("3.7.20.0"));
    assert_eq!(info.super_resolution, DlssStatus::Unknown);
}

#[test]
fn distinguishes_absent_libraries_from_an_unavailable_install() {
    // Given an empty, readable installation and a missing installation.
    let root = TempDir::new().unwrap();

    // When each installation is scanned.
    let (empty, missing) = (
        dlss::detect(root.path()),
        dlss::detect(&root.path().join("missing")),
    );

    // Then only the readable installation conclusively has no detected libraries.
    assert_eq!(empty.scan, DlssScanStatus::Complete);
    assert_eq!(missing.scan, DlssScanStatus::Unavailable);
    assert!(empty.libraries.is_empty());
    assert!(missing.libraries.is_empty());
}

#[cfg(unix)]
#[test]
fn ignores_external_dll_symlinks() {
    // Given a DLL symlink outside the installation.
    let root = TempDir::new().unwrap();
    let external = TempDir::new().unwrap();
    let dll = external.path().join("nvngx_dlss.dll");
    fs::write(&dll, common::versioned_dll(true)).unwrap();
    std::os::unix::fs::symlink(dll, root.path().join("nvngx_dlss.dll")).unwrap();

    // When the installation is scanned.
    let info = dlss::detect(root.path());

    // Then the external file is not read and absence is not reported as conclusive.
    assert_eq!(info.scan, DlssScanStatus::Partial);
    assert!(info.libraries.is_empty());
}

#[cfg(unix)]
#[test]
fn follows_internal_directory_links_without_cycles() {
    // Given an internal directory link and a cycle back to the install root.
    let root = TempDir::new().unwrap();
    fs::create_dir(root.path().join("bin")).unwrap();
    fs::write(
        root.path().join("bin/nvngx_dlss.dll"),
        common::versioned_dll(true),
    )
    .unwrap();
    std::os::unix::fs::symlink(root.path().join("bin"), root.path().join("linked")).unwrap();
    std::os::unix::fs::symlink(root.path(), root.path().join("bin/cycle")).unwrap();

    // When the installation is scanned.
    let info = dlss::detect(root.path());

    // Then its library is found once and traversal terminates.
    assert_eq!(info.scan, DlssScanStatus::Complete);
    assert_eq!(info.libraries.len(), 1);
}

#[test]
fn enriches_games_from_their_own_steam_library() {
    // Given an installed game with a DLSS DLL.
    let root = TempDir::new().unwrap();
    let install = common::steam_game(root.path(), "12345", "Example");
    fs::write(install.join("nvngx_dlss.dll"), common::versioned_dll(true)).unwrap();

    // When the normal Steam scan runs.
    let games = steam::gather_game_info(root.path()).unwrap();

    // Then DLSS metadata is attached to the game's resolved installation.
    let info = games[0].dlss.as_ref().unwrap();
    assert_eq!(info.libraries[0].version.as_deref(), Some("3.7.20.0"));
    assert_eq!(info.super_resolution, DlssStatus::Unknown);
}

#[cfg(unix)]
#[test]
fn detects_steam_registered_symlink_installations() {
    // Given a Steam installation symlinked to a separate disk.
    let root = TempDir::new().unwrap();
    let external = TempDir::new().unwrap();
    let common_dir = root.path().join("steamapps/common");
    fs::create_dir_all(&common_dir).unwrap();
    fs::write(
        root.path().join("steamapps/appmanifest_12345.acf"),
        "\"AppState\" { \"appid\" \"12345\" \"name\" \"Example\" \"installdir\" \"Example\" }",
    )
    .unwrap();
    fs::write(
        external.path().join("nvngx_dlss.dll"),
        common::versioned_dll(true),
    )
    .unwrap();
    std::os::unix::fs::symlink(external.path(), common_dir.join("Example")).unwrap();

    // When the normal Steam scan runs.
    let games = steam::gather_game_info(root.path()).unwrap();

    // Then the registered game remains visible and its resolved root is scanned.
    assert_eq!(games.len(), 1);
    assert_eq!(
        games[0].dlss.as_ref().unwrap().libraries[0]
            .version
            .as_deref(),
        Some("3.7.20.0")
    );
}

#[test]
fn rejects_install_directory_traversal() {
    // Given a manifest pointing outside steamapps/common.
    let root = TempDir::new().unwrap();
    fs::create_dir(root.path().join("steamapps")).unwrap();
    fs::write(
        root.path().join("steamapps/appmanifest_12345.acf"),
        "\"AppState\" { \"appid\" \"12345\" \"name\" \"Example\" \"installdir\" \"../../outside\" }",
    )
    .unwrap();

    // When the normal Steam scan runs.
    let games = steam::gather_game_info(root.path()).unwrap();

    // Then it cannot scan outside the game installation root.
    assert!(games.is_empty());
}

#[test]
fn round_trips_dlss_through_the_game_cache() {
    // Given an in-memory game cache and scanned game metadata.
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE games_cache (
            id TEXT PRIMARY KEY, name TEXT, path TEXT, size_on_disk INTEGER,
            playtime_minutes INTEGER, last_played INTEGER, launch_options TEXT,
            state_flags INTEGER, buildid INTEGER, bytes_downloaded INTEGER,
            bytes_to_download INTEGER, dlss_json TEXT, is_installed INTEGER, cached_at INTEGER
        )",
    )
    .unwrap();
    let root = TempDir::new().unwrap();
    let install = common::steam_game(root.path(), "12345", "Example");
    fs::write(install.join("nvngx_dlss.dll"), common::versioned_dll(true)).unwrap();
    let games = steam::gather_game_info(root.path()).unwrap();

    // When metadata is saved and loaded.
    performance::save_games_cache(&conn, &games).unwrap();
    let cached = performance::get_cached_games(&conn).unwrap();

    // Then the component versions and explicit unknown setting survive.
    assert_eq!(cached[0].dlss, games[0].dlss);
}

#[test]
fn cli_json_reports_dlss_metadata() {
    // Given a separate Steam installation and data directory for this CLI process.
    let home = TempDir::new().unwrap();
    let data = TempDir::new().unwrap();
    let root = home.path().join(".local/share/Steam");
    let install = common::steam_game(&root, "12345", "Example");
    fs::write(install.join("nvngx_dlss.dll"), common::versioned_dll(true)).unwrap();
    fs::create_dir(data.path().join("protonbuddy")).unwrap();

    // When a real CLI scan is requested.
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_protonbuddy-cli"))
        .args(["scan", "--json"])
        .env("HOME", home.path())
        .env("XDG_DATA_HOME", data.path())
        .output()
        .unwrap();

    // Then machine-readable output exposes the version without claiming activation.
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let games: Vec<protonbuddy_lib::models::Game> = serde_json::from_slice(&output.stdout).unwrap();
    let info = games[0].dlss.as_ref().unwrap();
    assert_eq!(info.libraries[0].version.as_deref(), Some("3.7.20.0"));
    assert_eq!(info.super_resolution, DlssStatus::Unknown);
}
