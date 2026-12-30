//! Download lifecycle error classification.

use crate::common;
use common::{insert_chapter, insert_manga, insert_source, test_service};
use kani_app::ServiceError;
use kani_app::ids::{ChapterId, MangaId};
use kani_app::jobs::JobId;
use kani_app::service::AppService;
use kani_core::downloader::MockPageListFetcher;
use kani_shared::DownloadProgressEvent;
use std::time::Duration;

#[tokio::test]
async fn download_chapter_already_in_progress_is_conflict() {
    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "src").await;
    let manga_id = insert_manga(&svc.db, source_id, "m1", "Manga").await;
    let chapter_id = insert_chapter(&svc.db, manga_id, "c1", 1.0).await;

    sqlx::query("UPDATE chapters SET download_status = 1 WHERE id = ?")
        .bind(chapter_id)
        .execute(&svc.db)
        .await
        .unwrap();

    let err = svc.download_chapter(chapter_id).await.unwrap_err();
    assert!(
        matches!(err, ServiceError::Conflict(_)),
        "expected Conflict, got {err:?}"
    );
}

async fn wait_for_status(svc: &AppService, job: JobId, wanted: &[&str]) {
    for _ in 0..300 {
        let status = svc.job_manager.status(job).await.unwrap().status;
        if wanted.contains(&status.as_str()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("job {job} never became any of {wanted:?}");
}

const ENDED: &[&str] = &["completed", "failed", "cancelled"];

async fn assert_can_download_again(svc: &AppService, chapter: ChapterId) {
    svc.download_chapter(chapter)
        .await
        .expect("a chapter whose download has ended can be downloaded again");
}

async fn assert_still_claimed(svc: &AppService, chapter: ChapterId) {
    let err = svc.download_chapter(chapter).await.unwrap_err();
    assert!(matches!(err, ServiceError::Conflict(_)), "got {err:?}");
}

async fn download_error(svc: &AppService, chapter: ChapterId) -> Option<String> {
    sqlx::query_scalar("SELECT download_error FROM chapters WHERE id = ?")
        .bind(chapter)
        .fetch_one(&svc.db)
        .await
        .unwrap()
}

struct Queued {
    svc: AppService,
    manga: MangaId,
    source: i64,
    running: JobId,
    waiting: JobId,
    chapter: ChapterId,
}

async fn one_running_one_waiting() -> Queued {
    let svc = test_service().await;
    let source = insert_source(&svc.db, "src").await;
    sqlx::query("UPDATE sources SET download_concurrency = 1 WHERE id = ?")
        .bind(source)
        .execute(&svc.db)
        .await
        .unwrap();
    let manga = insert_manga(&svc.db, source, "m1", "Manga").await;
    let first = insert_chapter(&svc.db, manga, "c1", 1.0).await;
    let chapter = insert_chapter(&svc.db, manga, "c2", 2.0).await;
    svc.register_mock_source(source, MockPageListFetcher::slow(60_000, 1, 0));
    let running = svc.download_chapter(first).await.unwrap();
    wait_for_status(&svc, running, &["running"]).await;
    let waiting = svc.download_chapter(chapter).await.unwrap();
    Queued {
        svc,
        manga,
        source,
        running,
        waiting,
        chapter,
    }
}

#[tokio::test]
async fn a_chapter_is_released_when_its_source_is_gone() {
    let svc = test_service().await;
    let source = insert_source(&svc.db, "src").await;
    let manga = insert_manga(&svc.db, source, "m1", "Manga").await;
    let chapter = insert_chapter(&svc.db, manga, "c1", 1.0).await;

    let mut events = svc.downloader.subscribe();
    let job = svc.download_chapter(chapter).await.unwrap();
    wait_for_status(&svc, job, &["failed"]).await;

    let error = download_error(&svc, chapter)
        .await
        .expect("a visible failure");
    assert!(error.contains("not found"), "{error}");
    assert!(
        matches!(
            events.try_recv(),
            Ok(DownloadProgressEvent::ChapterFailed { chapter_id, .. }) if chapter_id == chapter.0
        ),
        "an open page is told that the download failed"
    );
    assert_can_download_again(&svc, chapter).await;
}

#[tokio::test]
async fn download_all_releases_its_chapters_when_the_source_is_gone() {
    let svc = test_service().await;
    let source = insert_source(&svc.db, "src").await;
    let manga = insert_manga(&svc.db, source, "m1", "Manga").await;
    let chapter = insert_chapter(&svc.db, manga, "c1", 1.0).await;

    let job = svc.download_all_chapters(manga).await.unwrap();
    wait_for_status(&svc, job, ENDED).await;

    let error = download_error(&svc, chapter)
        .await
        .expect("a visible failure");
    assert!(error.contains("not found"), "{error}");
    assert_can_download_again(&svc, chapter).await;
}

#[tokio::test]
async fn a_chapter_is_released_when_its_waiting_download_is_cancelled() {
    let q = one_running_one_waiting().await;
    q.svc.job_manager.cancel(q.waiting).await.unwrap();
    assert_can_download_again(&q.svc, q.chapter).await;
}

#[tokio::test]
async fn a_chapter_is_released_when_its_paused_download_is_cancelled() {
    let q = one_running_one_waiting().await;
    q.svc.job_manager.pause(q.waiting).await.unwrap();
    assert_still_claimed(&q.svc, q.chapter).await;
    q.svc.job_manager.cancel(q.waiting).await.unwrap();
    assert_can_download_again(&q.svc, q.chapter).await;
}

#[tokio::test]
async fn download_all_ending_leaves_a_chapter_with_its_own_live_download_claimed() {
    let q = one_running_one_waiting().await;
    q.svc.job_manager.pause(q.waiting).await.unwrap();
    q.svc.job_manager.cancel(q.running).await.unwrap();
    wait_for_status(&q.svc, q.running, ENDED).await;

    q.svc
        .register_mock_source(q.source, MockPageListFetcher::failing("404 not found"));
    let all = q.svc.download_all_chapters(q.manga).await.unwrap();
    wait_for_status(&q.svc, all, ENDED).await;

    assert_still_claimed(&q.svc, q.chapter).await;
}

#[tokio::test]
async fn a_download_waits_while_its_source_is_paused_and_then_runs() {
    let db = common::test_db().await;
    let source = insert_source(&db, "src").await;
    let manga = insert_manga(&db, source, "m1", "Manga").await;
    let chapter = insert_chapter(&db, manga, "c1", 1.0).await;
    sqlx::query(
        "INSERT INTO source_circuit_breakers \
         (source_id, state, failure_count, last_failure_at, next_retry_at) \
         VALUES (?, 'open', 5, unixepoch(), unixepoch() + 3)",
    )
    .bind(source)
    .execute(&db)
    .await
    .unwrap();
    let svc = AppService::new_for_test(db).await;

    svc.register_mock_source(source, MockPageListFetcher::failing("404 not found"));
    let other = insert_source(&svc.db, "other").await;
    let elsewhere = insert_manga(&svc.db, other, "m2", "Elsewhere").await;
    let unaffected = insert_chapter(&svc.db, elsewhere, "c1", 1.0).await;
    let later = insert_chapter(&svc.db, elsewhere, "c2", 2.0).await;

    let waiting = svc.download_chapter(chapter).await.unwrap();
    let running = svc.download_chapter(unaffected).await.unwrap();
    wait_for_status(&svc, running, ENDED).await;
    assert_eq!(
        svc.job_manager.status(waiting).await.unwrap().status,
        "pending"
    );
    assert_eq!(download_error(&svc, chapter).await, None);
    assert_still_claimed(&svc, chapter).await;

    tokio::time::sleep(std::time::Duration::from_millis(3_100)).await;
    svc.download_chapter(later).await.unwrap();
    wait_for_status(&svc, waiting, ENDED).await;
    let error = download_error(&svc, chapter)
        .await
        .expect("the source's own answer");
    assert!(error.contains("404 not found"), "{error}");
}

async fn stored_job(db: &sqlx::SqlitePool, kind: &str, status: &str, params: serde_json::Value) {
    let id = JobId::new_v4();
    let mut params = params;
    params["id"] = serde_json::json!(id);
    params["manga_title"] = serde_json::json!("Manga");
    sqlx::query("INSERT INTO jobs (id, job_type, status, params_json) VALUES (?, ?, ?, ?)")
        .bind(id.to_string())
        .bind(kind)
        .bind(status)
        .bind(params.to_string())
        .execute(db)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_restart_releases_only_chapters_with_no_live_download() {
    let db = common::test_db().await;
    let source = insert_source(&db, "src").await;
    let manga = insert_manga(&db, source, "m1", "Manga").await;
    let stuck = insert_chapter(&db, manga, "c1", 1.0).await;
    let paused = insert_chapter(&db, manga, "c2", 2.0).await;
    let complete = insert_chapter(&db, manga, "c3", 3.0).await;
    sqlx::query("UPDATE chapters SET download_status = 1 WHERE id != ?")
        .bind(complete)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("UPDATE chapters SET download_status = 2 WHERE id = ?")
        .bind(complete)
        .execute(&db)
        .await
        .unwrap();
    stored_job(
        &db,
        "chapter_download",
        "paused",
        serde_json::json!({
            "chapter_id": paused.0, "manga_id": manga.0, "source_id": source, "attempt": 0,
        }),
    )
    .await;

    let svc = AppService::new_for_test(db).await;

    assert_can_download_again(&svc, stuck).await;
    assert_still_claimed(&svc, paused).await;
    assert_still_claimed(&svc, complete).await;
}

#[tokio::test]
async fn an_interrupted_download_all_picks_its_chapters_up_again() {
    let db = common::test_db().await;
    let source = insert_source(&db, "src").await;
    let manga = insert_manga(&db, source, "m1", "Manga").await;
    let chapter = insert_chapter(&db, manga, "c1", 1.0).await;
    sqlx::query("UPDATE chapters SET download_status = 1 WHERE id = ?")
        .bind(chapter)
        .execute(&db)
        .await
        .unwrap();
    stored_job(
        &db,
        "manga_download_all",
        "running",
        serde_json::json!({
            "manga_id": manga.0, "source_id": source, "preferred_only": false,
        }),
    )
    .await;

    let svc = AppService::new_for_test(db).await;

    for _ in 0..300 {
        if download_error(&svc, chapter).await.is_some() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the restarted job never tried the chapter it had claimed");
}

#[tokio::test]
async fn history_lists_failed_downloads_with_their_reason_before_completed_ones() {
    let svc = test_service().await;
    let source = insert_source(&svc.db, "src").await;
    let manga = insert_manga(&svc.db, source, "m1", "Manga").await;
    let [done, failed, untouched, retrying] = [1.0, 2.0, 3.0, 4.0].map(|n| (n, format!("c{n}")));
    let mut ids = Vec::new();
    for (number, key) in [done, failed, untouched, retrying] {
        ids.push(insert_chapter(&svc.db, manga, &key, number).await);
    }
    let reason = r#"{"kind":"auth_required"}"#;
    for (id, status, error) in [
        (ids[0], 2, None),
        (ids[1], 0, Some(reason)),
        (ids[3], 1, Some(reason)),
    ] {
        sqlx::query(
            "UPDATE chapters SET download_status = ?1, download_error = ?2, \
             downloaded_at = CASE WHEN ?1 = 2 THEN datetime('now') END WHERE id = ?3",
        )
        .bind(status)
        .bind(error)
        .bind(id)
        .execute(&svc.db)
        .await
        .unwrap();
    }

    let history = svc.get_download_history(10).await.unwrap();

    let seen: Vec<_> = history
        .iter()
        .map(|h| (h["id"].as_i64().unwrap(), &h["status"], &h["error"]["kind"]))
        .collect();
    assert_eq!(
        seen,
        [
            (ids[1].0, &"failed".into(), &"auth_required".into()),
            (ids[0].0, &"completed".into(), &serde_json::Value::Null),
        ]
    );
}
