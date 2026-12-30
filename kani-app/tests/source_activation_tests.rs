//! Every way of making a source live ends in the same state, for both artifact formats.

use crate::common;
use common::{fixture_wasm, start_in};

use std::path::Path;

use kani_app::events::AppEvent;
use kani_app::service::AppService;

fn yaml(version: &str, extra: &str) -> String {
    format!(
        "id: fixture\nname: Fixture\nversion: \"{version}\"\n\
         base_url: \"https://api.fixture.example\"\nmihon_source_id: 4242\n{extra}"
    )
}

const LIMIT: &str = "rate_limit:\n  rps: 2\n  burst: 3\n  max_concurrent: 1\n";

fn described(version: &str) -> String {
    yaml(
        version,
        &format!(
            "metadata:\n  description: A fixture\n  languages: [en, fr]\n{}",
            indent(LIMIT)
        ),
    )
}

fn indent(block: &str) -> String {
    block.lines().map(|l| format!("  {l}\n")).collect()
}

#[derive(Debug, PartialEq, sqlx::FromRow)]
struct Row {
    version: String,
    base_url: String,
    enabled: bool,
    unrestricted_http: bool,
    mihon_source_id: Option<i64>,
    icon: Option<String>,
    description: Option<String>,
    languages: Option<String>,
    schema_version: i64,
    load_error: Option<String>,
}

#[derive(Debug, PartialEq)]
struct State {
    row: Row,
    status: String,
    kind: Option<&'static str>,
    limited: Vec<String>,
    problems: Vec<String>,
    preferences: usize,
}

async fn state(svc: &AppService, id: i64) -> State {
    let row = sqlx::query_as(
        "SELECT version, base_url, enabled, unrestricted_http, mihon_source_id, icon, \
         description, languages, schema_version, load_error FROM sources WHERE id = ?",
    )
    .bind(id)
    .fetch_one(&svc.db)
    .await
    .unwrap();
    State {
        row,
        status: svc.get_source(id).await.unwrap().status,
        kind: svc.sources.get_backend(id).map(|b| b.backend_kind()),
        limited: svc
            .smart_client
            .rate_states
            .iter()
            .map(|e| e.key().clone())
            .collect(),
        problems: svc
            .degradations
            .list()
            .into_iter()
            .filter(|d| d.id.starts_with("source_load"))
            .map(|d| d.detail)
            .collect(),
        preferences: svc.get_source_pref_schema(id).await.unwrap().len(),
    }
}

async fn install(svc: &AppService, file: &str, bytes: &[u8]) -> i64 {
    if file.ends_with(".yaml") {
        svc.install_yaml_source(bytes, None).await.unwrap()
    } else {
        svc.install_wasm_source(bytes, None).await.unwrap()
    }
}

async fn every_path_ends_in_the_same_state(file: &str, bytes: Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    let svc = start_in(dir.path()).await;
    let user = common::insert_user(&svc.db, "admin").await;
    let id = install(&svc, file, &bytes).await;
    if svc.get_source(id).await.unwrap().unrestricted_http {
        svc.approve_unrestricted_access(id, user).await.unwrap();
    }
    let installed = state(&svc, id).await;
    assert_eq!(installed.status, "on");
    assert_eq!(installed.limited.len(), 1, "the declared limit applies");

    svc.toggle_source_enabled(id, false).await.unwrap();
    assert!(
        state(&svc, id).await.limited.is_empty(),
        "the limit is gone"
    );
    svc.toggle_source_enabled(id, true).await.unwrap();
    assert_eq!(state(&svc, id).await, installed, "after off and on");

    svc.reload_source(id).await.unwrap();
    assert_eq!(state(&svc, id).await, installed, "after a reload");

    install(&svc, file, &bytes).await;
    assert_eq!(state(&svc, id).await, installed, "after a reinstall");
    drop(svc);

    let svc = start_in(dir.path()).await;
    assert_eq!(state(&svc, id).await, installed, "after a restart");

    svc.toggle_source_enabled(id, false).await.unwrap();
    let off = state(&svc, id).await;
    drop(svc);
    let svc = start_in(dir.path()).await;
    assert_eq!(state(&svc, id).await, off, "off, after a restart");
    drop(svc);

    let dropped = tempfile::tempdir().unwrap();
    drop(start_in(dropped.path()).await);
    std::fs::write(dropped.path().join("wasm").join(file), &bytes).unwrap();
    let svc = start_in(dropped.path()).await;
    let user = common::insert_user(&svc.db, "admin").await;
    let id = svc.list_sources().await.unwrap()[0].id;
    if installed.row.unrestricted_http {
        svc.approve_unrestricted_access(id, user).await.unwrap();
    }
    assert_eq!(state(&svc, id).await, installed, "found on disk");
}

