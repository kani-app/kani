use crate::common;
use common::{insert_chapter, insert_manga, insert_source, insert_user, test_service};

use kani_app::service::trackers::mal::MalTracker;
use kani_shared::types::MangaTrackingStatus;
use kani_shared_test::origin::{Response, TestOrigin};

async fn database_before(version: i64) -> sqlx::SqlitePool {
    let db = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
    for old in sqlx::migrate!("../migrations")
        .iter()
        .filter(|m| m.version < version)
    {
        sqlx::raw_sql(&old.sql).execute(&db).await.unwrap();
    }
    sqlx::raw_sql(
        "INSERT INTO users (id, username, email, password_hash, change_id) \
             VALUES (11, 'a', 'a@test.local', 'x', x'00'), (12, 'b', 'b@test.local', 'x', x'00'); \
         INSERT INTO sources (id, name, version, base_url) VALUES (1, 'src', '1', ''); \
         INSERT INTO manga (id, source_id, source_manga_id, name, status) VALUES \
             (1, 1, 'm1', 'One', 0), (2, 1, 'm2', 'Two', 0), (3, 1, 'm3', 'Three', 0), (4, 1, 'm4', 'Four', 0);",
    )
    .execute(&db)
    .await
    .unwrap();
    db
}

async fn migrate(db: &sqlx::SqlitePool, version: i64) {
    let migrations = sqlx::migrate!("../migrations");
    let new = migrations.iter().find(|m| m.version == version).unwrap();
    sqlx::raw_sql(&new.sql).execute(db).await.unwrap();
}

