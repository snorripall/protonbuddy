#[path = "common/steam_context.rs"]
mod common;

use common::{account, game, registry, root};
use protonbuddy_lib::steam::context::*;
use std::{fs, io::ErrorKind, path::Path};
use tempfile::TempDir;

#[test]
fn finds_xdg_candidate_when_configured() {
    // Given an explicit XDG data path even when HOME is unavailable.
    let temp = TempDir::new().unwrap();
    let data = temp.path().join("data");
    let steam = root(&data.join("Steam"));
    // When the actual candidate builder feeds discovery.
    let context = SteamContext::discover(&candidate_paths(None, Some(&data)), None)
        .unwrap()
        .unwrap();
    // Then XDG discovery identifies that installation.
    assert_eq!(context.installation.root(), steam);
}

#[cfg(unix)]
#[test]
fn deduplicates_root_and_library_aliases_with_linked_games() {
    // Given aliases for both Steam and an external library, plus a whole-game link.
    let temp = TempDir::new().unwrap();
    let steam = root(&temp.path().join("steam"));
    let external = root(&temp.path().join("external disk"));
    let linked_game = temp.path().join("linked game");
    fs::create_dir(&linked_game).unwrap();
    let install = game(&external, "42", "Linked");
    fs::remove_dir(&install).unwrap();
    let alias = temp.path().join("steam-alias");
    let library_alias = temp.path().join("library-alias");
    std::os::unix::fs::symlink(&steam, &alias).unwrap();
    std::os::unix::fs::symlink(&external, &library_alias).unwrap();
    std::os::unix::fs::symlink(&linked_game, &install).unwrap();
    registry(&steam, &[&steam, &alias, &external, &library_alias]);
    let candidates = [alias, steam.clone()];
    // When the selected discovery context scans its registered libraries.
    let scan = SteamContext::discover(&candidates, None)
        .unwrap()
        .unwrap()
        .scan(None)
        .unwrap();
    // Then aliases do not duplicate the game, whose association stays installation-qualified.
    assert_eq!(
        discover_installations(&candidates).unwrap()[0]
            .aliases
            .len(),
        2
    );
    assert_eq!(scan.context.libraries.len(), 2);
    assert_eq!(scan.games.len(), 1);
    assert_eq!(scan.games[0].library.root, external);
    assert_eq!(
        scan.games[0].library.installation,
        scan.context.installation
    );
    assert_eq!(
        Path::new(&scan.games[0].game.path).canonicalize().unwrap(),
        linked_game
    );
}

#[cfg(unix)]
#[test]
fn retains_missing_and_denied_libraries_without_losing_available_games() {
    use std::os::unix::fs::PermissionsExt;
    // Given registered available, missing and denied libraries as the ordinary test user.
    let temp = TempDir::new().unwrap();
    let steam = root(&temp.path().join("steam"));
    game(&steam, "42", "Available");
    let missing = temp.path().join("unmounted");
    let denied = root(&temp.path().join("denied"));
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).unwrap();
    registry(&steam, &[&steam, &missing, &denied]);
    // When a fresh context scans.
    let scan = SteamContext::open(&steam).unwrap().scan(None).unwrap();
    let actual_denial = fs::read_dir(denied.join("steamapps"));
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o700)).unwrap();
    // Then native denial is observed, not inferred from permission bits or root access.
    assert_eq!(
        actual_denial.unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );
    assert_eq!(
        scan.context
            .libraries
            .iter()
            .map(|l| &l.availability)
            .collect::<Vec<_>>(),
        [
            &Availability::Available,
            &Availability::Missing,
            &Availability::Denied
        ]
    );
    assert_eq!(scan.games.len(), 1);
}

#[test]
fn preserves_main_library_when_registry_is_malformed() {
    // Given malformed syntax and an unsafe relative registration, each with a real main game.
    for text in [
        r#""libraryfolders" { "0" { "path" "/not-real" }"#,
        r#""libraryfolders" { "0" { "path" "../outside" } }"#,
    ] {
        let temp = TempDir::new().unwrap();
        let steam = root(temp.path());
        game(&steam, "42", "Main");
        fs::write(steam.join("steamapps/libraryfolders.vdf"), text).unwrap();
        // When the context scans.
        let scan = SteamContext::open(&steam).unwrap().scan(None).unwrap();
        // Then uncertainty is explicit and the available main game survives.
        assert!(
            scan.context
                .issues
                .contains(&DiscoveryIssue::RegistryMalformed)
        );
        assert_eq!(scan.games.len(), 1);
    }
}

#[test]
fn reads_legacy_library_entries_without_matching_comment_paths() {
    // Given an old-style registry and a path lookalike in a comment.
    let temp = TempDir::new().unwrap();
    let steam = root(&temp.path().join("steam"));
    let external = root(&temp.path().join("external"));
    game(&external, "42", "External");
    let quoted = serde_json::to_string(&external).unwrap();
    fs::write(
        steam.join("steamapps/libraryfolders.vdf"),
        format!("\"libraryfolders\" {{ // \"path\" \"/unregistered\"\n \"1\" {quoted} }}"),
    )
    .unwrap();
    // When the real context scans.
    let scan = SteamContext::open(&steam).unwrap().scan(None).unwrap();
    // Then only the registered library contributes its game.
    assert_eq!(scan.context.libraries.len(), 2);
    assert_eq!(scan.games[0].library.root, external);
}

#[test]
fn retains_games_with_explicit_uncertainty_for_malformed_account_vdf() {
    // Given a real game and truncated account metadata.
    let temp = TempDir::new().unwrap();
    let steam = root(temp.path());
    game(&steam, "42", "Example");
    account(&steam, "123", "valid");
    fs::write(
        steam.join("userdata/123/config/localconfig.vdf"),
        "\"UserLocalConfigStore\" { \"Software\" {",
    )
    .unwrap();
    // When the context scans.
    let scan = SteamContext::open(&steam).unwrap().scan(None).unwrap();
    // Then the game remains available without fabricated account settings.
    assert_eq!(scan.games.len(), 1);
    assert_eq!(scan.games[0].game.launch_options, None);
    assert!(
        scan.context
            .issues
            .contains(&DiscoveryIssue::MetadataInvalid)
    );
}

#[cfg(unix)]
#[test]
fn preserves_available_games_when_library_registry_is_denied() {
    use std::os::unix::fs::PermissionsExt;
    // Given an unreadable registry and an available main game.
    let temp = TempDir::new().unwrap();
    let steam = root(temp.path());
    game(&steam, "42", "Example");
    registry(&steam, &[&steam]);
    let file = steam.join("steamapps/libraryfolders.vdf");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    // When the registry is read by the ordinary user.
    let result = SteamContext::open(&steam).unwrap().scan(None);
    let denial = fs::read_to_string(&file);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    // Then native denial is explicit, and the available main game survives.
    let scan = result.unwrap();
    assert_eq!(denial.unwrap_err().kind(), ErrorKind::PermissionDenied);
    assert_eq!(scan.games.len(), 1);
    assert!(
        scan.context
            .issues
            .contains(&DiscoveryIssue::RegistryUnavailable)
    );
}