#[tokio::test]
async fn every_path_ends_in_the_same_state_for_yaml() {
    every_path_ends_in_the_same_state("fixture.yaml", described("1.0.0").into_bytes()).await;
}

#[tokio::test]
async fn every_path_ends_in_the_same_state_for_wasm() {
    every_path_ends_in_the_same_state("fixture.wasm", fixture_wasm()).await;
}

#[tokio::test]
async fn an_update_that_drops_its_rate_limit_stops_applying_it() {
    let svc = common::test_service().await;
    let limited = || svc.smart_client.rate_states.contains_key("fixture.example");
    svc.install_yaml_source(described("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    assert!(limited());

    svc.install_yaml_source(yaml("2.0.0", "").as_bytes(), None)
        .await
        .unwrap();

    assert!(!limited());
}

#[tokio::test]
async fn enabling_a_source_applies_the_checks_an_install_does() {
    let svc = common::test_service().await;
    let id = svc
        .install_yaml_source(yaml("1.0.0", "").as_bytes(), None)
        .await
        .unwrap();
    svc.toggle_source_enabled(id, false).await.unwrap();
    let storage = svc.settings.read().await.wasm_storage_path.clone();
    for (extra, expected) in [
        ("min_kani_version: \"99.0.0\"\n", "requires kani >= 99.0.0"),
        (
            "requires_capabilities: [telepathy]\n",
            "unsupported capability 'telepathy'",
        ),
    ] {
        std::fs::write(storage.join("fixture.yaml"), yaml("1.0.0", extra)).unwrap();
        for attempt in ["enable", "reload"] {
            let refused = match attempt {
                "enable" => svc.toggle_source_enabled(id, true).await,
                _ => svc.reload_source(id).await,
            };
            let reason = refused.expect_err(attempt).to_string();
            assert!(reason.contains(expected), "{attempt}: {reason}");
            assert!(!svc.sources.contains_key(id), "{attempt}");
        }
    }
}

#[tokio::test]
async fn a_mihon_import_can_match_a_source_as_soon_as_it_is_installed() {
    let svc = common::test_service().await;
    let id = svc
        .install_yaml_source(yaml("1.0.0", "").as_bytes(), None)
        .await
        .unwrap();
    let matched: Option<i64> =
        sqlx::query_scalar("SELECT id FROM sources WHERE mihon_source_id = 4242")
            .fetch_optional(&svc.db)
            .await
            .unwrap();
    assert_eq!(matched, Some(id));
}

fn on_disk(storage: &Path) -> String {
    std::fs::read_to_string(storage.join("fixture.yaml")).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn simultaneous_installs_leave_the_file_the_row_and_the_backend_agreeing() {
    let svc = common::test_service().await;
    let storage = svc.settings.read().await.wasm_storage_path.clone();
    for round in 0..5 {
        let installs = (0..8).map(|n| {
            let svc = svc.clone();
            tokio::spawn(async move {
                let text = yaml(&format!("1.{round}.{n}"), "");
                svc.install_yaml_source(text.as_bytes(), None).await
            })
        });
        let mut id = 0;
        for install in installs.collect::<Vec<_>>() {
            id = install.await.unwrap().expect("no install fails");
        }

        let row = svc.get_source(id).await.unwrap();
        assert!(
            on_disk(&storage).contains(&format!("version: \"{}\"", row.version)),
            "the file does not hold the version in the row, {}",
            row.version
        );
        let running = svc.get_metadata(id).await.unwrap();
        assert!(running.contains(&row.version), "running {running}");
    }
}

#[tokio::test]
async fn a_manual_install_tells_open_pages() {
    let svc = common::test_service().await;
    let mut events = svc.refresh_tx.subscribe();
    let id = svc
        .install_yaml_source(yaml("1.0.0", "").as_bytes(), None)
        .await
        .unwrap();
    let mut announced = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let AppEvent::SourceInstalled { source_id, .. } = event {
            announced.push(source_id);
        }
    }
    assert_eq!(announced, [id]);
}

#[tokio::test]
async fn a_yaml_file_wins_over_a_wasm_file_for_the_same_source_at_startup() {
    let dir = tempfile::tempdir().unwrap();
    drop(start_in(dir.path()).await);
    let storage = dir.path().join("wasm");
    std::fs::write(storage.join("fixture.wasm"), fixture_wasm()).unwrap();
    std::fs::write(storage.join("fixture.yaml"), yaml("7.0.0", "")).unwrap();

    let svc = start_in(dir.path()).await;

    let sources = svc.list_sources().await.unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].version, "7.0.0");
    assert!(svc.sources.get_backend(sources[0].id).unwrap().is_yaml());
}

