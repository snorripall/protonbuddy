use super::super::{ToggleKey, apply_toggle, compose_launch_options};
use super::*;

#[test]
fn draft_accepts_empty_env_and_quoted_unicode_when_literal() {
    // Given literal fields with an explicit empty value and quoted whitespace.
    let fields = [
        (OverrideKind::Env, "EMPTY", "", "EMPTY="),
        (
            OverrideKind::Env,
            "LABEL",
            "'two words 日本語'",
            "LABEL='two words 日本語'",
        ),
        (
            OverrideKind::Argument,
            "--name",
            "'two words'",
            "--name 'two words'",
        ),
    ];
    for (category, key, value, expected) in fields {
        // When parsing an add-bar draft.
        let result = draft(category, key, value);
        // Then its exact literal spelling survives.
        assert_eq!(result, Ok(expected.into()));
    }
}

#[test]
fn draft_rejects_shell_grammar_when_entered_in_any_field() {
    // Given controls, expansions, incomplete quoting and multiple words.
    let invalid = [
        "a;b",
        "$(touch nope)",
        "$HOME",
        "`id`",
        "if",
        "a && b",
        "'unfinished",
        "a b",
        "a\n",
        "a\\",
        "%command%",
    ];
    for raw in invalid {
        for category in [OverrideKind::Wrapper, OverrideKind::Argument] {
            // When parsing the same literal boundary used by Add and Enter.
            let result = draft(category, raw, "");
            // Then no command-shaped input is accepted.
            assert!(result.is_err(), "{category:?}: {raw:?}");
        }
    }
}

#[test]
fn reconciliation_preserves_unrelated_bytes_when_a_toggle_changes() {
    // Given noncanonical whitespace, token order and quoted literal content.
    let original = "KEEP='two words'\tDXVK_ASYNC=1  qa-wrapper %command%  -novid";
    let previous = "DXVK_ASYNC=1 KEEP='two words' qa-wrapper %command% -novid";
    let desired = "KEEP='two words' qa-wrapper %command% -novid";
    // When removing a managed toggle.
    let result = reconcile(original, previous, desired);
    // Then only that token is removed, not unrelated literal text or whitespace.
    assert_eq!(result, "KEEP='two words'\t  qa-wrapper %command%  -novid");
}

#[test]
fn reconciliation_removes_repeated_managed_wrappers_when_gamemode_is_disabled() {
    // Given repeated managed wrappers alongside repeated manual tokens and literal text.
    let original = "KEEP='gamemoderun two words'\tgamemoderun  repeat\tgamemoderun repeat %command%  gamemoderun -same\t -same";
    let (mut toggles, env, wrappers, args) = parse_options(original);
    let previous = compose_launch_options(&toggles, &env, &wrappers, &args);
    // When disabling GameMode through the same toggle operation used by the view.
    apply_toggle(&mut toggles, ToggleKey::GameMode, false);
    let desired = compose_launch_options(&toggles, &env, &wrappers, &args);
    let result = reconcile(original, &previous, &desired);
    // Then all managed occurrences disappear without changing manual tokens or spacing.
    assert_eq!(
        result,
        "KEEP='gamemoderun two words'\t  repeat\t repeat %command%  gamemoderun -same\t -same"
    );
}

#[test]
fn reconciliation_preserves_a_same_spelling_wrapper_remaining_in_the_model() {
    // Given a managed occurrence and a same-spelling manual occurrence.
    let original = "gamemoderun\tgamemoderun  repeat %command% -same\t -same";
    let previous = "gamemoderun gamemoderun repeat %command% -same -same";
    let desired = "gamemoderun repeat %command% -same -same";
    // When the model removes only one occurrence.
    let result = reconcile(original, previous, desired);
    // Then the remaining occurrence and unrelated literal bytes survive.
    assert_eq!(result, "gamemoderun\t  repeat %command% -same\t -same");
}

#[test]
fn deletion_targets_underlying_duplicate_index_when_category_filtered() {
    // Given repeated wrappers and arguments with distinguishable whitespace.
    let text = "QA=1 repeat\t repeat %command% -same\t -same";
    // When removing only the second argument, independent of filtered row position.
    let result = replace_row(
        text,
        RowId {
            kind: OverrideKind::Argument,
            index: 1,
        },
        &[1, 1],
        "",
    );
    // Then the first occurrence and all wrappers survive exactly.
    assert_eq!(
        result.as_deref(),
        Some("QA=1 repeat\t repeat %command% -same\t ")
    );
}

#[test]
fn wrapper_deletion_skips_managed_tokens_and_preserves_repeated_rows() {
    // Given a managed wrapper and repeated multi-token manual wrappers.
    let text = "QA=1 gamemoderun repeat --one\t repeat --one %command% -novid";
    // When deleting the second underlying manual row.
    let result = replace_row(
        text,
        RowId {
            kind: OverrideKind::Wrapper,
            index: 1,
        },
        &[2, 2],
        "",
    );
    // Then the managed wrapper and first row remain exact.
    assert_eq!(
        result.as_deref(),
        Some("QA=1 gamemoderun repeat --one\t  %command% -novid")
    );
}

#[test]
fn managed_vram_is_excluded_only_when_it_owns_the_whole_assignment() {
    // Given a managed-only assignment and a mixed manual/managed assignment.
    let pure = protonbuddy_lib::models::EnvVarEntry {
        key: "DXVK_CONFIG".into(),
        value: "'dxgi.maxDeviceMemory = 8192'".into(),
    };
    let mixed = protonbuddy_lib::models::EnvVarEntry {
        key: "DXVK_CONFIG".into(),
        value: "'dxgi.maxDeviceMemory = 8192; dxgi.maxFrameRate = 60'".into(),
    };
    // When determining manual ownership.
    let ownership = (managed_env(&pure), managed_env(&mixed));
    // Then unrelated DXVK_CONFIG content remains a manual row.
    assert_eq!(ownership, (true, false));
}

#[test]
fn snapshot_static_validation_rejects_missing_or_duplicate_targets() {
    // Given command text retained without repair.
    for text in ["QA=1", "%command% %command%", "echo $(id) %command%"] {
        let snapshot = CommandSnapshot::new(text.into());
        // When checking whether literal edits are permitted.
        let editable = snapshot.editable();
        // Then invalid input is retained but never represented as validated.
        assert!(!editable, "{text}");
    }
}
