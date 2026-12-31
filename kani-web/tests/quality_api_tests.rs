use crate::common;
use axum::http::StatusCode;
use common::{authed_get, build_test_app, create_admin, create_regular_user, test_state};
use serde_json::json;
use tower::ServiceExt;

fn req(
    method: &str,
    path: &str,
    cookie: Option<&str>,
    body: Option<serde_json::Value>,
) -> axum::http::Request<axum::body::Body> {
    let mut b = axum::http::Request::builder().method(method).uri(path);
    if let Some(c) = cookie {
        if matches!(method, "GET" | "HEAD" | "OPTIONS") {
            b = b.header(axum::http::header::COOKIE, c);
        } else {
            b = b
                .header(axum::http::header::COOKIE, common::csrf_cookie(c))
                .header("X-CSRF-Token", common::csrf_token(c));
        }
    }
    match body {
        Some(v) => {
            b = b.header(axum::http::header::CONTENT_TYPE, "application/json");
            b.body(axum::body::Body::from(v.to_string())).unwrap()
        }
        None => b.body(axum::body::Body::empty()).unwrap(),
    }
}

#[tokio::test]
async fn library_wide_upgrades_list_is_readable_by_a_viewer() {
    let state = test_state().await;
    let (u, p) = create_regular_user(&state, "gail").await;
    let app = build_test_app(state).await;
    let cookie = common::login(&app, u, p).await;

    let res = app
        .oneshot(authed_get("/rest/me/upgrades", &cookie))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(common::body_json(res).await.is_array());
}

#[tokio::test]
async fn a_library_wide_upgrade_names_its_series_and_chapter() {
    let state = test_state().await;
    let db = state.service.db.clone();

    let source_id: i64 =
        sqlx::query_scalar("INSERT INTO sources (name, version) VALUES ('s', '0.1') RETURNING id")
            .fetch_one(&db)
            .await
            .unwrap();
    let manga_id: i64 = sqlx::query_scalar(
        "INSERT INTO manga (source_id, source_manga_id, name, status) \
         VALUES (?, 'm1', 'Blade of the Immortal', 0) RETURNING id",
    )
    .bind(source_id)
    .fetch_one(&db)
    .await
    .unwrap();

    let descriptor = json!({
        "candidates": [{
            "held_chapter_id": 1,
            "kind": "preferred_scanlator",
            "candidate_chapter_id": 2,
            "candidate_source_chapter_id": "ch-7",
            "candidate_scanlator": "Group A",
            "held_scanlator": "Group Z",
            "candidate_page_count": 20,
            "held_page_count": 18,
            "reason_key": "upgrade.reason.preferred_scanlator",
            "detected_at": 0
        }],
        "dismissed": []
    });
    sqlx::query(
        "INSERT INTO chapters (manga_id, source_chapter_id, chapter_number, language, name, upgrade_available) \
         VALUES (?, 'ch-7', 7.0, 'en', 'Cricket', ?)",
    )
    .bind(manga_id)
    .bind(descriptor.to_string())
    .execute(&db)
    .await
    .unwrap();

    let (u, p) = create_regular_user(&state, "gail").await;
    let app = build_test_app(state).await;
    let cookie = common::login(&app, u, p).await;

    let res = app
        .oneshot(authed_get("/rest/me/upgrades", &cookie))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body = common::body_json(res).await;
    let row = &body.as_array().unwrap()[0];

    assert_eq!(row["manga_id"], manga_id);
    assert_eq!(row["manga_title"], "Blade of the Immortal");
    assert_eq!(row["chapter_number"], 7.0);
    assert_eq!(row["chapter_name"], "Cricket");
    assert_eq!(row["candidate"]["candidate_scanlator"], "Group A");
}

#[tokio::test]
async fn applying_an_upgrade_is_a_library_manage_action() {
    let state = test_state().await;
    let (u, p) = create_regular_user(&state, "hank").await;
    let app = build_test_app(state).await;
    let cookie = common::login(&app, u, p).await;

    let anon = app
        .clone()
        .oneshot(req("POST", "/rest/chapters/1/upgrade", None, None))
        .await
        .unwrap();
    assert_eq!(anon.status(), StatusCode::UNAUTHORIZED);

    let authed = app
        .oneshot(req("POST", "/rest/chapters/1/upgrade", Some(&cookie), None))
        .await
        .unwrap();
    assert_ne!(
        authed.status(),
        StatusCode::FORBIDDEN,
        "a user holding library:manage must not be refused"
    );
}

