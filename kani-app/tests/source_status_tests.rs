#![allow(clippy::unwrap_used)]

//! Whether a source runs, and what Kani says about it: the user's choice, approval for
//! unrestricted access, and the result of the last attempt to load it.

mod common;
use common::{fixture_wasm, start_in};

use kani_app::service::AppService;

fn yaml(version: &str) -> String {
    format!("id: plain\nname: Plain\nversion: \"{version}\"\nbase_url: \"https://plain.example\"\n")
}

async fn enabled_and_error(svc: &AppService, name: &str) -> (bool, Option<String>) {
    sqlx::query_as("SELECT enabled, load_error FROM sources WHERE name = ?")
        .bind(name)
        .fetch_one(&svc.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn updating_a_disabled_source_leaves_it_off() {
    let svc = common::test_service().await;
    let id = svc
        .install_yaml_source(yaml("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    svc.toggle_source_enabled(id, false).await.unwrap();

    svc.install_yaml_source(yaml("2.0.0").as_bytes(), None)
        .await
        .unwrap();

    let source = svc.get_source(id).await.unwrap();
    assert_eq!(source.version, "2.0.0");
    assert!(!source.enabled, "the update switched the source on");
    assert!(!svc.sources.contains_key(id), "the update started it");
}

#[tokio::test]
async fn updating_a_disabled_wasm_source_leaves_it_off() {
    let svc = common::test_service().await;
    let id = svc
        .install_wasm_source(&fixture_wasm(), None)
        .await
        .unwrap();
    svc.toggle_source_enabled(id, false).await.unwrap();

    svc.update_wasm_source(id, &fixture_wasm(), None)
        .await
        .unwrap();

    assert!(!svc.get_source(id).await.unwrap().enabled);
    assert!(!svc.sources.contains_key(id), "the update started it");
}

#[tokio::test]
async fn reloading_a_disabled_source_leaves_it_off() {
    let svc = common::test_service().await;
    let yaml_id = svc
        .install_yaml_source(yaml("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    let wasm_id = svc
        .install_wasm_source(&fixture_wasm(), None)
        .await
        .unwrap();
    for id in [yaml_id, wasm_id] {
        svc.toggle_source_enabled(id, false).await.unwrap();

        svc.reload_source(id).await.unwrap();

        assert!(!svc.sources.contains_key(id), "the reload started it");
        assert!(!svc.get_source(id).await.unwrap().enabled);
    }
}

#[tokio::test]
async fn a_source_that_failed_at_startup_comes_back_once_it_is_fixed() {
    let dir = tempfile::tempdir().unwrap();
    let svc = start_in(dir.path()).await;
    let id = svc
        .install_yaml_source(yaml("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    drop(svc);
    let file = dir.path().join("wasm/plain.yaml");
    let needs_newer = format!("{}min_kani_version: \"99.0.0\"\n", yaml("1.0.0"));
    for broken in [needs_newer.as_str(), "id: [not, a, source"] {
        std::fs::write(&file, broken).unwrap();
        let svc = start_in(dir.path()).await;
        let (enabled, error) = enabled_and_error(&svc, "plain").await;
        assert!(enabled, "a failure must not change the user's choice");
        assert!(error.is_some(), "the reason is recorded");
        assert!(!svc.sources.contains_key(id));
        assert_eq!(svc.get_source(id).await.unwrap().version, "1.0.0");
        drop(svc);
    }

    std::fs::write(&file, yaml("1.0.1")).unwrap();
    let svc = start_in(dir.path()).await;
    assert_eq!(enabled_and_error(&svc, "plain").await, (true, None));
    assert!(svc.sources.contains_key(id), "the fixed source runs again");
}

#[tokio::test]
async fn a_failed_enable_is_reported_and_not_saved() {
    let svc = common::test_service().await;
    let id = svc
        .install_yaml_source(yaml("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    svc.toggle_source_enabled(id, false).await.unwrap();
    let storage = svc.settings.read().await.wasm_storage_path.clone();
    std::fs::write(storage.join("plain.yaml"), "id: [not, a, source").unwrap();

    svc.toggle_source_enabled(id, true)
        .await
        .expect_err("the source cannot be loaded");

    let source = svc.get_source(id).await.unwrap();
    assert!(!source.enabled);
    assert_eq!(source.status, "off");
    let reason = source.load_error.expect("the source says why");
    assert!(
        !reason.contains(&*storage.to_string_lossy()),
        "the reason exposes a server path: {reason}"
    );
    assert!(!reason.starts_with("Internal error"), "{reason}");

    std::fs::write(storage.join("plain.yaml"), yaml("1.0.0")).unwrap();
    svc.toggle_source_enabled(id, true).await.unwrap();
    assert_eq!(svc.get_source(id).await.unwrap().load_error, None);
}

#[tokio::test]
async fn a_broken_wasm_file_says_why_and_does_not_stop_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let svc = start_in(dir.path()).await;
    let broken = svc
        .install_wasm_source(&fixture_wasm(), None)
        .await
        .unwrap();
    let name = svc.get_source(broken).await.unwrap().name;
    drop(svc);
    let storage = dir.path().join("wasm");
    std::fs::write(storage.join(format!("{name}.wasm")), b"not wasm").unwrap();
    for n in 0..8 {
        let text = yaml("1.0.0").replace("plain", &format!("other-{n}"));
        std::fs::write(storage.join(format!("other-{n}.yaml")), text).unwrap();
    }

    let svc = start_in(dir.path()).await;

    let (enabled, error) = enabled_and_error(&svc, &name).await;
    assert!(enabled && error.is_some(), "got {enabled}, {error:?}");
    let running: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sources WHERE name LIKE 'other-%'")
        .fetch_one(&svc.db)
        .await
        .unwrap();
    assert_eq!(running, 8, "the broken file stopped the scan");
}

async fn status(svc: &AppService, id: i64) -> String {
    svc.get_source(id).await.unwrap().status
}

fn unrestricted(version: &str) -> String {
    format!("{}unrestricted_http: true\n", yaml(version))
}

#[tokio::test]
async fn a_source_asking_for_unrestricted_access_waits_for_approval() {
    let svc = common::test_service().await;
    let user = common::insert_user(&svc.db, "admin").await;
    let wasm = svc
        .install_wasm_source(&fixture_wasm(), None)
        .await
        .unwrap();
    let yaml = svc
        .install_yaml_source(unrestricted("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    for id in [wasm, yaml] {
        assert_eq!(status(&svc, id).await, "needs_approval");
        for start in ["enable", "reload"] {
            match start {
                "enable" => svc.toggle_source_enabled(id, true).await.unwrap(),
                _ => svc.reload_source(id).await.unwrap(),
            }
            assert!(!svc.sources.contains_key(id), "{start} went around it");
        }
        assert!(matches!(
            svc.get_metadata(id).await,
            Err(kani_app::error::ServiceError::SourceDisabled(_))
        ));

        svc.approve_unrestricted_access(id, user).await.unwrap();

        assert_eq!(status(&svc, id).await, "on");
        assert!(svc.sources.contains_key(id), "approval starts it");
    }
}

#[tokio::test]
async fn an_update_that_first_asks_for_unrestricted_access_waits_for_approval() {
    let svc = common::test_service().await;
    let user = common::insert_user(&svc.db, "admin").await;
    let id = svc
        .install_yaml_source(yaml("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    svc.approve_unrestricted_access(id, user)
        .await
        .expect_err("nothing to approve yet");
    assert!(svc.sources.contains_key(id));

    svc.install_yaml_source(unrestricted("2.0.0").as_bytes(), None)
        .await
        .unwrap();
    assert_eq!(status(&svc, id).await, "needs_approval");
    assert!(!svc.sources.contains_key(id), "the old backend was left on");

    svc.approve_unrestricted_access(id, user).await.unwrap();
    svc.install_yaml_source(unrestricted("3.0.0").as_bytes(), None)
        .await
        .unwrap();
    assert_eq!(status(&svc, id).await, "on", "approval is remembered");

    svc.delete_source(id, user).await.unwrap();
    svc.install_yaml_source(unrestricted("3.0.0").as_bytes(), None)
        .await
        .unwrap();
    assert_eq!(status(&svc, id).await, "needs_approval");
}

#[tokio::test]
async fn approving_a_disabled_source_does_not_start_it() {
    let svc = common::test_service().await;
    let user = common::insert_user(&svc.db, "admin").await;
    let id = svc
        .install_yaml_source(unrestricted("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    svc.toggle_source_enabled(id, false).await.unwrap();

    svc.approve_unrestricted_access(id, user).await.unwrap();

    assert_eq!(status(&svc, id).await, "off");
    assert!(!svc.sources.contains_key(id));
}

#[tokio::test]
async fn startup_does_not_run_an_unapproved_file() {
    let dir = tempfile::tempdir().unwrap();
    let svc = start_in(dir.path()).await;
    let user = common::insert_user(&svc.db, "admin").await;
    let id = svc
        .install_yaml_source(yaml("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    drop(svc);
    let storage = dir.path().join("wasm");
    std::fs::write(storage.join("plain.yaml"), unrestricted("1.0.0")).unwrap();
    std::fs::write(storage.join("dropped.wasm"), fixture_wasm()).unwrap();

    let svc = start_in(dir.path()).await;
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM sources")
        .fetch_all(&svc.db)
        .await
        .unwrap();
    assert_eq!(ids.len(), 2);
    for id in ids {
        assert_eq!(status(&svc, id).await, "needs_approval");
        assert!(!svc.sources.contains_key(id));
    }
    svc.approve_unrestricted_access(id, user).await.unwrap();
    drop(svc);

    let svc = start_in(dir.path()).await;
    assert_eq!(status(&svc, id).await, "on", "approval survives a restart");
    assert!(svc.sources.contains_key(id));
}

#[tokio::test]
async fn a_failed_source_says_why_until_a_reload_succeeds() {
    let svc = common::test_service().await;
    let id = svc
        .install_yaml_source(yaml("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    let storage = svc.settings.read().await.wasm_storage_path.clone();
    let file = storage.join("plain.yaml");
    svc.toggle_source_enabled(id, false).await.unwrap();
    sqlx::query("UPDATE sources SET enabled = 1 WHERE id = ?")
        .bind(id)
        .execute(&svc.db)
        .await
        .unwrap();
    std::fs::write(&file, "id: [not, a, source").unwrap();

    svc.reload_source(id).await.expect_err("the file is broken");
    let source = svc.get_source(id).await.unwrap();
    assert_eq!(source.status, "failed");
    let reason = source.load_error.expect("a reason");
    let refused = svc.get_metadata(id).await.unwrap_err().to_string();
    assert!(refused.contains(&reason), "{refused} omits {reason}");

    std::fs::write(&file, yaml("1.0.1")).unwrap();
    svc.reload_source(id).await.unwrap();
    let source = svc.get_source(id).await.unwrap();
    assert_eq!((source.status.as_str(), source.load_error), ("on", None));
}

#[tokio::test]
async fn preferences_can_be_read_while_a_yaml_source_is_not_running() {
    let svc = common::test_service().await;
    let text = format!(
        "{}preferences:\n  - key: quality\n    label: Quality\n    kind: text\n",
        unrestricted("1.0.0")
    );
    let id = svc
        .install_yaml_source(text.as_bytes(), None)
        .await
        .unwrap();
    assert!(!svc.sources.contains_key(id));

    let schema = svc.get_source_pref_schema(id).await.unwrap();

    assert_eq!(schema.len(), 1);
    assert_eq!(schema[0].key, "quality");
}