#[tokio::test]
async fn a_broken_copy_under_another_name_does_not_stop_the_real_file() {
    let svc = common::test_service().await;
    let dir = tempfile::tempdir().unwrap();
    let broken = yaml("9.0.0", "requires_capabilities: [telepathy]\n");
    std::fs::write(dir.path().join("a-copy.yaml"), broken).unwrap();
    std::fs::write(dir.path().join("fixture.yaml"), yaml("1.0.0", "")).unwrap();

    svc.load_source_dir_for_test(dir.path()).await.unwrap();

    let sources = svc.list_sources().await.unwrap();
    assert_eq!(sources.len(), 1, "the copy is not a source of its own");
    assert_eq!(sources[0].version, "1.0.0");
    assert_eq!(sources[0].status, "on");
    assert!(svc.sources.contains_key(sources[0].id));
}

#[tokio::test]
async fn a_live_source_sees_its_declared_defaults_until_the_user_saves_a_value() {
    let extra = "preferences:\n\
                 \x20 - {key: facts, label: Facts, kind: toggle, default: \"true\"}\n\
                 \x20 - {key: size, label: Size, kind: text, default: large}\n\
                 \x20 - {key: token, label: Token, kind: text}\n";
    let dir = tempfile::tempdir().unwrap();
    let svc = start_in(dir.path()).await;
    let id = svc
        .install_yaml_source(yaml("1.0.0", extra).as_bytes(), None)
        .await
        .unwrap();
    let seen = |svc: &AppService| match svc.sources.get_backend(id).unwrap().as_ref() {
        kani_app::source::SourceBackend::Yaml(y) => {
            let mut prefs: Vec<_> = y.preferences().into_iter().collect();
            prefs.sort();
            prefs
        }
        kani_app::source::SourceBackend::Wasm(_) => unreachable!(),
    };
    let pairs = |p: &[(&str, &str)]| -> Vec<(String, String)> {
        p.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    assert_eq!(seen(&svc), pairs(&[("facts", "true"), ("size", "large")]));

    svc.set_preference(id, "size", "").await.unwrap();
    let chosen = pairs(&[("facts", "true"), ("size", "")]);
    assert_eq!(seen(&svc), chosen, "a saved empty value is a choice");
    drop(svc);

    let svc = start_in(dir.path()).await;
    assert_eq!(seen(&svc), chosen, "after a restart");
}

async fn block(svc: &AppService, id: i64) {
    for _ in 0..5 {
        let job = kani_app::jobs::test_jobs::FailingDownloadJob::network(id);
        let job = svc.job_manager.submit(job).await.unwrap();
        while svc.job_manager.status(job).await.unwrap().status != "failed" {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }
    assert_eq!(svc.job_manager.circuit_state(id).as_deref(), Some("open"));
}

async fn stored_blocks(svc: &AppService, id: i64) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM source_circuit_breakers WHERE source_id = ?")
        .bind(id)
        .fetch_one(&svc.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_fixed_version_and_a_reload_both_lift_the_block_on_downloads() {
    let dir = tempfile::tempdir().unwrap();
    let svc = start_in(dir.path()).await;
    let id = install(&svc, "fixture.yaml", yaml("1.0.0", "").as_bytes()).await;

    block(&svc, id).await;
    install(&svc, "fixture.yaml", yaml("1.0.1", "").as_bytes()).await;
    assert_eq!(svc.job_manager.circuit_state(id), None);
    assert_eq!(stored_blocks(&svc, id).await, 0);

    block(&svc, id).await;
    svc.reload_source(id).await.unwrap();
    assert_eq!(svc.job_manager.circuit_state(id), None);
    assert_eq!(stored_blocks(&svc, id).await, 0);
}
