use crate::common;
use axum::http::StatusCode;
use common::{
    authed_delete, authed_get, authed_post, body_json, build_test_app, create_admin,
    create_regular_user, enable_two_factor, get_req, login, post_json, test_state,
};
use tower::ServiceExt;

#[tokio::test]
async fn login_with_valid_credentials_returns_ok() {
    let state = test_state().await;
    let (username, password) = create_admin(&state).await;
    let app = build_test_app(state).await;

    let res = app
        .oneshot(post_json(
            "/rest/auth/login",
            serde_json::json!({"username": username, "password": password}),
        ))
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body = body_json(res).await;
    assert_eq!(body["ok"], serde_json::json!(true));
}

#[tokio::test]
async fn login_with_invalid_password_returns_401() {
    let state = test_state().await;
    let (username, _) = create_admin(&state).await;
    let app = build_test_app(state).await;

    let res = app
        .oneshot(post_json(
            "/rest/auth/login",
            serde_json::json!({"username": username, "password": "wrongpassword"}),
        ))
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn login_with_unknown_user_returns_401() {
    let state = test_state().await;
    let app = build_test_app(state).await;

    let res = app
        .oneshot(post_json(
            "/rest/auth/login",
            serde_json::json!({"username": "nobody", "password": "anything"}),
        ))
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn auth_me_returns_user_for_authenticated_session() {
    let (app, cookie) = common::admin_app().await;

    let res = app
        .clone()
        .oneshot(authed_get("/rest/auth/me", &cookie))
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body = body_json(res).await;
    assert_eq!(body["username"], serde_json::json!(common::ADMIN_USERNAME));
}

#[tokio::test]
async fn auth_me_returns_401_without_session() {
    let state = test_state().await;
    let app = build_test_app(state).await;

    let res = app.oneshot(get_req("/rest/auth/me")).await.unwrap();

    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn logout_invalidates_session() {
    let (app, cookie) = common::admin_app().await;

    let res = app
        .clone()
        .oneshot(authed_post(
            "/rest/auth/logout",
            &cookie,
            serde_json::json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(authed_get("/rest/auth/me", &cookie))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn sessions_list_includes_current_session() {
    let (app, cookie) = common::admin_app().await;

    let mut sessions = serde_json::json!([]);
    for _ in 0..20 {
        let res = app
            .clone()
            .oneshot(authed_get("/rest/auth/sessions", &cookie))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = body_json(res).await;
        sessions = body["sessions"].clone();
        if sessions.as_array().is_some_and(|a| !a.is_empty()) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    let list = sessions.as_array().unwrap();
    assert!(
        !list.is_empty(),
        "the live session must appear in the inventory"
    );
    assert!(
        list.iter()
            .any(|s| s["is_current"] == serde_json::json!(true)),
        "the calling session should be flagged is_current: {list:?}"
    );
}

#[tokio::test]
async fn sessions_list_unauthenticated_returns_401() {
    let state = test_state().await;
    let app = build_test_app(state).await;

    let res = app.oneshot(get_req("/rest/auth/sessions")).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn registration_enabled_returns_correct_flag() {
    let state = test_state().await;
    let app = build_test_app(state).await;

    let res = app
        .oneshot(get_req("/rest/auth/registration-enabled"))
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body = body_json(res).await;
    assert_eq!(body["enabled"], serde_json::json!(true));
}

#[tokio::test]
async fn get_current_user_returns_full_user_for_authenticated_session() {
    let state = test_state().await;
    let (username, password) = create_regular_user(&state, "alice").await;
    let app = build_test_app(state).await;
    let cookie = login(&app, username, password).await;

    let res = app
        .oneshot(authed_get("/rest/auth/current_user", &cookie))
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body = body_json(res).await;
    assert_eq!(body["username"], serde_json::json!(username));
    assert!(
        body.get("password_hash").is_none(),
        "password hash must not be exposed"
    );
}

#[tokio::test]
async fn a_revoked_session_cookie_stops_working() {
    let (app, victim) = common::admin_app().await;
    let survivor = common::second_admin_session(&app).await;

    let ok = app
        .clone()
        .oneshot(authed_get("/rest/auth/sessions", &victim))
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::OK);

    let listing = app
        .clone()
        .oneshot(authed_get("/rest/auth/sessions", &survivor))
        .await
        .unwrap();
    let sessions = common::body_json(listing).await;
    let ids: Vec<String> = sessions["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["id"].as_str().map(str::to_owned))
        .collect();
    assert!(
        ids.len() >= 2,
        "both logins should be listed, got {}",
        ids.len()
    );

    let res = app
        .clone()
        .oneshot(
            axum::http::Request::builder()
                .method("DELETE")
                .uri("/rest/auth/sessions")
                .header(axum::http::header::COOKIE, common::csrf_cookie(&survivor))
                .header("X-CSRF-Token", common::csrf_token(&survivor))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let replay = app
        .clone()
        .oneshot(authed_get("/rest/auth/sessions", &victim))
        .await
        .unwrap();
    assert_eq!(
        replay.status(),
        StatusCode::UNAUTHORIZED,
        "a revoked session must not be able to keep making requests"
    );

    let still_ok = app
        .oneshot(authed_get("/rest/auth/sessions", &survivor))
        .await
        .unwrap();
    assert_eq!(still_ok.status(), StatusCode::OK);
}

async fn try_login(
    app: &axum::Router,
    username: &str,
    code: Option<&str>,
) -> (StatusCode, serde_json::Value) {
    let mut body = serde_json::json!({"username": username, "password": "Password1234!"});
    if let Some(code) = code {
        body["code"] = code.into();
    }
    let res = app
        .clone()
        .oneshot(post_json("/rest/auth/login", body))
        .await
        .unwrap();
    let status = res.status();
    if let Some(cookie) = res.headers().get("set-cookie") {
        let cookie = cookie
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let me = app
            .clone()
            .oneshot(authed_get("/rest/auth/me", &cookie))
            .await
            .unwrap();
        assert_eq!(
            me.status() == StatusCode::OK,
            status == StatusCode::OK,
            "a login answered {status} must decide whether the cookie is signed in"
        );
    }
    (status, body_json(res).await)
}

#[tokio::test]
async fn login_asks_for_a_code_only_when_two_factor_is_on() {
    let state = test_state().await;
    let (username, _) = create_admin(&state).await;
    let (other, _) = create_regular_user(&state, "other").await;
    let app = build_test_app(state.clone()).await;

    let id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE username = ?")
        .bind(username)
        .fetch_one(&state.db)
        .await
        .unwrap();
    state
        .begin_totp_setup(kani_app::ids::UserId(id), username)
        .await
        .unwrap();
    let (status, _) = try_login(&app, username, None).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "an unfinished setup must not lock anyone out"
    );

    let (id, _) = enable_two_factor(&state, username).await;
    let (status, body) = try_login(&app, username, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code_required"], true);

    let good = state.current_totp_code(id).await.unwrap();
    let bad = if good == "000000" { "111111" } else { "000000" };
    let (status, body) = try_login(&app, username, Some(bad)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code_required"], true);

    let good = state.current_totp_code(id).await.unwrap();
    let (status, body) = try_login(&app, username, Some(&good)).await;
    assert_eq!((status, &body["ok"]), (StatusCode::OK, &true.into()));

    let (status, _) = try_login(&app, other, None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_backup_code_signs_in_once() {
    let state = test_state().await;
    let (username, _) = create_admin(&state).await;
    let (_, codes) = enable_two_factor(&state, username).await;
    let app = build_test_app(state).await;

    let typed = format!(" {}-{} ", &codes[0][..4].to_lowercase(), &codes[0][4..]);
    assert_eq!(
        try_login(&app, username, Some(&typed)).await.0,
        StatusCode::OK
    );
    let (status, body) = try_login(&app, username, Some(&codes[0])).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code_required"], true);
}

#[tokio::test]
async fn wrong_two_factor_codes_count_towards_the_lockout() {
    let state = test_state().await;
    let (username, _) = create_admin(&state).await;
    let (id, _) = enable_two_factor(&state, username).await;
    let limit = state.get_settings().await.max_login_attempts;
    let app = build_test_app(state.clone()).await;

    for _ in 0..limit {
        try_login(&app, username, Some("not-a-code")).await;
    }
    let good = state.current_totp_code(id).await.unwrap();
    let (status, body) = try_login(&app, username, Some(&good)).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["locked_by"], "identity");
}

#[tokio::test]
async fn a_backup_code_replaces_the_codes_and_switches_two_factor_off() {
    let state = test_state().await;
    let (username, password) = create_admin(&state).await;
    let app = build_test_app(state.clone()).await;
    let cookie = login(&app, username, password).await;
    let (id, codes) = enable_two_factor(&state, username).await;

    let res = app
        .clone()
        .oneshot(authed_post(
            "/rest/auth/totp/backup-codes",
            &cookie,
            serde_json::json!({"code": codes[0]}),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let fresh = body_json(res).await["backup_codes"][0]
        .as_str()
        .unwrap()
        .to_owned();

    for (code, expected, still_on) in [
        (&codes[1], StatusCode::BAD_REQUEST, true),
        (&fresh, StatusCode::NO_CONTENT, false),
    ] {
        let res = app
            .clone()
            .oneshot(authed_post(
                "/rest/auth/totp/disable",
                &cookie,
                serde_json::json!({"code": code}),
            ))
            .await
            .unwrap();
        assert_eq!(res.status(), expected);
        assert_eq!(state.is_totp_enabled(id).await.unwrap(), still_on);
    }
}

#[tokio::test]
async fn an_administrator_can_reset_two_factor_for_a_locked_out_user() {
    let state = test_state().await;
    let (admin, password) = create_admin(&state).await;
    let (user, user_password) = create_regular_user(&state, "locked").await;
    let app = build_test_app(state.clone()).await;
    let admin_cookie = login(&app, admin, password).await;
    let user_cookie = login(&app, user, user_password).await;
    let (id, _) = enable_two_factor(&state, user).await;
    let uri = format!("/rest/admin/users/{}/totp", id.0);

    let listed = body_json(
        app.clone()
            .oneshot(authed_get("/rest/admin/users", &admin_cookie))
            .await
            .unwrap(),
    )
    .await;
    let enabled = |name: &str| {
        listed
            .as_array()
            .unwrap()
            .iter()
            .find(|u| u["username"] == name)
            .unwrap()["totp_enabled"]
            .clone()
    };
    assert_eq!((enabled(user), enabled(admin)), (true.into(), false.into()));

    let res = app
        .clone()
        .oneshot(authed_delete(&uri, &user_cookie))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert!(state.is_totp_enabled(id).await.unwrap());

    for expected in [StatusCode::NO_CONTENT, StatusCode::NOT_FOUND] {
        let res = app
            .clone()
            .oneshot(authed_delete(&uri, &admin_cookie))
            .await
            .unwrap();
        assert_eq!(res.status(), expected);
    }
    assert_eq!(try_login(&app, user, None).await.0, StatusCode::OK);
}
