#![allow(clippy::unwrap_used)]

mod common;
use axum::Router;
use axum::http::StatusCode;
use common::{authed_delete, authed_get, body_json, insert_chapter, insert_manga, insert_source};
use kani_web::state::AppState;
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

#[tokio::test]
async fn a_series_in_the_trash_is_in_no_list_of_series() {
    let (app, cookie, state) = common::admin_app_with_state().await;
    let source = insert_source(&state.db, "gone").await;
    insert_series(&state, source, "Kept Series").await;
    let trashed = insert_series(&state, source, "Trashed Series").await;
    delete(&app, &cookie, &format!("/rest/sources/{source}")).await;
    let lists = [
        "/rest/library?page=1&page_size=20",
        "/rest/library/orphaned",
        "/rest/recent_updates?page=1",
    ];
    for uri in lists {
        let body = get(&app, &cookie, uri).await.to_string();
        assert!(body.contains("Trashed Series"), "{uri} before: {body}");
    }

    delete(&app, &cookie, &format!("/rest/manga/{trashed}")).await;

    let mut wrong = vec![];
    for uri in lists {
        let body = get(&app, &cookie, uri).await.to_string();
        assert!(body.contains("Kept Series"), "{uri} after: {body}");
        if body.contains("Trashed Series") {
            wrong.push(uri);
        }
    }
    assert!(wrong.is_empty(), "these still show it: {wrong:?}");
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
