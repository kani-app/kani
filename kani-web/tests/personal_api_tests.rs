use crate::common;
use axum::http::StatusCode;
use common::{authed_get, authed_patch, body_json, build_test_app, login, put_json, test_state};
use tower::ServiceExt;

#[tokio::test]
async fn a_status_and_a_score_can_be_cleared_one_at_a_time() {
    let state = test_state().await;
    let manga = common::seed_manga_with_chapter(&state).await.0;
    let (username, password) = common::create_admin(&state).await;
    let app = build_test_app(state).await;
    let cookie = login(&app, username, password).await;
    let uri = format!("/rest/manga/{manga}/tracking");

    for (change, expected) in [
        (
            serde_json::json!({ "status": "completed", "score": 7.5 }),
            serde_json::json!(["completed", 7.5]),
        ),
        (
            serde_json::json!({ "notify_new_chapters": false }),
            serde_json::json!(["completed", 7.5]),
        ),
        (
            serde_json::json!({ "status": null }),
            serde_json::json!([null, 7.5]),
        ),
        (
            serde_json::json!({ "score": null }),
            serde_json::json!([null, null]),
        ),
    ] {
        let res = app
            .clone()
            .oneshot(put_json(&uri, &cookie, change.clone()))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NO_CONTENT, "{change}");
        let now = body_json(
            app.clone()
                .oneshot(authed_get(&uri, &cookie))
                .await
                .unwrap(),
        )
        .await;
        assert_eq!(
            serde_json::json!([now["status"], now["score"]]),
            expected,
            "{change}"
        );
    }
}

#[tokio::test]
async fn everyone_has_their_own_notes_on_a_series() {
    let state = test_state().await;
    let manga = common::seed_manga_with_chapter(&state).await.0;
    let (admin, admin_password) = common::create_admin(&state).await;
    let (reader, reader_password) = common::create_regular_user(&state, "reader").await;
    let app = build_test_app(state).await;
    let admin = login(&app, admin, admin_password).await;
    let reader = login(&app, reader, reader_password).await;

    let write = async |cookie: &str, id: i64, note: &str| {
        app.clone()
            .oneshot(authed_patch(
                &format!("/rest/manga/{id}/notes"),
                cookie,
                serde_json::json!({ "notes": note }),
            ))
            .await
            .unwrap()
            .status()
    };
    let read = async |cookie: &str| {
        let uri = format!("/rest/manga/{manga}/details");
        body_json(app.clone().oneshot(authed_get(&uri, cookie)).await.unwrap()).await["notes"]
            .clone()
    };

    assert_eq!(write(&admin, manga, "Lend to Sam").await, StatusCode::OK);
    assert_eq!(read(&reader).await, serde_json::Value::Null);
    assert_eq!(write(&reader, manga, "Mine").await, StatusCode::OK);
    assert_eq!(read(&admin).await, "Lend to Sam");
    assert_eq!(read(&reader).await, "Mine");

    assert_eq!(write(&reader, manga, "").await, StatusCode::OK);
    assert_eq!(read(&reader).await, serde_json::Value::Null);
    assert_eq!(write(&reader, 9999, "Gone").await, StatusCode::NOT_FOUND);

    let signed_out = axum::http::Request::builder()
        .method("PATCH")
        .uri(format!("/rest/manga/{manga}/notes"))
        .header("Content-Type", "application/json")
        .body(axum::body::Body::from(r#"{"notes":"Nobody"}"#))
        .unwrap();
    assert_eq!(
        app.oneshot(signed_out).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}
