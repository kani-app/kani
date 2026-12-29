#![allow(clippy::unwrap_used)]

//! Database and registry source lifecycle behavior, including disabled-source
//! classification and removal of the backend and installed artifact.

mod common;
use common::{SourceGoneView, insert_manga, insert_source, test_service};

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use kani_app::error::ServiceError;
use kani_app::source::{SourceBackend, YamlSource};
use kani_core::http::{SmartClient, Timings};
use kani_shared::ast::Expr;
use kani_shared_test::insert_user;
use kani_shared_test::origin::{Body, Response, TestOrigin};
use kani_yaml::yaml::model::{
    FieldSource, ValidatedEndpoint, ValidatedExtension, ValidatedField, ValidatedHnp,
    ValidatedTotalPages,
};
use kani_yaml::yaml::schema::ResponseType;

fn yaml_backend(name: &str) -> SourceBackend {
    let ext = ValidatedExtension {
        id: name.into(),
        name: name.into(),
        version: "1.0.0".into(),
        base_url: "http://127.0.0.1:1".into(),
        language: "en".into(),
        unrestricted_http: true,
        ..Default::default()
    };
    SourceBackend::Yaml(Box::new(YamlSource::new(
        Arc::new(ext),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
        Arc::new(kani_core::cache::InMemoryCache::new()),
        "test:".into(),
        HashMap::new(),
        true,
    )))
}

#[tokio::test]
async fn a_disabled_source_reports_disabled_not_not_found() {
    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "disabled-src").await;
    sqlx::query("UPDATE sources SET enabled = 0 WHERE id = ?")
        .bind(source_id)
        .execute(&svc.db)
        .await
        .unwrap();

    match svc.get_metadata(source_id).await {
        Err(ServiceError::SourceDisabled(id)) => assert_eq!(id, source_id),
        other => panic!("expected SourceDisabled, got {other:?}"),
    }

    match svc.get_metadata(999_999).await {
        Err(ServiceError::NotFound(_)) => {}
        other => panic!("expected NotFound for an unknown source, got {other:?}"),
    }
}

#[tokio::test]
async fn uninstall_removes_the_backend_and_the_artifact() {
    let svc = test_service().await;
    let user = insert_user(&svc.db, "admin").await;
    let name = "uninstall-me";
    let source_id = insert_source(&svc.db, name).await;
    svc.sources.insert(source_id, yaml_backend(name));

    let storage = svc.settings.read().await.wasm_storage_path.clone();
    let artifacts = ["yaml", "wasm"].map(|ext| storage.join(format!("{name}.{ext}")));
    for artifact in &artifacts {
        std::fs::write(artifact, b"artifact bytes").unwrap();
    }
    assert!(
        svc.sources.contains_key(source_id),
        "precondition: backend registered"
    );

    svc.delete_source(source_id, user).await.unwrap();

    assert!(
        !svc.sources.contains_key(source_id),
        "the backend was removed from the registry"
    );
    for artifact in &artifacts {
        assert!(!artifact.exists(), "{} was deleted", artifact.display());
    }
    let deleted_at: Option<String> =
        sqlx::query_scalar("SELECT deleted_at FROM sources WHERE id = ?")
            .bind(source_id)
            .fetch_one(&svc.db)
            .await
            .unwrap();
    assert!(deleted_at.is_some(), "the row was soft-deleted");
}

#[tokio::test]
async fn a_deleted_source_does_not_hang_an_in_flight_request() {
    let origin = TestOrigin::start().await;
    origin.set("/manga/m1", Response::status(200).body(Body::Stall));
    let svc = Arc::new(test_service().await);
    let user = insert_user(&svc.db, "admin").await;
    let source_id = insert_source(&svc.db, "stall-src").await;

    let ext = ValidatedExtension {
        id: "stall-src".into(),
        name: "stall-src".into(),
        version: "1.0.0".into(),
        base_url: origin.base(),
        language: "en".into(),
        unrestricted_http: true,
        manga_details: Some(details_endpoint()),
        ..Default::default()
    };
    let client = SmartClient::new(None)
        .unwrap()
        .with_allow_loopback_egress(true)
        .with_timings(Timings {
            request_timeout: Duration::from_millis(200),
            retry_base_delay: Duration::from_millis(1),
            retry_jitter: Duration::ZERO,
            ..Timings::default()
        });
    svc.sources.insert(
        source_id,
        SourceBackend::Yaml(Box::new(YamlSource::new(
            Arc::new(ext),
            client,
            Arc::new(kani_core::cache::InMemoryCache::new()),
            "test:".into(),
            HashMap::new(),
            true,
        ))),
    );

    let svc2 = svc.clone();
    let call = tokio::spawn(async move { svc2.get_manga_details(source_id, "m1").await });
    tokio::time::sleep(Duration::from_millis(50)).await;
    svc.delete_source(source_id, user).await.unwrap();

    let res = tokio::time::timeout(Duration::from_secs(5), call)
        .await
        .expect("the in-flight request must not hang")
        .unwrap();
    assert!(
        res.is_err(),
        "the stalled request is bounded by its timeout, got {res:?}"
    );
}

