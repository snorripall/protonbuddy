use super::*;
use crate::models::SystemInfo;

fn system(gamemode: bool) -> SystemInfo {
    SystemInfo {
        has_gamemode: gamemode,
        has_mangohud: true,
        cpu_brand: "fixed fixture".into(),
        ram_total_bytes: 0,
        distro: "arch".into(),
        kernel_version: "fixture".into(),
        gpu: None,
        gpu_vendor: None,
        gpu_driver: None,
        gpu_driver_version: None,
        compositor: None,
    }
}

#[test]
fn human_options_contain_only_optional_detected_tools() {
    // Given
    let info = system(true);
    let context = PolicyContext {
        system: &info,
        runtime: RuntimeEvidence::Unknown,
    };
    // When
    let result = optimize_game_with_context(12345, "%command%", &context);
    // Then
    assert_eq!(result.human_options(), "gamemoderun");
    assert_eq!(result.policy.proposals.len(), 1);
    assert!(result.compat_warnings.is_empty());
}

#[test]
fn missing_tools_emit_no_generic_logging_or_game_specific_rule() {
    // Given
    let info = system(false);
    let context = PolicyContext {
        system: &info,
        runtime: RuntimeEvidence::Unknown,
    };
    // When
    let result = optimize_game_with_context(12345, "%command%", &context);
    // Then
    assert_eq!(result.human_options(), "");
    assert!(result.policy.proposals.is_empty());
}

#[test]
fn typed_result_preserves_existing_text_and_does_not_select_proposals() {
    // Given
    let input = "DXVK_ASYNC=0 CUSTOM='two words' %command% --tail";
    let info = system(true);
    let context = PolicyContext {
        system: &info,
        runtime: RuntimeEvidence::Unknown,
    };
    // When
    let result = optimize_game_with_context(620, input, &context);
    // Then
    assert_eq!(result.game_id, 620);
    assert_eq!(result.policy.original.as_bytes(), input.as_bytes());
    assert_eq!(result.policy.selected.len(), 3);
    assert_eq!(result.policy.proposals.len(), 1);
    assert_eq!(result.policy.selected[0].raw, "DXVK_ASYNC=0");
}

#[test]
fn invalid_game_id_fails_before_live_host_detection() {
    // Given
    let input = "not-a-game";
    // When
    let result = optimize_game(input.to_owned());
    // Then
    assert!(result.is_err());
}

#[test]
fn niri_context_surfaces_compat_notes_without_rewriting_options() {
    // Given
    let mut info = system(true);
    info.compositor = Some("niri".into());
    let context = PolicyContext {
        system: &info,
        runtime: RuntimeEvidence::Unknown,
    };
    // When
    let result = optimize_game_with_context(12345, "%command%", &context);
    // Then — still proposes gamemoderun; Steam text is not rewritten.
    assert_eq!(result.human_options(), "gamemoderun");
    assert!(
        result
            .compat_warnings
            .iter()
            .any(|w| w.fact_id == "niri-steamlink-x11-capture")
    );
    assert!(
        result
            .compat_warnings
            .iter()
            .any(|w| w.fact_id == "niri-gamemoderun-session")
    );
    assert!(result.human_report().contains("--- Compat Notes ---"));
    assert!(result.human_report().contains("Steam Link"));
}