#[tokio::test]
async fn only_a_status_nobody_chose_is_cleared() {
    const EMPTY_STATUS: i64 = 20261231000002;
    let db = database_before(EMPTY_STATUS).await;
    sqlx::raw_sql(
        "INSERT INTO chapters (id, manga_id, source_chapter_id, chapter_number, language) VALUES (21, 2, 'c', 1, 'en'); \
         INSERT INTO user_chapter_tracking (user_id, chapter_id, last_page_read, is_read) \
             VALUES (11, 21, 3, 0); \
         INSERT INTO user_manga_tracking (user_id, manga_id, status, score, reader_prefs) VALUES \
             (11, 1, 0, NULL, '{}'), (11, 2, 0, NULL, NULL), (11, 3, 0, 8, NULL), \
             (11, 4, 4, NULL, NULL), (12, 2, 0, NULL, NULL);",
    )
    .execute(&db)
    .await
    .unwrap();

    migrate(&db, EMPTY_STATUS).await;

    let kept: Vec<(i64, i64, Option<i64>, Option<String>)> = sqlx::query_as(
        "SELECT user_id, manga_id, status, reader_prefs FROM user_manga_tracking \
         ORDER BY user_id, manga_id",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(
        kept,
        [
            (11, 1, None, Some("{}".into())),
            (11, 2, Some(0), None),
            (11, 3, Some(0), None),
            (11, 4, Some(4), None),
            (12, 2, None, None),
        ]
    );
}

#[tokio::test]
async fn shared_notes_go_to_the_first_administrator() {
    const PERSONAL_NOTES: i64 = 20261231000003;
    let db = database_before(PERSONAL_NOTES).await;
    sqlx::raw_sql(
        "DELETE FROM user_roles; \
         INSERT INTO user_roles (user_id, role_slug) VALUES (12, 'admin'), (11, 'user'); \
         UPDATE manga SET notes = 'Lend to Sam' WHERE id = 1; \
         UPDATE manga SET notes = ' ' WHERE id = 2;",
    )
    .execute(&db)
    .await
    .unwrap();

    migrate(&db, PERSONAL_NOTES).await;

    let notes: Vec<(i64, i64, String)> =
        sqlx::query_as("SELECT user_id, manga_id, note FROM user_manga_notes")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(notes, [(12, 1, "Lend to Sam".into())]);
}

#[tokio::test]
async fn only_starting_a_chapter_marks_a_series_as_reading() {
    let svc = test_service().await;
    let user = insert_user(&svc.db, "alice").await;
    let source = insert_source(&svc.db, "src").await;
    let manga = insert_manga(&svc.db, source, "m1", "Series").await;
    let chapter = insert_chapter(&svc.db, manga, "ch1", 1.0).await;

    svc.mark_manga_seen(user, manga).await.unwrap();
    svc.set_reader_prefs(user, manga, "{}").await.unwrap();
    svc.set_manga_score(user, manga, Some(8.0)).await.unwrap();
    let opened = svc.get_manga_tracking(user, manga).await.unwrap();
    assert_eq!(opened.status, None);
    assert_eq!(opened.score, Some(8.0));

    svc.set_chapter_progress(user, chapter, 1).await.unwrap();
    let started = svc.get_manga_tracking(user, manga).await.unwrap();
    assert_eq!(started.status, Some(MangaTrackingStatus::Reading));

    svc.set_manga_status(user, manga, Some(MangaTrackingStatus::Completed))
        .await
        .unwrap();
    svc.set_chapter_progress(user, chapter, 2).await.unwrap();
    let reopened = svc.get_manga_tracking(user, manga).await.unwrap();
    assert_eq!(reopened.status, Some(MangaTrackingStatus::Completed));
}

#[tokio::test]
async fn an_opened_series_follows_the_default_for_syncing() {
    let svc = test_service().await;
    let user = insert_user(&svc.db, "alice").await;
    let source = insert_source(&svc.db, "src").await;
    let manga = insert_manga(&svc.db, source, "m1", "Series").await;
    svc.mark_manga_seen(user, manga).await.unwrap();

    for default in [true, false] {
        svc.settings.write().await.default_tracking_enabled = default;
        let tracking = svc.get_manga_tracking(user, manga).await.unwrap();
        assert_eq!(tracking.tracking_enabled, default);
    }
}

#[tokio::test]
async fn a_sync_takes_the_trackers_status_for_a_series_that_was_only_opened() {
    let svc = test_service().await;
    let user = insert_user(&svc.db, "alice").await;
    let tracker: i64 = sqlx::query_scalar("SELECT id FROM trackers WHERE name = 'MyAnimeList'")
        .fetch_one(&svc.db)
        .await
        .unwrap();
    let source = insert_source(&svc.db, "src").await;
    let manga = insert_manga(&svc.db, source, "m1", "Series").await;
    sqlx::query(
        "INSERT INTO user_tracker_credentials (user_id, tracker_id, access_token, expires_at) \
         VALUES (?, ?, 'token', '2099-01-01T00:00:00Z')",
    )
    .bind(user.0)
    .bind(tracker)
    .execute(&svc.db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO tracker_manga_mappings (user_id, tracker_id, manga_id, tracker_manga_id) \
         VALUES (?, ?, ?, '123')",
    )
    .bind(user.0)
    .bind(tracker)
    .bind(manga.0)
    .execute(&svc.db)
    .await
    .unwrap();
    let origin = TestOrigin::start().await;
    origin.set(
        "/manga/123",
        Response::json(r#"{"my_list_status":{"status":"completed","num_chapters_read":3}}"#),
    );
    svc.tracker_registry.write().await.trackers.insert(
        tracker,
        Box::new(MalTracker::new("client".into()).with_test_base(&origin.base())),
    );

    svc.mark_manga_seen(user, manga).await.unwrap();
    svc.set_manga_tracking_enabled(user, manga, true)
        .await
        .unwrap();
    svc.sync_manga_trackers(user, manga).await.unwrap();

    let synced = svc.get_manga_tracking(user, manga).await.unwrap();
    assert_eq!(synced.status, Some(MangaTrackingStatus::Completed));
}

#[tokio::test]
async fn only_a_new_installation_keeps_the_scan_schedule_for_administrators() {
    const SERIES_CHECKS: i64 = 20261231000008;
    let may_change = async |db: &sqlx::SqlitePool| -> Vec<(String, String)> {
        sqlx::query_as(
            "SELECT role_slug, permission FROM role_permissions \
             WHERE permission IN ('settings:edit_scan', 'settings:edit_download') ORDER BY 1, 2",
        )
        .fetch_all(db)
        .await
        .unwrap()
    };
    let pair = |role: &str| {
        ["settings:edit_download", "settings:edit_scan"].map(|p| (role.to_string(), p.to_string()))
    };

    let used = database_before(SERIES_CHECKS).await;
    let new = database_before(SERIES_CHECKS).await;
    sqlx::raw_sql("DELETE FROM users")
        .execute(&new)
        .await
        .unwrap();
    migrate(&used, SERIES_CHECKS).await;
    migrate(&new, SERIES_CHECKS).await;

    assert_eq!(
        may_change(&used).await,
        [pair("admin"), pair("user")].concat()
    );
    assert_eq!(may_change(&new).await, pair("admin"));
}

#[tokio::test]
async fn someone_alone_on_their_instance_follows_the_whole_library() {
    const WHATS_NEW: i64 = 20261231000009;
    for (alone, expected) in [(true, vec![(11, 1), (11, 3), (11, 4)]), (false, vec![])] {
        let db = database_before(WHATS_NEW).await;
        if alone {
            sqlx::raw_sql("DELETE FROM users WHERE id = 12")
                .execute(&db)
                .await
                .unwrap();
        }
        sqlx::raw_sql(
            "INSERT INTO user_manga_tracking (user_id, manga_id, status) VALUES (11, 2, 2), (11, 3, 4)",
        )
        .execute(&db)
        .await
        .unwrap();

        migrate(&db, WHATS_NEW).await;

        let followed: Vec<(i64, i64)> =
            sqlx::query_as("SELECT user_id, manga_id FROM followed_series ORDER BY 1, 2")
                .fetch_all(&db)
                .await
                .unwrap();
        assert_eq!(followed, expected);
    }
}