#[tokio::test]
async fn concurrent_installs_of_the_same_extension_serialise() {
    let origin = TestOrigin::start().await;
    origin.set(
        "/ext1.wasm",
        Response::status(200)
            .header("Content-Type", "application/wasm")
            .body(Body::Bytes(b"artifact bytes".to_vec()))
            .delay(Duration::from_millis(150)),
    );
    let svc = Arc::new(test_service().await);
    let index = serde_json::json!({
        "name": "R", "maintainer_key": "KEY",
        "extensions": [{
            "id": "ext1", "name": "Ext", "version": "1.0.0", "format": "wasm",
            "sha256": "00".repeat(32), "signature": "x", "author_key": "x", "url": "/ext1.wasm",
        }],
    })
    .to_string();
    let repo_id = common::seed_signed_repo(
        &svc.db,
        &origin.base(),
        serde_json::from_str(&index).unwrap(),
    )
    .await;

    let (a, b) = {
        let s1 = svc.clone();
        let s2 = svc.clone();
        let h1 =
            tokio::spawn(async move { s1.install_source_from_repo(repo_id, "ext1", None).await });
        let h2 =
            tokio::spawn(async move { s2.install_source_from_repo(repo_id, "ext1", None).await });
        (h1.await.unwrap(), h2.await.unwrap())
    };

    for res in [a, b] {
        match res {
            Err(ServiceError::Validation(msg)) => {
                assert!(msg.contains("Integrity"), "unexpected error: {msg}")
            }
            other => panic!("expected an integrity failure, got {other:?}"),
        }
    }
}

fn details_endpoint() -> ValidatedEndpoint {
    ValidatedEndpoint {
        body: None,
        route: "/manga/$manga_id$".into(),
        method: "GET".into(),
        headers: vec![],
        queries: vec![],
        filter_mapping: vec![],
        filter_format: None,
        response_type: ResponseType::Html,
        container: ".manga".into(),
        bindings: vec![],
        fields: vec![ValidatedField {
            name: "id".into(),
            source: FieldSource::Blueprint(Expr::lit("m1")),
            optional: false,
        }],
        scalars: vec![],
        has_next_page: ValidatedHnp::Static(false),
        total_pages: ValidatedTotalPages::None,
        pagination: None,
        composite_id_decodes: vec![],
        then_steps: vec![],
        for_each_steps: vec![],
        via: None,
        page_url: None,
        script_name: None,
        timeout_ms: 10_000,
        auto_scroll: true,
    }
}

enum Artifact {
    Yaml(&'static str),
    Wasm(Vec<u8>),
}

async fn install(svc: &kani_app::service::AppService, artifact: &Artifact) -> i64 {
    match artifact {
        Artifact::Yaml(text) => svc
            .install_yaml_source(text.as_bytes(), None)
            .await
            .unwrap(),
        Artifact::Wasm(bytes) => svc.install_wasm_source(bytes, None).await.unwrap(),
    }
}

async fn reinstalling_restores_the_manga(artifact: Artifact) {
    let svc = test_service().await;
    let user = insert_user(&svc.db, "admin").await;
    let source_id = install(&svc, &artifact).await;
    let manga = insert_manga(&svc.db, source_id, "m1", "Held Series").await;
    assert_eq!(
        SourceGoneView::of_only_manga(&svc, manga).await,
        SourceGoneView::LIVE
    );

    svc.delete_source(source_id, user).await.unwrap();
    assert_eq!(
        SourceGoneView::of_only_manga(&svc, manga).await,
        SourceGoneView::GONE
    );

    assert_eq!(install(&svc, &artifact).await, source_id);
    assert_eq!(
        SourceGoneView::of_only_manga(&svc, manga).await,
        SourceGoneView::LIVE
    );
}

#[tokio::test]
async fn reinstalling_a_deleted_yaml_source_restores_its_manga() {
    reinstalling_restores_the_manga(Artifact::Yaml(
        "id: comes-back\nname: Comes Back\nversion: \"1.0.0\"\nbase_url: \"http://127.0.0.1:1\"\n",
    ))
    .await;
}

#[tokio::test]
async fn reinstalling_a_deleted_wasm_source_restores_its_manga() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../wasm_sources/fixture.wasm");
    let bytes = std::fs::read(path)
        .expect("wasm_sources/fixture.wasm: cargo run -p kani-cli -- build kani-fixture-source");
    reinstalling_restores_the_manga(Artifact::Wasm(bytes)).await;
}

