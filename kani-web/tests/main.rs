#![allow(clippy::unwrap_used)]

mod common;

mod admin_api_tests;
mod api_token_auth_tests;
mod api_tokens_api_tests;
mod auth_api_tests;
mod auth_guard_contract_tests;
mod backup_schedule_api_tests;
mod bookmarks_notes_api_tests;
mod chapters_api_tests;
mod cli_tests;
mod client_ip_api_tests;
mod collections_api_tests;
mod csrf_api_tests;
mod db_admin_api_tests;
mod error_response_tests;
mod etag_tests;
mod export_api_tests;
mod idempotency_tests;
mod image_proxy_tests;
mod integrity_api_tests;
mod jobs_api_tests;
mod library_api_tests;
mod metadata_api_tests;
mod migration_api_tests;
mod missing_resource_contract_tests;
mod observability_api_tests;
mod one_way_contract_tests;
mod opds_api_tests;
mod opds_client_tests;
mod opds_pse_api_tests;
mod opds_stability_tests;
mod openapi_coverage_tests;
mod pagination_contract_tests;
mod permission_contract_tests;
mod permission_guard_contract_tests;
mod personal_api_tests;
mod proxy_tests;
mod quality_api_tests;
mod reader_prefs_api_tests;
mod refresh_api_tests;
mod repo_api_tests;
mod restore_api_tests;
mod saved_searches_api_tests;
mod scanlators_api_tests;
mod series_lists_api_tests;
mod session_touch_tests;
mod settings_api_tests;
mod source_favourites_api_tests;
mod sources_api_tests;
mod sse_contract_tests;
mod storage_integrity_api_tests;
mod suppressed_api_tests;
mod system_api_tests;
mod trackers_api_tests;
mod trash_api_tests;
mod ui_themes_api_tests;
mod updates_api_tests;
mod ux_api_tests;
mod volumes_api_tests;

#[test]
fn every_test_file_is_compiled() {
    kani_shared_test::assert_every_test_file_is_compiled(env!("CARGO_MANIFEST_DIR"));
}
