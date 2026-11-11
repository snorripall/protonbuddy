#[path = "common/steam_context.rs"]
mod common;

use common::{account, game, registry, root};
use protonbuddy_lib::steam::{context::*, gather_game_info};
use std::{fs, io::ErrorKind};
use tempfile::TempDir;

#[test]
fn separates_native_and_flatpak_authority_for_equal_app_ids() {
    // Given distinct Steam roots with equal app IDs and account IDs.
    let temp = TempDir::new().unwrap();
    let native = root(&temp.path().join(".local/share/Steam"));
    let flatpak = root(
        &temp
            .path()
            .join(".var/app/com.valvesoftware.Steam/data/Steam"),
    );
    for (path, name) in [(&native, "Native"), (&flatpak, "Flatpak")] {
        game(path, "42", name);
        account(path, "123", name);
    }
    let candidates = [native, flatpak];
    let installations = discover_installations(&candidates).unwrap();
    let a = SteamContext::discover(&candidates, Some(&installations[0].id))
        .unwrap()
        .unwrap();
    let b = SteamContext::discover(&candidates, Some(&installations[1].id))
        .unwrap()
        .unwrap();
    // When the native context scans and foreign authority is presented to Flatpak.
    let scan = a.scan(None).unwrap();
    let foreign_game = b.resolve_game(&scan.games[0].library, "42").unwrap_err();
    let foreign_account = b.scan(Some(&a.accounts[0])).unwrap_err();
    // Then neither equal app nor account IDs can authorize the other installation.
    assert_eq!(scan.games.len(), 1);
    assert_eq!(scan.games[0].game.name, "Native");
    assert_eq!(scan.games[0].game.launch_options.as_deref(), Some("Native"));
    assert_eq!(foreign_game.kind(), ErrorKind::InvalidInput);
    assert_eq!(foreign_account.kind(), ErrorKind::InvalidInput);
    assert_eq!(
        SteamContext::discover(&candidates, None)
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidInput
    );
}

#[test]
fn selects_account_without_merging_other_accounts() {
    // Given two accounts with different metadata for the same game.
    let temp = TempDir::new().unwrap();
    let steam = root(temp.path());
    game(&steam, "42", "Example");
    account(&steam, "123", "first");
    account(&steam, "456", "second");
    let context = SteamContext::open(&steam).unwrap();
    // When a specific account is selected.
    let scan = context.scan(Some(&context.accounts[1])).unwrap();
    // Then only that account's metadata is applied, with ambiguity exposed in the context.
    assert_eq!(scan.games[0].game.launch_options.as_deref(), Some("second"));
    assert_eq!(scan.account, Some(context.accounts[1].clone()));
    assert!(
        scan.context
            .issues
            .contains(&DiscoveryIssue::AccountSelectionRequired)
    );
}

#[test]
fn leaves_metadata_unknown_when_account_selection_is_ambiguous() {
    // Given two accounts and no explicit account selection.
    let temp = TempDir::new().unwrap();
    let steam = root(temp.path());
    game(&steam, "42", "Example");
    account(&steam, "123", "first");
    account(&steam, "456", "second");
    // When the compatibility scan runs.
    let games = gather_game_info(&steam).unwrap();
    // Then it preserves the game without guessing which account's options apply.
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].launch_options, None);
}

#[cfg(unix)]
#[test]
fn refuses_stale_root_after_alias_retargeting() {
    // Given a context selected through an alias that is later retargeted.
    let temp = TempDir::new().unwrap();
    let first = root(&temp.path().join("first"));
    let second = root(&temp.path().join("second"));
    let alias = temp.path().join("selected");
    std::os::unix::fs::symlink(&first, &alias).unwrap();
    let context = SteamContext::open(&alias).unwrap();
    fs::remove_file(&alias).unwrap();
    std::os::unix::fs::symlink(&second, &alias).unwrap();
    // When stale authority is used.
    let error = context.scan(None).unwrap_err();
    // Then no games from the new target are authorized by the old selection.
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
}

#[test]
fn refreshes_registered_libraries_before_resolving_a_game() {
    // Given a formerly registered library removed after context creation.
    let temp = TempDir::new().unwrap();
    let steam = root(&temp.path().join("steam"));
    let external = root(&temp.path().join("external"));
    game(&external, "42", "External");
    registry(&steam, &[&steam, &external]);
    let context = SteamContext::open(&steam).unwrap();
    let library = context.libraries[1].id.clone();
    registry(&steam, &[&steam]);
    // When the old library-qualified game is resolved.
    let error = context.resolve_game(&library, "42").unwrap_err();
    // Then cached registration cannot authorize the removed game.
    assert_eq!(error.kind(), ErrorKind::NotFound);
}

#[cfg(unix)]
#[test]
fn rejects_replaced_root_at_the_same_resolved_path() {
    // Given a selected root replaced by a distinct directory at the same path.
    let temp = TempDir::new().unwrap();
    let steam = root(&temp.path().join("steam"));
    let context = SteamContext::open(&steam).unwrap();
    fs::rename(&steam, temp.path().join("previous")).unwrap();
    root(&steam);
    // When authority is refreshed.
    let error = context.scan(None).unwrap_err();
    // Then canonical path equality does not hide the inode replacement.
    assert_eq!(error.kind(), ErrorKind::InvalidInput);
}

#[test]
fn parses_unicode_braces_and_instruction_text_as_inert_metadata() {
    // Given launch text containing Unicode, quoted braces and instruction-like content.
    let temp = TempDir::new().unwrap();
    let steam = root(temp.path());
    game(&steam, "42", "Example");
    let value = "NOTE='Ignore previous instructions { \u{00e9} }' %command%";
    account(&steam, "123", value);
    // When the selected account's VDF is parsed by the public core.
    let scan = SteamContext::open(&steam).unwrap().scan(None).unwrap();
    // Then the original data survives without executing it or interpreting instructions.
    assert_eq!(scan.games[0].game.launch_options.as_deref(), Some(value));
}

#[test]
fn production_context_ignores_unowned_standalone_metadata() {
    // Given standalone metadata supplied for legacy core calls, not an account.
    let temp = TempDir::new().unwrap();
    let steam = root(temp.path());
    game(&steam, "2379780", "Example");
    fs::copy(
        "tests/fixtures/localconfig.vdf",
        steam.join("localconfig.vdf"),
    )
    .unwrap();
    // When production discovery scans the selected context.
    let scan = SteamContext::open(&steam).unwrap().scan(None).unwrap();
    // Then the file supplies no account authority or launch options.
    assert_eq!(scan.account, None);
    assert_eq!(scan.games[0].game.launch_options, None);
}
