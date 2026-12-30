use crate::common;
use axum::http::StatusCode;
use common::{
    authed_get, authed_patch, authed_post, authed_put, body_array, body_json, build_test_app,
    create_admin, insert_manga, insert_source, login, test_state,
};
use tower::ServiceExt;

#[tokio::test]
async fn list_metadata_providers_returns_200_for_authed_user() {
    let (app, cookie) = common::admin_app().await;

    let res = app
        .oneshot(authed_get("/rest/sources/metadata-providers", &cookie))
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let providers = body_array(res).await;
    assert!(
        !providers.is_empty(),
        "stub provider should always be present"
    );
    assert!(
        providers.iter().any(|p| p["id"] == "stub"),
        "stub provider must be listed"
    );
}

#[tokio::test]
async fn enrich_manga_metadata_returns_200_with_stub_provider() {
    let state = test_state().await;
    let pool = state.db.clone();
    let source_id = insert_source(&pool, "Test Source").await;
    let manga_id = insert_manga(&pool, source_id, "test-manga-1", "Test Manga").await;
    let (username, password) = create_admin(&state).await;
    let app = build_test_app(state).await;
    let cookie = login(&app, username, password).await;

    let res = app
        .oneshot(authed_post(
            &format!("/rest/manga/{}/enrich-metadata", manga_id.0),
            &cookie,
            serde_json::json!({ "provider": "stub" }),
        ))
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body = body_json(res).await;
    let fields = body["fields_updated"].as_array().unwrap();
    assert!(
        fields.iter().any(|f| f == "description"),
        "stub provider should fill description"
    );
}

