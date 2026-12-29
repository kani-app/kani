#![allow(clippy::unwrap_used)]

mod common;
use axum::Router;
use axum::http::StatusCode;
use common::{
    authed_get, authed_patch, body_json, create_regular_user, insert_manga, insert_source, login,
};
use tower::ServiceExt;

async fn get(app: &Router, cookie: &str, uri: &str) -> serde_json::Value {
    let res = app.clone().oneshot(authed_get(uri, cookie)).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK, "{uri}");
    body_json(res).await
}

async fn favourite(app: &Router, cookie: &str, source: i64, favourited: bool) {
    let res = app
        .clone()
        .oneshot(authed_patch(
            &format!("/rest/sources/{source}/toggle_favourite"),
            cookie,
            serde_json::json!({ "favourited": favourited }),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn each_user_has_their_own_favourite_sources() {
    let (app, admin, state) = common::admin_app_with_state().await;
    let (name, password) = create_regular_user(&state, "reader").await;
    let reader = login(&app, name, password).await;
    let one = insert_source(&state.db, "one").await;
    let two = insert_source(&state.db, "two").await;
    sqlx::query("UPDATE sources SET enabled = 1")
        .execute(&state.db)
        .await
        .unwrap();
    let manga = i64::from(insert_manga(&state.db, one, "m", "M").await);
    favourite(&app, &admin, one, true).await;
    favourite(&app, &admin, one, true).await;
    favourite(&app, &reader, two, true).await;

    for (who, cookie, own) in [("admin", &admin, one), ("reader", &reader, two)] {
        for source in get(&app, cookie, "/rest/sources").await.as_array().unwrap() {
            assert_eq!(source["favourited"], source["id"] == own, "{who}: {source}");
        }
        for id in [one, two] {
            let detail = get(&app, cookie, &format!("/rest/sources/{id}")).await;
            assert_eq!(detail["favourited"], id == own, "{who}: {detail}");
        }
        let details = get(&app, cookie, &format!("/rest/manga/{manga}/details")).await;
        assert_eq!(details["source"]["favourited"], one == own, "{who}");
        let found = get(
            &app,
            cookie,
            "/rest/global_search?query=x&scope=FavouritedOnly&page=1&page_size=5",
        )
        .await;
        let searched: Vec<_> = found
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["source_id"].as_i64().unwrap())
            .collect();
        assert_eq!(searched, [own], "{who}");
    }

    favourite(&app, &reader, two, false).await;
    favourite(&app, &reader, one, false).await;
    let sources = get(&app, &admin, "/rest/sources").await;
    assert_eq!(sources[0]["favourited"], sources[0]["id"] == one);
    let sources = get(&app, &reader, "/rest/sources").await;
    assert_eq!(sources[1]["favourited"], false);
}