const DELETED_WITH_SOURCE: &[&str] = &[
    "source_health",
    "source_preferences",
    "source_circuit_breakers",
    "user_favourite_sources",
];
const KEPT_AFTER_DELETE: &[&str] = &["manga"];

const RESET_COLUMNS: &[&str] = &[
    "enabled",
    "download_concurrency",
    "load_error",
    "browser_enabled",
    "local_hosts",
    "unrestricted_approved",
    "origin_repo",
    "author_key",
    "available_version",
    "available_repo_id",
];
const KEPT_COLUMNS: &[&str] = &[
    "id",
    "name",
    "version",
    "base_url",
    "unrestricted_http",
    "deleted_at",
    "mihon_source_id",
    "icon",
    "description",
    "languages",
    "schema_version",
];

async fn configured_source(db: &sqlx::SqlitePool) -> i64 {
    insert_user(db, "reader").await;
    let id = insert_source(db, "configured").await;
    sqlx::query(
        "UPDATE sources SET enabled = 1, download_concurrency = 7, \
         load_error = 'broken', browser_enabled = 0, unrestricted_approved = 1, \
         local_hosts = '[\"nas.lan:80\"]', origin_repo = 'https://repo.example', \
         author_key = 'key', available_version = '2.0.0', available_repo_id = 1 WHERE id = ?",
    )
    .bind(id)
    .execute(db)
    .await
    .unwrap();
    for insert in [
        "INSERT INTO source_preferences (source_id, key, value) VALUES (?, 'token', 'secret')",
        "INSERT INTO source_health (source_id, consecutive_error_count) VALUES (?, 3)",
        "INSERT INTO user_favourite_sources (source_id, user_id) SELECT ?, id FROM users",
        "INSERT INTO source_circuit_breakers (source_id, state, failure_count, next_retry_at) \
         VALUES (?, 'open', 5, unixepoch() + 3600)",
    ] {
        sqlx::query(insert).bind(id).execute(db).await.unwrap();
    }
    id
}

#[tokio::test]
async fn deleting_a_source_clears_everything_it_owns() {
    let db = common::test_db().await;
    let id = configured_source(&db).await;
    insert_manga(&db, id, "m1", "Kept Series").await;
    let svc = kani_app::service::AppService::new_for_test(db).await;
    let user = insert_user(&svc.db, "admin").await;
    let lifetime = Duration::from_secs(600);
    svc.ext_cache
        .put("configured:auth", "token", b"secret".to_vec(), lifetime)
        .await;
    assert_eq!(svc.job_manager.circuit_state(id).as_deref(), Some("open"));

    svc.delete_source(id, user).await.unwrap();

    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT t.name FROM sqlite_master t \
         LEFT JOIN pragma_table_info(t.name) c LEFT JOIN pragma_foreign_key_list(t.name) f \
         WHERE t.type = 'table' AND (c.name = 'source_id' OR f.\"table\" = 'sources')",
    )
    .fetch_all(&svc.db)
    .await
    .unwrap();
    assert!(tables.len() >= 4, "the schema query found {tables:?}");
    for table in &tables {
        let deleted = DELETED_WITH_SOURCE.contains(&table.as_str());
        assert!(
            deleted || KEPT_AFTER_DELETE.contains(&table.as_str()),
            "{table} refers to a source: decide whether deleting the source deletes its rows"
        );
        let rows: i64 =
            sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table} WHERE source_id = ?"))
                .bind(id)
                .fetch_one(&svc.db)
                .await
                .unwrap();
        assert_eq!(rows == 0, deleted, "{table} has {rows} rows left");
    }

    let columns: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT name, dflt_value FROM pragma_table_info('sources')")
            .fetch_all(&svc.db)
            .await
            .unwrap();
    for (column, default) in columns {
        let reset = RESET_COLUMNS.contains(&column.as_str());
        assert!(
            reset || KEPT_COLUMNS.contains(&column.as_str()),
            "sources.{column}: decide whether deleting the source resets it"
        );
        if reset {
            let default = default.unwrap_or_else(|| "NULL".into());
            let is_default: bool = sqlx::query_scalar(&format!(
                "SELECT {column} IS {default} FROM sources WHERE id = ?"
            ))
            .bind(id)
            .fetch_one(&svc.db)
            .await
            .unwrap();
            assert!(is_default, "sources.{column} was not reset to {default}");
        }
    }

    assert_eq!(svc.job_manager.circuit_state(id), None);
    assert_eq!(svc.ext_cache.get("configured:auth", "token").await, None);
}

