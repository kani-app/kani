use crate::common;
use axum::Router;
use axum::http::StatusCode;
use common::{authed_delete, authed_get, body_json, insert_chapter, insert_manga, insert_source};
use kani_web::state::AppState;
use std::collections::BTreeSet;
use tower::ServiceExt;

async fn get(app: &Router, cookie: &str, uri: &str) -> serde_json::Value {
    let res = app.clone().oneshot(authed_get(uri, cookie)).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK, "{uri}");
    body_json(res).await
}

async fn delete(app: &Router, cookie: &str, uri: &str) {
    let res = app
        .clone()
        .oneshot(authed_delete(uri, cookie))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK, "{uri}");
}

async fn insert_series(state: &AppState, source_id: i64, name: &str) -> i64 {
    let id = i64::from(insert_manga(&state.db, source_id, name, name).await);
    let chapter = insert_chapter(&state.db, id.into(), name, 1.0).await;
    sqlx::query("UPDATE chapters SET discovered_at = CURRENT_TIMESTAMP WHERE id = ?")
        .bind(chapter)
        .execute(&state.db)
        .await
        .unwrap();
    id
}

fn names(library: &serde_json::Value) -> Vec<&str> {
    let mut names: Vec<_> = library["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["title"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    names
}

const MARKER: &str = "Zqmarker";
const START_OF_MARKER: &str = "Zqmarke";
const SERIES: i64 = 900_101;
const ORPHAN: i64 = 900_102;

const SHOWS_LOGS_OR_THE_TRASH: &[&str] = &[
    "/rest/admin/audit-log",
    "/rest/admin/audit-log/download",
    "/rest/admin/logs",
    "/rest/admin/logs/download",
    "/rest/admin/support-bundle",
    "/rest/trash",
];
const NEVER_ENDS: &[&str] = &["/rest/admin/logs/stream", "/rest/events"];
const ABOUT_ONE_THING: &[&str] = &[
    "/rest/admin/library/archive/{job_id}/",
    "/rest/admin/users/{id}/",
    "/rest/chapter/{id}/",
    "/rest/chapters/{id}/",
    "/rest/jobs/{id}",
    "/rest/manga/{id}",
    "/rest/sources/repos/{id}",
    "/rest/sources/{id}",
    "/rest/trackers/{id}/",
    "/rest/webhooks/{id}/",
];

async fn seed_a_series_that_shows_everywhere(state: &AppState) {
    sqlx::raw_sql(&format!(
        "INSERT INTO sources (id, name, version) VALUES (801, 'live', '1'), (802, 'gone', '1'); \
         UPDATE sources SET deleted_at = CURRENT_TIMESTAMP WHERE id = 802; \
         INSERT INTO manga (id, source_id, source_manga_id, name, status) VALUES \
             ({SERIES}, 801, 'm', '{MARKER} series', 0), ({ORPHAN}, 802, 'o', '{MARKER} orphan', 0), \
             (900103, 801, 'k', 'Kept', 0); \
         INSERT INTO chapters (id, manga_id, source_chapter_id, chapter_number, language, name, scanlator, \
                               download_status, downloaded_at, discovered_at, page_count) VALUES \
             (900201, {SERIES}, 'c1', 1, 'en', '{MARKER} one', '{MARKER} group', 2, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 20), \
             (900202, {SERIES}, 'c2', 2, 'en', '{MARKER} two', '{MARKER} group', 2, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 20); \
         UPDATE chapters SET upgrade_available = \
             '{{\"candidates\":[{{\"held_chapter_id\":900202,\"kind\":\"quality_reupload\", \
                \"candidate_source_chapter_id\":\"x\",\"reason_key\":\"x\",\"detected_at\":0}}]}}' WHERE id = 900202; \
         INSERT INTO people (id, name) VALUES (801, '{MARKER} author'), (802, '{MARKER} artist'); \
         INSERT INTO manga_people (manga_id, person_id, role) VALUES ({SERIES}, 801, 'author'), ({SERIES}, 802, 'artist'); \
         INSERT INTO tags (id, name) VALUES (801, '{MARKER} tag'); \
         INSERT INTO manga_tags (manga_id, tag_id) VALUES ({SERIES}, 801); \
         INSERT INTO duplicate_pairs (manga_a_id, manga_b_id, similarity) VALUES ({SERIES}, 900103, 0.9); \
         INSERT INTO smart_collections (id, name, rule_json) VALUES (801, 'all', '{{\"op\":\"and\",\"rules\":[]}}'); \
         INSERT INTO pending_imports (user_id, origin, title, possible_duplicate_of) \
             SELECT id, 'kani_backup', 'Import', {SERIES} FROM users; \
         INSERT INTO user_chapter_tracking (user_id, chapter_id, is_read, last_page_read, last_read_at) \
             SELECT id, 900201, 1, 19, CURRENT_TIMESTAMP FROM users; \
         INSERT INTO user_chapter_tracking (user_id, chapter_id, is_read, last_page_read, last_read_at) \
             SELECT id, 900202, 0, 4, CURRENT_TIMESTAMP FROM users;"
    ))
    .execute(&state.db)
    .await
    .unwrap();
}

fn every_list() -> Vec<String> {
    let mut lists = vec![
        "/rest/sources/801/in_library/m".into(),
        "/opds/catalogue".into(),
        "/opds/new".into(),
        format!("/opds/search?q={START_OF_MARKER}"),
    ];
    let mut unclassified = vec![];
    for (path, method) in common::routes::declared_routes().into_keys() {
        if method != "get" || NEVER_ENDS.contains(&path.as_str()) {
            continue;
        }
        if SHOWS_LOGS_OR_THE_TRASH.contains(&path.as_str()) {
            continue;
        }
        match path.as_str() {
            "/rest/library" => lists.push("/rest/library?page=1&page_size=20".into()),
            "/rest/library/{page}/{order}" => lists.push("/rest/library/1/0".into()),
            "/rest/collections/{id}/manga" => lists.push("/rest/collections/801/manga".into()),
            "/rest/recent_updates" => lists.push("/rest/recent_updates?page=1".into()),
            "/rest/updates" => lists.push("/rest/updates?page=1".into()),
            "/rest/global_search" => lists.push(format!("/rest/global_search?q={START_OF_MARKER}")),
            other if !other.contains('{') => lists.push(path),
            other if ABOUT_ONE_THING.iter().any(|p| other.starts_with(p)) => {}
            _ => unclassified.push(path),
        }
    }
    assert!(
        unclassified.is_empty(),
        "say whether these list series: {unclassified:?}"
    );
    lists
}

async fn lists_that_show_it(app: &Router, cookie: &str) -> BTreeSet<String> {
    let mut showing = BTreeSet::new();
    for uri in every_list() {
        let res = app.clone().oneshot(authed_get(&uri, cookie)).await.unwrap();
        let body = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        let body = String::from_utf8_lossy(&body);
        let body = if uri == "/rest/stats" {
            let stats: serde_json::Value = serde_json::from_str(&body).unwrap();
            stats["top_manga"].to_string()
        } else {
            body.into_owned()
        };
        if [MARKER, "900101", "900102", "90020"]
            .iter()
            .any(|m| body.contains(m))
        {
            showing.insert(uri.split('?').next().unwrap().to_string());
        }
    }
    showing
}

#[tokio::test]
async fn a_series_in_the_trash_is_on_no_read_route() {
    let state = common::test_state().await;
    let (username, password) = common::create_admin(&state).await;
    seed_a_series_that_shows_everywhere(&state).await;
    let app = common::build_test_app_with_opds(state.clone()).await;
    let cookie = common::login(&app, username, password).await;

    let before = lists_that_show_it(&app, &cookie).await;
    let expected = [
        "/opds/catalogue",
        "/opds/search",
        "/rest/collections/801/manga",
        "/rest/downloads/history",
        "/rest/filters/artists",
        "/rest/filters/authors",
        "/rest/filters/tags",
        "/rest/library",
        "/rest/library/1/0",
        "/rest/library/continue_reading",
        "/rest/library/duplicates",
        "/rest/library/orphaned",
        "/rest/library/pending-imports",
        "/rest/me/upgrades",
        "/rest/recent_updates",
        "/rest/scanlator_preferences/known",
        "/rest/sources/801/in_library/m",
        "/rest/stats",
        "/rest/updates",
    ];
    for uri in expected {
        assert!(before.contains(uri), "{uri} never showed it: {before:?}");
    }

    for id in [SERIES, ORPHAN] {
        delete(&app, &cookie, &format!("/rest/manga/{id}")).await;
    }

    let after = lists_that_show_it(&app, &cookie).await;
    assert!(after.is_empty(), "these still show it: {after:?}");
}

#[tokio::test]
async fn updates_in_the_trash_do_not_add_pages() {
    let (app, cookie, state) = common::admin_app_with_state().await;
    let source = insert_source(&state.db, "src").await;
    let trashed = insert_series(&state, source, "Trashed Series").await;
    insert_series(&state, source, "Kept Series").await;
    for number in 2..60 {
        let chapter = insert_chapter(
            &state.db,
            trashed.into(),
            &format!("c{number}"),
            f64::from(number),
        )
        .await;
        sqlx::query("UPDATE chapters SET discovered_at = CURRENT_TIMESTAMP WHERE id = ?")
            .bind(chapter)
            .execute(&state.db)
            .await
            .unwrap();
    }
    assert_eq!(
        get(&app, &cookie, "/rest/recent_updates?page=1").await["total_pages"],
        2
    );

    delete(&app, &cookie, &format!("/rest/manga/{trashed}")).await;

    assert_eq!(
        get(&app, &cookie, "/rest/recent_updates?page=1").await["total_pages"],
        1
    );
}

#[tokio::test]
async fn the_library_can_be_filtered_to_removed_sources() {
    let (app, cookie, state) = common::admin_app_with_state().await;
    let live = insert_source(&state.db, "live").await;
    let gone = insert_source(&state.db, "gone").await;
    let empty = insert_source(&state.db, "empty").await;
    insert_series(&state, live, "Live").await;
    insert_series(&state, gone, "Orphan A").await;
    insert_series(&state, gone, "Orphan B").await;
    let trashed = insert_series(&state, empty, "Trashed").await;
    delete(&app, &cookie, &format!("/rest/manga/{trashed}")).await;
    let library = "/rest/library?page=1&page_size=20";
    assert_eq!(names(&get(&app, &cookie, library).await).len(), 3);
    assert!(names(&get(&app, &cookie, &format!("{library}&orphaned=true")).await).is_empty());

    for source in [gone, empty] {
        delete(&app, &cookie, &format!("/rest/sources/{source}")).await;
    }

    for filter in [format!("source_id={gone}"), "orphaned=true".into()] {
        let body = get(&app, &cookie, &format!("{library}&{filter}")).await;
        assert_eq!(names(&body), ["Orphan A", "Orphan B"], "{filter}");
    }
    let listed = async |uri: &str| {
        let body = get(&app, &cookie, uri).await;
        let mut rows: Vec<_> = body
            .as_array()
            .unwrap()
            .iter()
            .map(|s| format!("{} {}", s["name"], s["status"]).replace('"', ""))
            .collect();
        rows.sort_unstable();
        rows
    };
    assert_eq!(listed("/rest/sources").await.len(), 1);
    let with_removed = listed("/rest/sources?include_removed=true").await;
    assert_eq!(with_removed.len(), 2, "{with_removed:?}");
    assert_eq!(with_removed[0], "gone removed");
}
