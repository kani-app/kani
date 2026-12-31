use crate::common;
use common::test_service;
use kani_app::ids::UserId;

#[tokio::test]
async fn list_sources_empty_on_fresh_db() {
    let svc = test_service().await;
    let sources = svc.list_sources().await.unwrap();
    assert!(sources.is_empty());
}

#[tokio::test]
async fn list_sources_returns_added_sources() {
    let svc = test_service().await;
    kani_shared_test::insert_source(&svc.db, "source-a").await;
    kani_shared_test::insert_source(&svc.db, "source-b").await;

    let sources = svc.list_sources().await.unwrap();
    assert_eq!(sources.len(), 2);
    let names: Vec<&str> = sources.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"source-a"));
    assert!(names.contains(&"source-b"));
}

#[tokio::test]
async fn get_source_returns_correct_row() {
    let svc = test_service().await;
    let id = kani_shared_test::insert_source(&svc.db, "my-source").await;

    let source = svc.get_source(id).await.unwrap();
    assert_eq!(source.id, id);
    assert_eq!(source.name, "my-source");
}

#[tokio::test]
async fn get_source_returns_error_for_missing_id() {
    let svc = test_service().await;
    let result = svc.get_source(99999).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn delete_source_removes_it_from_list() {
    let svc = test_service().await;
    let id = kani_shared_test::insert_source(&svc.db, "to-delete").await;
    assert_eq!(svc.list_sources().await.unwrap().len(), 1);

    svc.delete_source(id, UserId(1)).await.unwrap();
    assert!(svc.list_sources().await.unwrap().is_empty());
}

#[tokio::test]
async fn delete_source_is_idempotent() {
    let svc = test_service().await;
    let id = kani_shared_test::insert_source(&svc.db, "del").await;
    svc.delete_source(id, UserId(1)).await.unwrap();
    svc.delete_source(id, UserId(1)).await.unwrap();
    assert!(svc.list_sources().await.unwrap().is_empty());
}

#[tokio::test]
async fn set_and_get_preference_round_trips() {
    let svc = test_service().await;
    let id = kani_shared_test::insert_source(&svc.db, "pref-src").await;

    svc.set_preference(id, "lang", "en").await.unwrap();
    let val = svc.get_preference(id, "lang").await.unwrap();
    assert_eq!(val, Some("en".to_string()));
}

#[tokio::test]
async fn get_preference_returns_none_for_missing_key() {
    let svc = test_service().await;
    let id = kani_shared_test::insert_source(&svc.db, "pref-src").await;

    let val = svc.get_preference(id, "no-such-key").await.unwrap();
    assert_eq!(val, None);
}

#[tokio::test]
async fn get_all_preferences_returns_all_set_values() {
    let svc = test_service().await;
    let id = kani_shared_test::insert_source(&svc.db, "pref-src").await;
    svc.set_preference(id, "a", "1").await.unwrap();
    svc.set_preference(id, "b", "2").await.unwrap();

    let prefs = svc.get_all_preferences(id).await.unwrap();
    assert_eq!(prefs.len(), 2);
    let map: std::collections::HashMap<&str, &str> = prefs
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(map.get("a"), Some(&"1"));
    assert_eq!(map.get("b"), Some(&"2"));
}

#[tokio::test]
async fn source_metadata_fields_round_trip() {
    let svc = test_service().await;
    let id = kani_shared_test::insert_source(&svc.db, "meta-source").await;

    sqlx::query!(
        "UPDATE sources SET icon = ?, description = ?, languages = ?, schema_version = ? WHERE id = ?",
        "aWNvbg==",
        "A test source",
        r#"["en","ja"]"#,
        2_i64,
        id
    )
    .execute(&svc.db)
    .await
    .unwrap();

    let source = svc.get_source(id).await.unwrap();
    assert_eq!(source.icon, Some("aWNvbg==".to_string()));
    assert_eq!(source.description, Some("A test source".to_string()));
    assert_eq!(source.languages, Some(r#"["en","ja"]"#.to_string()));
    assert_eq!(source.schema_version, 2);

    let sources = svc.list_sources().await.unwrap();
    let listed = sources.iter().find(|s| s.id == id).unwrap();
    assert_eq!(listed.icon, Some("aWNvbg==".to_string()));
    assert_eq!(listed.description, Some("A test source".to_string()));
    assert_eq!(listed.languages, Some(r#"["en","ja"]"#.to_string()));
    assert_eq!(listed.schema_version, 2);
}

#[tokio::test]
async fn set_preference_overwrites_existing_value() {
    let svc = test_service().await;
    let id = kani_shared_test::insert_source(&svc.db, "pref-src").await;

    svc.set_preference(id, "key", "old").await.unwrap();
    svc.set_preference(id, "key", "new").await.unwrap();

    let val = svc.get_preference(id, "key").await.unwrap();
    assert_eq!(val, Some("new".to_string()));
}

#[tokio::test]
async fn a_download_limit_outside_its_range_is_refused_and_changes_nothing() {
    let svc = test_service().await;
    let id = kani_shared_test::insert_source(&svc.db, "limited").await;
    svc.set_source_download_concurrency(id, Some(2))
        .await
        .unwrap();
    for limit in [i64::MIN, -1, 0, 17, i64::MAX] {
        let refused = svc
            .set_source_download_concurrency(id, Some(limit))
            .await
            .unwrap_err();
        assert!(
            refused.to_string().contains("must be 1-16"),
            "{limit}: {refused}"
        );
    }
    let stored = svc.get_source(id).await.unwrap().download_concurrency;
    assert_eq!(stored, Some(2));
    for limit in [Some(1), Some(16), None] {
        svc.set_source_download_concurrency(id, limit)
            .await
            .unwrap();
        let stored = svc.get_source(id).await.unwrap().download_concurrency;
        assert_eq!(stored, limit);
    }
}

#[tokio::test]
async fn deleting_a_source_ends_its_network_permission() {
    let svc = test_service().await;
    let id = kani_shared_test::insert_source(&svc.db, "granted").await;
    svc.set_source_local_hosts(id, vec!["192.0.2.10:8080".into()], UserId(1))
        .await
        .unwrap();
    let forbidden = async || {
        let client = svc.proxy_client_for_source(id).await;
        let tried = client.safe_get("http://192.0.2.10:8080/cover.jpg", None);
        match tokio::time::timeout(std::time::Duration::from_secs(1), tried).await {
            Ok(Err(e)) => e.to_string().contains("forbidden host"),
            _ => false,
        }
    };
    assert!(!forbidden().await, "the permission is in use");

    svc.delete_source(id, UserId(1)).await.unwrap();

    assert!(forbidden().await);
}