#[tokio::test]
async fn a_source_whose_file_cannot_be_removed_stays_until_a_retry_succeeds() {
    let svc = test_service().await;
    let user = insert_user(&svc.db, "admin").await;
    let id = insert_source(&svc.db, "stubborn").await;
    svc.sources.insert(id, yaml_backend("stubborn"));
    let storage = svc.settings.read().await.wasm_storage_path.clone();
    let blocker = storage.join("stubborn.yaml");
    std::fs::create_dir(&blocker).unwrap();

    svc.delete_source(id, user)
        .await
        .expect_err("a failed removal is reported");
    assert!(
        svc.get_source(id).await.is_ok(),
        "the source is still listed"
    );
    assert!(svc.sources.contains_key(id), "and still works");

    std::fs::remove_dir(&blocker).unwrap();
    svc.delete_source(id, user).await.unwrap();
    assert!(svc.get_source(id).await.is_err());
    assert!(!svc.sources.contains_key(id));
}

#[derive(Clone, Copy)]
enum Removal {
    Disable,
    Delete,
}

async fn a_domains_limit_lasts_as_long_as_its_sources(removal: Removal) {
    let svc = test_service().await;
    let user = insert_user(&svc.db, "admin").await;
    let mut ids = Vec::new();
    for (name, url, rps) in [
        ("first", "https://api.shared.example", 1),
        ("second", "https://www.shared.example", 2),
        ("unrelated", "https://other.example", 1),
    ] {
        let yaml = format!(
            "id: {name}\nname: {name}\nversion: \"1.0.0\"\nbase_url: \"{url}\"\n\
             metadata:\n  rate_limit:\n    rps: {rps}\n    burst: 1\n    max_concurrent: 1\n"
        );
        ids.push(
            svc.install_yaml_source(yaml.as_bytes(), None)
                .await
                .unwrap(),
        );
    }
    let limited = || svc.smart_client.rate_states.contains_key("shared.example");
    let remove = async |id| match removal {
        Removal::Disable => svc.toggle_source_enabled(id, false).await.unwrap(),
        Removal::Delete => svc.delete_source(id, user).await.unwrap(),
    };

    remove(ids[0]).await;
    assert!(limited(), "the second source still uses the domain");
    remove(ids[1]).await;
    assert!(!limited(), "no source uses the domain any more");
}

#[tokio::test]
async fn disabling_a_source_keeps_a_rate_limit_another_source_needs() {
    a_domains_limit_lasts_as_long_as_its_sources(Removal::Disable).await;
}

#[tokio::test]
async fn deleting_a_source_keeps_a_rate_limit_another_source_needs() {
    a_domains_limit_lasts_as_long_as_its_sources(Removal::Delete).await;
}

#[tokio::test]
async fn every_user_keeps_the_favourites_that_were_shared() {
    const PER_USER: i64 = 20261230000001;
    let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
    let migrations = sqlx::migrate!("../migrations");
    for old in migrations.iter().filter(|m| m.version < PER_USER) {
        sqlx::raw_sql(&old.sql).execute(&db).await.unwrap();
    }
    sqlx::raw_sql(
        "INSERT INTO users (id, username, email, password_hash, change_id) \
             VALUES (11, 'a', 'a@test.local', 'x', x'00'), (12, 'b', 'b@test.local', 'x', x'00'); \
         INSERT INTO sources (id, name, version, base_url, favourited, deleted_at) \
             VALUES (1, 'liked', '1', '', 1, NULL), (2, 'plain', '1', '', 0, NULL), \
                    (3, 'removed', '1', '', 1, '2026-01-01');",
    )
    .execute(&db)
    .await
    .unwrap();

    let new = migrations.iter().find(|m| m.version == PER_USER).unwrap();
    sqlx::raw_sql(&new.sql).execute(&db).await.unwrap();

    let kept: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT user_id, source_id FROM user_favourite_sources WHERE user_id > 10 ORDER BY user_id",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(kept, [(11, 1), (12, 1)]);
}
