#![allow(clippy::unwrap_used)]

mod common;

mod api_token_tests;
mod archive_tests;
mod backup_import_tests;
mod bookmarks_notes_tests;
mod categories_filters_tests;
mod challenge_pipeline_tests;
mod chapter_stream_events_tests;
mod chapters_tests;
mod cover_fetch_tests;
mod db_tuning_tests;
mod downloads_tests;
mod edits_tests;
mod email_dispatch_tests;
mod external_services_tests;
mod for_each_dedup_tests;
mod fts5_tests;
mod global_scanlator_tests;
mod global_search_tests;
mod import_resolve_tests;
mod integrity_tests;
mod io_budget_tests;
mod jobs_tests;
mod library_cache_tests;
mod library_tests;
mod live_browser_capture_tests;
mod live_source_tests;
mod live_yaml_source_e2e_tests;
mod malformed_source_tests;
mod metadata_enrich_tests;
mod migration_tests;
mod migrations_tests;
mod mihon_import_tests;
mod opds_pse_tests;
mod page_cache_coherence_tests;
mod path_migration_tests;
mod personal_tests;
mod progress_tests;
mod quality_tests;
mod reader_prefs_tests;
mod reading_position_tests;
mod reading_progress_remap_tests;
mod removal_tests;
mod replacement_tests;
mod repo_artifacts_tests;
mod repo_install_tests;
mod repo_refresh_tests;
mod resume_tests;
mod scan_loop_tests;
mod scan_workflows_tests;
mod settings_tests;
mod source_activation_tests;
mod source_lifecycle_tests;
mod source_origin_tests;
mod source_status_tests;
mod sources_tests;
mod thumbnail_tests;
mod tracker_reauth_tests;
mod tracker_tests;
mod trackers_tests;
mod transport_resilience_tests;
mod ui_themes_tests;
mod wasm_conformance_tests;
mod wasm_lifecycle_tests;
mod wasm_restart_tests;
mod webhook_delivery_tests;
mod webhook_ssrf_tests;
mod yaml_source_tests;
mod yaml_unification_tests;

#[test]
fn every_test_file_is_compiled() {
    kani_shared_test::assert_every_test_file_is_compiled(env!("CARGO_MANIFEST_DIR"));
}
