use crate::common;
use axum::http::StatusCode;
use common::{authed_get, authed_post, body_json, put_json};
use tower::ServiceExt;

#[tokio::test]
async fn set_chapter_progress_returns_error_for_missing_chapter() {
    let (app, cookie) = common::admin_app().await;

    let res = app
        .oneshot(put_json(
            "/rest/chapter/999999/progress",
            &cookie,
            serde_json::json!({"page": 5}),
        ))
        .await
        .unwrap();

    assert!(
        !res.status().is_success(),
        "expected error for non-existent chapter, got {}",
        res.status()
    );
}

#[tokio::test]
async fn set_read_status_returns_204_for_empty_chapter_list() {
    let (app, cookie) = common::admin_app().await;

    let res = app
        .oneshot(put_json(
            "/rest/chapters/read_status",
            &cookie,
            serde_json::json!({"chapter_ids": [], "is_read": true}),
        ))
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn get_manga_chapters_returns_empty_for_fresh_db() {
    let (app, cookie) = common::admin_app().await;

    let res = app
        .oneshot(authed_get("/rest/manga/999999/chapters?page=1", &cookie))
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body = body_json(res).await;
    assert!(
        body["chapters"]
            .as_array()
            .map(|a| a.is_empty())
            .unwrap_or(false),
        "expected empty chapters array, got: {body}"
    );
}

#[tokio::test]
async fn get_manga_chapters_invalid_page_returns_400() {
    let (app, cookie) = common::admin_app().await;

    let res = app
        .oneshot(authed_get("/rest/manga/1/chapters?page=0", &cookie))
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn many_chapters_can_be_queued_and_deleted_in_one_request() {
    use kani_shared_test::{insert_chapter, insert_manga, insert_source};

    let (app, cookie, state) = common::admin_app_with_state().await;
    let db = state.db.clone();
    let source = insert_source(&db, "src").await;
    let manga = insert_manga(&db, source, "m1", "Manga").await;
    let mut ids = Vec::new();
    for n in 1..=3 {
        ids.push(
            insert_chapter(&db, manga, &format!("c{n}"), f64::from(n))
                .await
                .0,
        );
    }
    let library = state.service.settings.read().await.library_path.clone();
    let file = library.join("Manga").join("3.cbz");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"pages").unwrap();
    sqlx::query("UPDATE chapters SET download_status = 2, file_path = 'Manga/3.cbz' WHERE id = ?")
        .bind(ids[2])
        .execute(&db)
        .await
        .unwrap();
    let send = async |request: axum::http::Request<axum::body::Body>| {
        let res = app.clone().oneshot(request).await.unwrap();
        (res.status(), body_json(res).await)
    };

    let body = serde_json::json!({ "chapter_ids": ids });
    let (status, out) = send(authed_post(
        "/rest/chapters/download",
        &cookie,
        body.clone(),
    ))
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(
        out,
        serde_json::json!({ "done": 2, "skipped": 1, "failed": 0 })
    );

    let (status, out) = send(authed_post(
        "/rest/chapters/delete_downloads",
        &cookie,
        serde_json::json!({ "chapter_ids": [ids[2], 999_999] }),
    ))
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        out,
        serde_json::json!({ "done": 1, "skipped": 1, "failed": 0 })
    );
    let left: i64 = sqlx::query_scalar("SELECT download_status FROM chapters WHERE id = ?")
        .bind(ids[2])
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(left, 0);
    assert!(!file.exists(), "the file itself must go");

    let too_many: Vec<i64> = (0..20_001).collect();
    for path in ["/rest/chapters/download", "/rest/chapters/delete_downloads"] {
        let refused = app
            .clone()
            .oneshot(common::post_json(path, body.clone()))
            .await
            .unwrap();
        assert_eq!(refused.status(), StatusCode::UNAUTHORIZED, "{path}");
        let request = authed_post(
            path,
            &cookie,
            serde_json::json!({ "chapter_ids": too_many }),
        );
        let (status, out) = send(request).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
        assert!(out.to_string().contains("at most 20000"), "{out}");
    }
}

#[tokio::test]
async fn marking_from_a_chapter_leaves_the_earlier_ones_alone() {
    let (app, cookie, state) = common::admin_app_with_state().await;
    let source = common::insert_source(&state.db, "src").await;
    let manga = common::insert_manga(&state.db, source, "m1", "Series").await;
    for number in 1..=4 {
        common::insert_chapter(&state.db, manga, &format!("c{number}"), f64::from(number)).await;
    }
    let uri = |path: &str| format!("/rest/manga/{manga}/chapters/{path}");
    let body = |number: f64, is_read: bool| serde_json::json!({ "chapter_number": number, "is_read": is_read });

    let anonymous = app
        .clone()
        .oneshot(common::post_json(&uri("mark_from"), body(3.0, false)))
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    for (path, number, is_read) in [("mark_up_to", 4.0, true), ("mark_from", 3.0, false)] {
        let res = app
            .clone()
            .oneshot(authed_post(&uri(path), &cookie, body(number, is_read)))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NO_CONTENT);
    }

    let read: Vec<f64> = sqlx::query_scalar(
        "SELECT c.chapter_number FROM chapters c JOIN user_chapter_tracking t ON t.chapter_id = c.id \
         WHERE t.is_read = 1 ORDER BY 1",
    )
    .fetch_all(&state.db)
    .await
    .unwrap();
    assert_eq!(read, [1.0, 2.0]);
}

#[tokio::test]
async fn a_chapter_knows_its_series_and_its_neighbours_before_it_is_downloaded() {
    use kani_shared_test::{insert_chapter, insert_manga, insert_source};

    let (app, cookie, state) = common::admin_app_with_state().await;
    let db = state.db.clone();
    let source = insert_source(&db, "src").await;
    let manga = insert_manga(&db, source, "m1", "Tidewater").await;
    let mut chapters = Vec::new();
    for number in 1..=3 {
        chapters.push(insert_chapter(&db, manga, &format!("c{number}"), f64::from(number)).await);
    }
    sqlx::query("UPDATE chapters SET name = 'Low tide', volume = 6, page_count = 22 WHERE id = ?")
        .bind(chapters[2])
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("UPDATE chapters SET download_error = '{\"kind\":\"network\"}' WHERE id = ?")
        .bind(chapters[1])
        .execute(&db)
        .await
        .unwrap();

    let place = async |path: String, cookie: &str| {
        let res = app
            .clone()
            .oneshot(authed_get(&path, cookie))
            .await
            .unwrap();
        (res.status(), body_json(res).await)
    };
    let of = |chapter| format!("/rest/chapter/{chapter}/place");

    let (status, middle) = place(of(chapters[1]), &cookie).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(middle["manga_id"], manga.0);
    assert_eq!(middle["manga_title"], "Tidewater");
    assert_eq!(middle["number"], 2.0);
    assert_eq!(middle["download_error"]["kind"], "network");
    assert_eq!(middle["previous"]["id"], chapters[0].0);
    assert_eq!(
        middle["next"],
        serde_json::json!({
            "id": chapters[2].0, "number": 3.0, "title": "Low tide", "volume": 6, "page_count": 22
        })
    );

    let (_, last) = place(of(chapters[2]), &cookie).await;
    assert!(last["next"].is_null(), "{last}");

    let missing = "/rest/chapter/999999/place".to_owned();
    assert_eq!(place(missing, &cookie).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        place(of(chapters[1]), "nobody=1").await.0,
        StatusCode::UNAUTHORIZED
    );
}