#[tokio::test]
async fn applying_an_upgrade_to_a_missing_chapter_is_a_404() {
    let (app, cookie) = common::admin_app().await;

    let res = app
        .oneshot(req(
            "POST",
            "/rest/chapters/9999/upgrade",
            Some(&cookie),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn dismiss_reports_a_missing_chapter_rather_than_succeeding() {
    let (app, cookie) = common::admin_app().await;

    let anon = app
        .clone()
        .oneshot(req("POST", "/rest/chapters/1/upgrade/dismiss", None, None))
        .await
        .unwrap();
    assert_eq!(anon.status(), StatusCode::UNAUTHORIZED);

    let res = app
        .oneshot(req(
            "POST",
            "/rest/chapters/9999/upgrade/dismiss",
            Some(&cookie),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(
        res.status(),
        StatusCode::NOT_FOUND,
        "silently succeeding would tell the UI a candidate was dismissed when \
         nothing was recorded"
    );
}

#[tokio::test]
async fn auto_replace_toggle_round_trips() {
    let state = test_state().await;
    let (u, p) = create_admin(&state).await;
    let db = state.db.clone();
    let src: i64 =
        sqlx::query_scalar("INSERT INTO sources (name, version) VALUES ('s', '1') RETURNING id")
            .fetch_one(&db)
            .await
            .unwrap();
    let manga: i64 = sqlx::query_scalar(
        "INSERT INTO manga (source_id, source_manga_id, name, status) \
         VALUES (?, 'm', 'M', 0) RETURNING id",
    )
    .bind(src)
    .fetch_one(&db)
    .await
    .unwrap();

    let app = build_test_app(state).await;
    let cookie = common::login(&app, u, p).await;

    let anon = app
        .clone()
        .oneshot(req(
            "PUT",
            &format!("/rest/manga/{manga}/upgrade-auto-replace"),
            None,
            Some(json!({ "enabled": true })),
        ))
        .await
        .unwrap();
    assert_eq!(
        anon.status(),
        StatusCode::UNAUTHORIZED,
        "auto-replace rewrites files on every scan; it must never be anonymous"
    );

    let res = app
        .clone()
        .oneshot(req(
            "PUT",
            &format!("/rest/manga/{manga}/upgrade-auto-replace"),
            Some(&cookie),
            Some(json!({ "enabled": true })),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let stored: i64 = sqlx::query_scalar("SELECT upgrade_auto_replace FROM manga WHERE id = ?")
        .bind(manga)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(stored, 1, "the toggle must actually persist");

    let details = app
        .oneshot(authed_get(&format!("/rest/manga/{manga}/details"), &cookie))
        .await
        .unwrap();
    assert_eq!(details.status(), StatusCode::OK);
    let body = common::body_json(details).await;
    assert_eq!(
        body["upgrade_auto_replace"],
        serde_json::Value::Bool(true),
        "the details projection must carry the toggle, or the checkbox cannot \
         initialise from it"
    );
}

#[tokio::test]
async fn the_details_projection_carries_the_rail_facts() {
    let state = test_state().await;
    let db = state.service.db.clone();

    let source_id: i64 =
        sqlx::query_scalar("INSERT INTO sources (name, version) VALUES ('s', '1') RETURNING id")
            .fetch_one(&db)
            .await
            .unwrap();
    let manga: i64 = sqlx::query_scalar(
        "INSERT INTO manga (source_id, source_manga_id, name, status) \
         VALUES (?, 'm1', 'Vagabond', 0) RETURNING id",
    )
    .bind(source_id)
    .fetch_one(&db)
    .await
    .unwrap();
    for n in 1..=3 {
        sqlx::query(
            "INSERT INTO chapters (manga_id, source_chapter_id, chapter_number, language, name) \
             VALUES (?, ?, ?, 'en', 'c')",
        )
        .bind(manga)
        .bind(format!("c{n}"))
        .bind(n as f64)
        .execute(&db)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO chapters (manga_id, source_chapter_id, chapter_number, language, name, is_orphaned) \
         VALUES (?, 'old', 99.0, 'en', 'kept', 1)",
    )
    .bind(manga)
    .execute(&db)
    .await
    .unwrap();

    let (u, p) = create_admin(&state).await;
    let app = build_test_app(state).await;
    let cookie = common::login(&app, u, p).await;
    sqlx::query(
        "INSERT INTO chapters (manga_id, source_chapter_id, chapter_number, language, name, download_status) \
         VALUES (?, 'c1b', 1.0, 'en', 'another group', 2)",
    )
    .bind(manga)
    .execute(&db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO user_chapter_tracking (user_id, chapter_id, is_read) \
         SELECT 1, id, TRUE FROM chapters WHERE source_chapter_id IN ('c1', 'old')",
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO users (id, username, email, password_hash, change_id) VALUES (77, 'someone', 's@test.local', 'x', x'00')",
    )
    .execute(&db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO user_chapter_tracking (user_id, chapter_id, is_read) \
         SELECT 77, id, TRUE FROM chapters WHERE source_chapter_id = 'c2'",
    )
    .execute(&db)
    .await
    .unwrap();

    let body = common::body_json(
        app.oneshot(authed_get(&format!("/rest/manga/{manga}/details"), &cookie))
            .await
            .unwrap(),
    )
    .await;

    assert_eq!(
        body["chapter_count"], 4,
        "the rail states the series' chapters, and a migration's orphans are not among them"
    );

    assert_eq!(
        body["progress"],
        serde_json::json!({ "chapters": 3, "read": 1, "downloaded": 1 }),
        "each number once, without what a migration kept or somebody else read"
    );

    let added = body["added_at"].as_str().unwrap_or_default();
    assert!(!added.is_empty(), "added_at must reach the client: {body}");
    assert!(
        time::OffsetDateTime::parse(added, &time::format_description::well_known::Rfc3339).is_ok(),
        "must be RFC 3339 — time's default serde emits an array `new Date()` cannot parse: {added}"
    );
}

#[tokio::test]
async fn putting_a_chapter_back_serves_the_earlier_pages_even_to_a_browser_that_cached_the_new_ones()
 {
    use kani_shared_test::{insert_chapter, insert_manga, insert_source};
    use std::io::Write;

    let state = test_state().await;
    let (u, p) = create_admin(&state).await;
    let app = common::build_test_app_with_proxy(state.clone()).await;
    let cookie = common::login(&app, u, p).await;
    let db = &state.db;
    let source = insert_source(db, "src").await;
    let manga = insert_manga(db, source, "m1", "Series").await;
    let chapter = insert_chapter(db, manga, "c1", 1.0).await;
    let library = state.service.settings.read().await.library_path.clone();
    let write = |rel: &str, page: &[u8], written: u64| {
        let path = library.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        zip.start_file("0001.png", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(page).unwrap();
        let written = std::time::UNIX_EPOCH + std::time::Duration::from_secs(written);
        zip.finish().unwrap().set_modified(written).unwrap();
    };
    write("Series/1.cbz", b"new page", 2_000);
    write(".replaced/1-a.cbz", b"earlier page", 1_000);
    sqlx::query("UPDATE chapters SET download_status = 2, file_path = 'Series/1.cbz'")
        .execute(db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO replaced_chapters VALUES (?1, ?1, '.replaced/1-a.cbz', 0)")
        .bind(chapter)
        .execute(db)
        .await
        .unwrap();

    let send = async |request: axum::http::Request<axum::body::Body>| {
        app.clone().oneshot(request).await.unwrap()
    };
    let version = async || {
        let list = format!("/rest/chapter/{chapter}/pages");
        let body = common::body_json(send(authed_get(&list, &cookie)).await).await;
        body["version"].as_str().unwrap().to_owned()
    };
    let page = async |query: String| {
        let path = format!("/rest/chapter/{chapter}/page/0{query}");
        let res = send(authed_get(&path, &cookie)).await;
        let forever = res.headers()["cache-control"]
            .to_str()
            .unwrap()
            .contains("immutable");
        let body = axum::body::to_bytes(res.into_body(), 1024).await.unwrap();
        (forever, String::from_utf8(body.to_vec()).unwrap())
    };

    let new = version().await;
    assert_eq!(page(format!("?v={new}")).await, (true, "new page".into()));
    assert_eq!(page(String::new()).await, (false, "new page".into()));
    let listing = format!("/rest/manga/{manga}/chapters?page=1");
    let listed = common::body_json(send(authed_get(&listing, &cookie)).await).await;
    assert_eq!(listed["chapters"][0]["has_earlier_copy"], true, "{listed}");

    let put_back = format!("/rest/chapters/{chapter}/put_back");
    let anonymous = send(req("POST", &put_back, None, None)).await;
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    let res = send(req("POST", &put_back, Some(&cookie), None)).await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(common::body_json(res).await["chapter_id"], chapter.0);

    let earlier = version().await;
    assert_ne!(earlier, new);
    assert_eq!(
        page(format!("?v={earlier}")).await,
        (true, "earlier page".into())
    );
    assert_eq!(
        page(format!("?v={new}")).await,
        (false, "earlier page".into())
    );

    let nothing = insert_chapter(db, manga, "c2", 2.0).await;
    let path = format!("/rest/chapters/{nothing}/put_back");
    let missing = send(req("POST", &path, Some(&cookie), None)).await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}
