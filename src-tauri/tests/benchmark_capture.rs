#[path = "benchmark_capture/events.rs"]
mod events;
#[path = "benchmark_capture/failures.rs"]
mod failures;
#[path = "benchmark_capture/fixture.rs"]
mod fixture;
#[path = "benchmark_capture/publication.rs"]
mod publication;
#[path = "benchmark_capture/scenarios.rs"]
mod scenarios;
#[path = "benchmark_capture/writer.rs"]
mod writer;

#[test]
fn close_write_imports_once_and_restores_only_owned_keys() {
    scenarios::completed();
}
#[test]
fn interrupted_writer_requires_explicit_verified_finalization() {
    scenarios::interrupted();
}
#[test]
fn missed_close_is_discovered_incomplete_without_inventing_creation() {
    scenarios::missed_close();
}
#[test]
fn cancel_joins_observer_and_preserves_unrelated_text() {
    scenarios::cancelled();
}
#[test]
fn one_close_cannot_finalize_another_open_writer() {
    scenarios::two_writers();
}
#[test]
fn foreign_owned_edit_is_preserved_and_blocks_import() {
    failures::foreign_edit();
}
#[test]
fn changed_output_root_and_game_are_never_reused() {
    failures::changed_authority();
}
#[test]
fn ambiguous_configuration_and_missing_tool_leave_launch_unchanged() {
    failures::invalid_preparation();
}
#[test]
fn switched_account_game_and_revision_refuse_activation() {
    failures::switched_selection();
}
#[test]
fn malformed_log_and_failed_sql_never_report_success() {
    failures::import_errors();
}
#[test]
fn only_one_owned_observer_is_armed_and_cancel_can_resume() {
    failures::observer_ownership();
}
#[test]
fn writer_break_during_real_sql_wait_cannot_publish_a_final_capture() {
    publication::writer_break();
}