#[tokio::test]
async fn enrich_manga_metadata_returns_404_for_unknown_provider() {
    let (app, cookie) = common::admin_app().await;

    let res = app
        .oneshot(authed_post(
            "/rest/manga/1/enrich-metadata",
            &cookie,
            serde_json::json!({ "provider": "does-not-exist" }),
        ))
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

async fn app_with_series(series: usize) -> (axum::Router, String, Vec<i64>) {
    let state = test_state().await;
    let source_id = insert_source(&state.db, "Test Source").await;
    let mut ids = Vec::new();
    for n in 0..series {
        let id = insert_manga(&state.db, source_id, &format!("m{n}"), "From the source").await;
        ids.push(id.0);
    }
    let (username, password) = create_admin(&state).await;
    let app = build_test_app(state).await;
    let cookie = login(&app, username, password).await;
    (app, cookie, ids)
}

async fn send(app: &axum::Router, request: axum::http::Request<axum::body::Body>) -> StatusCode {
    app.clone().oneshot(request).await.unwrap().status()
}

const EDITED: [&str; 6] = [
    "local_name",
    "local_description",
    "local_status",
    "authors",
    "artists",
    "tags",
];

async fn edits(app: &axum::Router, cookie: &str, id: i64) -> serde_json::Value {
    let uri = format!("/rest/manga/{id}/details");
    let details = body_json(app.clone().oneshot(authed_get(&uri, cookie)).await.unwrap()).await;
    let names = |key: &str| -> Vec<serde_json::Value> {
        let items = details["info"][key].as_array().unwrap();
        items.iter().map(|item| item["name"].clone()).collect()
    };
    serde_json::json!({
        "local_name": details["local_name"],
        "local_description": details["local_description"],
        "local_status": details["local_status"],
        "authors": names("authors"),
        "artists": names("artists"),
        "tags": names("tags"),
    })
}

#[tokio::test]
async fn an_edit_changes_only_the_fields_it_sends() {
    let (app, cookie, ids) = app_with_series(1).await;
    let id = ids[0];
    let uri = format!("/rest/manga/{id}/local_metadata");
    let everything = serde_json::json!({
        "local_name": "Mine", "local_description": "My words", "local_status": 2,
        "authors": ["Ann"], "artists": ["Bea"], "tags": ["Calm"],
    });
    let other = serde_json::json!({
        "local_name": "Other", "local_description": "Other words", "local_status": 0,
        "authors": ["Cid"], "artists": ["Dot"], "tags": ["Eerie"],
    });
    let none = serde_json::json!({
        "local_name": null, "local_description": null, "local_status": null,
        "authors": [], "artists": [], "tags": [],
    });

    for field in EDITED {
        for (sent, shown) in [
            (other[field].clone(), other[field].clone()),
            (serde_json::Value::Null, none[field].clone()),
        ] {
            let set = authed_patch(&uri, &cookie, everything.clone());
            assert_eq!(send(&app, set).await, StatusCode::OK);
            assert_eq!(edits(&app, &cookie, id).await, everything);

            let change = authed_patch(&uri, &cookie, serde_json::json!({ field: sent }));
            assert_eq!(send(&app, change).await, StatusCode::OK);
            let mut expected = everything.clone();
            expected[field] = shown;
            assert_eq!(edits(&app, &cookie, id).await, expected, "{field}");
        }
    }
}

#[tokio::test]
async fn an_empty_list_means_none_and_null_brings_the_sources_back() {
    let state = test_state().await;
    let source_id = insert_source(&state.db, "Test Source").await;
    let id = insert_manga(&state.db, source_id, "m1", "One").await.0;
    sqlx::query("INSERT INTO tags (name) VALUES ('Drama')")
        .execute(&state.db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO manga_tags (manga_id, tag_id) SELECT ?, id FROM tags")
        .bind(id)
        .execute(&state.db)
        .await
        .unwrap();
    let (username, password) = create_admin(&state).await;
    let app = build_test_app(state).await;
    let cookie = login(&app, username, password).await;
    let uri = format!("/rest/manga/{id}/local_metadata");

    for (sent, shown) in [
        (serde_json::json!([]), serde_json::json!([])),
        (serde_json::json!(null), serde_json::json!(["Drama"])),
    ] {
        let change = authed_patch(&uri, &cookie, serde_json::json!({ "tags": sent }));
        assert_eq!(send(&app, change).await, StatusCode::OK);
        assert_eq!(edits(&app, &cookie, id).await["tags"], shown);
    }
}

async fn categories_of(app: &axum::Router, cookie: &str, id: i64) -> Vec<String> {
    let uri = format!("/rest/manga/{id}/categories");
    let rows = body_array(app.clone().oneshot(authed_get(&uri, cookie)).await.unwrap()).await;
    rows.iter()
        .map(|c| c["name"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn series_join_and_leave_categories_without_losing_the_others() {
    let (app, cookie, ids) = app_with_series(2).await;
    let mut categories = Vec::new();
    for (order, name) in ["Reading", "Weekend", "Old"].into_iter().enumerate() {
        let body = serde_json::json!({ "name": name, "sort_order": order });
        let res = app
            .clone()
            .oneshot(authed_post("/rest/categories", &cookie, body))
            .await
            .unwrap();
        categories.push(body_json(res).await["id"].as_i64().unwrap());
    }
    let set = authed_put(
        &format!("/rest/manga/{}/categories", ids[0]),
        &cookie,
        serde_json::json!({ "category_ids": [categories[0], categories[2]] }),
    );
    assert_eq!(send(&app, set).await, StatusCode::OK);

    let change = authed_patch(
        "/rest/categories/members",
        &cookie,
        serde_json::json!({ "manga_ids": ids, "add": [categories[1]], "remove": [categories[2]] }),
    );
    assert_eq!(send(&app, change).await, StatusCode::OK);
    assert_eq!(
        categories_of(&app, &cookie, ids[0]).await,
        ["Reading", "Weekend"]
    );
    assert_eq!(categories_of(&app, &cookie, ids[1]).await, ["Weekend"]);

    let count = authed_post(
        "/rest/categories/members/count",
        &cookie,
        serde_json::json!({ "manga_ids": ids }),
    );
    let counts = body_json(app.clone().oneshot(count).await.unwrap()).await;
    assert_eq!(
        counts["counts"],
        serde_json::json!([
            { "category_id": categories[0], "count": 1 },
            { "category_id": categories[1], "count": 2 },
        ])
    );

    let gone = authed_patch(
        "/rest/categories/members",
        &cookie,
        serde_json::json!({ "manga_ids": ids, "add": [9999], "remove": [categories[0]] }),
    );
    assert_eq!(send(&app, gone).await, StatusCode::NOT_FOUND);
    assert_eq!(
        categories_of(&app, &cookie, ids[0]).await,
        ["Reading", "Weekend"]
    );
}

#[tokio::test]
async fn category_membership_needs_a_session() {
    let (app, _, ids) = app_with_series(1).await;
    let body = serde_json::json!({ "manga_ids": ids });
    for (method, uri) in [
        ("PATCH", "/rest/categories/members"),
        ("POST", "/rest/categories/members/count"),
    ] {
        let request = axum::http::Request::builder()
            .method(method)
            .uri(uri)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(body.to_string()))
            .unwrap();
        assert_eq!(send(&app, request).await, StatusCode::UNAUTHORIZED);
    }
}
