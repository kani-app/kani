use crate::common;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::{
    body_json, build_test_app, create_admin, create_regular_user, csrf_cookie, csrf_token,
    insert_manga, insert_source, login, test_state,
};
use kani_app::ids::UserId;
use kani_web::state::AppState;
use tower::ServiceExt;

fn restore_req(cookie: Option<&str>, zip: &[u8], fields: &[(&str, &str)]) -> Request<Body> {
    let boundary = "kani-restore-test";
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"b.zip\"\r\n\
             Content-Type: application/zip\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(zip);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let mut req = Request::builder()
        .method("POST")
        .uri("/rest/library/restore")
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        );
    if let Some(cookie) = cookie {
        req = req
            .header("Cookie", csrf_cookie(cookie))
            .header("X-CSRF-Token", csrf_token(cookie));
    }
    req.body(Body::from(body)).unwrap()
}

async fn count(state: &AppState, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
        .fetch_one(&state.db)
        .await
        .unwrap()
}

async fn seeded() -> (AppState, Vec<u8>) {
    let state = test_state().await;
    let source = insert_source(&state.service.db, "src").await;
    insert_manga(&state.service.db, source, "m1", "Alpha").await;
    sqlx::query(
        "INSERT INTO repo_trust (url, name, maintainer_key, trusted_level) \
         VALUES ('https://repo.example', 'Example', 'key', 1)",
    )
    .execute(&state.db)
    .await
    .unwrap();
    let zip = state
        .service
        .export_backup(UserId(1), true, None)
        .await
        .unwrap();
    sqlx::query("DELETE FROM repo_trust")
        .execute(&state.db)
        .await
        .unwrap();
    insert_manga(&state.service.db, source, "m2", "Beta").await;
    (state, zip)
}

#[tokio::test]
async fn an_ordinary_user_can_only_add_from_a_backup() {
    let (state, zip) = seeded().await;
    let (username, password) = create_regular_user(&state, "reader").await;
    let app = build_test_app(state.clone()).await;
    let cookie = login(&app, username, password).await;

    let unauthenticated = app
        .clone()
        .oneshot(restore_req(None, &zip, &[("merge", "true")]))
        .await
        .unwrap();
    assert!(
        matches!(
            unauthenticated.status(),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
        ),
        "{}",
        unauthenticated.status()
    );

    for (fields, reason) in [
        (&[][..], "replace the library"),
        (&[("merge", "false")][..], "replace the library"),
        (
            &[("merge", "true"), ("import_settings", "true")][..],
            "restore settings",
        ),
        (
            &[("merge", "true"), ("import_repos", "true")][..],
            "extension repositories",
        ),
    ] {
        let res = app
            .clone()
            .oneshot(restore_req(Some(&cookie), &zip, fields))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN, "{fields:?}");
        let body = body_json(res).await.to_string();
        assert!(body.contains(reason), "{fields:?}: {body}");
        assert_eq!(count(&state, "manga").await, 2, "{fields:?}");
    }

    let res = app
        .oneshot(restore_req(Some(&cookie), &zip, &[("merge", "true")]))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(body_json(res).await["imported_repos"], 0);
    assert_eq!(count(&state, "manga").await, 2);
    assert_eq!(count(&state, "repo_trust").await, 0);
}

#[tokio::test]
async fn an_administrator_can_leave_the_repositories_out() {
    let (state, zip) = seeded().await;
    let (username, password) = create_admin(&state).await;
    let app = build_test_app(state.clone()).await;
    let cookie = login(&app, username, password).await;

    for (value, expected) in [("false", 0), ("true", 1)] {
        let res = app
            .clone()
            .oneshot(restore_req(
                Some(&cookie),
                &zip,
                &[("merge", "true"), ("import_repos", value)],
            ))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(count(&state, "repo_trust").await, expected);
    }
}
