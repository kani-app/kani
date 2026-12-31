use crate::common;
use axum::Router;
use axum::http::StatusCode;
use common::{
    authed_get, authed_patch, authed_post, authed_put, body_json, get_req, insert_chapter,
    insert_source, login, put_json,
};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use tower::ServiceExt;

const EVERYWHERE: [&str; 6] = [
    "/rest/library?page=1&page_size=20",
    "/rest/manga/{id}/details",
    "/rest/manga/{id}/chapters?page=1&page_size=50",
    "/rest/recent_updates?page=1&followed=true",
    "/rest/updates?page=1&followed=true",
    "/rest/me/attention",
];

fn count_new(value: &Value) -> i64 {
    match value {
        Value::Object(o) => o
            .iter()
            .map(|(key, value)| match key.as_str() {
                "is_new" => i64::from(value == &json!(true)),
                "new_chapter_count" | "new_chapters" => value.as_i64().unwrap(),
                "chapters" if o.get("state") == Some(&json!("new")) => {
                    value.as_array().unwrap().len() as i64
                }
                _ => count_new(value),
            })
            .sum(),
        Value::Array(a) => a.iter().map(count_new).sum(),
        _ => 0,
    }
}

async fn get(app: &Router, cookie: &str, uri: &str) -> Value {
    let res = app.clone().oneshot(authed_get(uri, cookie)).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK, "{uri}");
    body_json(res).await
}

async fn send(app: &Router, request: axum::http::Request<axum::body::Body>) {
    let res = app.clone().oneshot(request).await.unwrap();
    assert!(res.status().is_success(), "{}", res.status());
}

async fn new_everywhere(app: &Router, cookie: &str, manga: i64) -> Vec<i64> {
    let mut counts = vec![];
    for uri in EVERYWHERE {
        let uri = uri.replace("{id}", &manga.to_string());
        counts.push(count_new(&get(app, cookie, &uri).await));
    }
    counts
}

async fn released(db: &SqlitePool, manga: i64, key: &str, number: f64, at: &str) -> i64 {
    let id: i64 = insert_chapter(db, manga.into(), key, number).await.into();
    sqlx::query("UPDATE chapters SET discovered_at = ? WHERE id = ?")
        .bind(at)
        .bind(id)
        .execute(db)
        .await
        .unwrap();
    id
}

struct Two {
    app: Router,
    db: SqlitePool,
    admin: String,
    reader: String,
    source: i64,
}

async fn two_people() -> Two {
    let state = common::test_state().await;
    let (name, password) = common::create_admin(&state).await;
    let (other, other_password) = common::create_regular_user(&state, "reader").await;
    let db = state.db.clone();
    sqlx::query("UPDATE users SET created_at = '2026-01-01 00:00:00'")
        .execute(&db)
        .await
        .unwrap();
    let source = insert_source(&db, "src").await;
    let app = common::build_test_app(state).await;
    let admin = login(&app, name, password).await;
    let reader = login(&app, other, other_password).await;
    Two {
        app,
        db,
        admin,
        reader,
        source,
    }
}

async fn series(two: &Two, name: &str) -> i64 {
    common::insert_manga(&two.db, two.source, name, name)
        .await
        .into()
}

async fn follow(two: &Two, cookie: &str, manga: i64, followed: bool) {
    let uri = format!("/rest/manga/{manga}/tracking");
    send(
        &two.app,
        put_json(&uri, cookie, json!({ "followed": followed })),
    )
    .await;
}

async fn read(two: &Two, cookie: &str, chapter: i64) {
    send(
        &two.app,
        authed_put(
            "/rest/chapters/read_status",
            cookie,
            json!({ "chapter_ids": [chapter], "is_read": true }),
        ),
    )
    .await;
}

#[tokio::test]
async fn every_page_agrees_on_what_is_new_for_each_person() {
    let two = two_people().await;
    let (app, admin, reader) = (&two.app, two.admin.as_str(), two.reader.as_str());
    let manga = series(&two, "Series").await;
    insert_chapter(&two.db, manga.into(), "c1", 1.0).await;
    released(&two.db, manga, "c2", 2.0, "2026-02-02 00:00:00").await;
    released(&two.db, manga, "c3", 3.0, "2026-02-02 00:00:00").await;
    let other_version = released(&two.db, manga, "c3b", 3.0, "2026-02-03 00:00:00").await;
    follow(&two, admin, manga, true).await;
    follow(&two, reader, manga, true).await;

    assert_eq!(new_everywhere(app, admin, manga).await, [2; 6]);
    assert_eq!(new_everywhere(app, admin, manga).await, [2; 6]);

    read(&two, admin, other_version).await;
    assert_eq!(new_everywhere(app, admin, manga).await, [1; 6]);
    assert_eq!(new_everywhere(app, reader, manga).await, [2; 6]);

    let seen = format!("/rest/manga/{manga}/seen");
    send(app, authed_patch(&seen, admin, json!({}))).await;
    assert_eq!(new_everywhere(app, admin, manga).await, [0; 6]);
    assert_eq!(new_everywhere(app, reader, manga).await, [2; 6]);

    released(&two.db, manga, "c4", 4.0, "2999-01-01 00:00:00").await;
    let sent = authed_patch(
        &format!("/rest/manga/{manga}/notes"),
        admin,
        json!({ "notes": "x" }),
    );
    send(app, sent).await;
    assert_eq!(new_everywhere(app, admin, manga).await, [1; 6]);
    assert_eq!(new_everywhere(app, reader, manga).await, [3; 6]);
}

fn listed(page: &Value) -> Vec<(String, String, Vec<f64>)> {
    let text = |v: &Value| v.as_str().unwrap().to_string();
    page["series"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let chapters = s["chapters"].as_array().unwrap();
            let numbers = chapters.iter().map(|c| c["number"].as_f64().unwrap());
            (text(&s["name"]), text(&s["state"]), numbers.collect())
        })
        .collect()
}

fn row(name: &str, state: &str, chapters: &[f64]) -> (String, String, Vec<f64>) {
    (name.into(), state.into(), chapters.to_vec())
}

#[tokio::test]
async fn updates_have_one_row_per_series_with_what_is_new_first() {
    let two = two_people().await;
    let (app, admin, reader) = (&two.app, two.admin.as_str(), two.reader.as_str());
    let uri = "/rest/updates?page=1";
    let many = series(&two, "Many").await;
    released(&two.db, many, "c3", 3.0, "2026-02-03 08:00:00").await;
    let first = released(&two.db, many, "c1", 1.0, "2026-02-01 08:00:00").await;
    let second = released(&two.db, many, "c2", 2.0, "2026-02-03 08:00:00").await;
    let last = series(&two, "Last").await;
    released(&two.db, last, "c9", 9.0, "2026-02-04 08:00:00").await;

    let page = get(app, admin, uri).await;
    assert_eq!(
        listed(&page),
        [
            row("Last", "new", &[9.0]),
            row("Many", "new", &[1.0, 2.0, 3.0])
        ]
    );
    assert_eq!(page["series"][1]["found_at"], "2026-02-03T08:00:00Z");
    assert_eq!(page["series"][1]["chapters"][0]["id"], first);
    assert_eq!(page["total_pages"], 1);
    assert_eq!(page["has_next_page"], false);

    read(&two, admin, second).await;
    send(
        app,
        authed_patch(&format!("/rest/manga/{last}/seen"), admin, json!({})),
    )
    .await;
    assert_eq!(
        listed(&get(app, admin, uri).await),
        [
            row("Many", "new", &[1.0, 3.0]),
            row("Last", "dismissed", &[9.0])
        ]
    );
    assert_eq!(
        listed(&get(app, reader, uri).await),
        [
            row("Last", "new", &[9.0]),
            row("Many", "new", &[1.0, 2.0, 3.0])
        ]
    );

    read(&two, admin, first).await;
    let third: i64 = sqlx::query_scalar("SELECT id FROM chapters WHERE source_chapter_id = 'c3'")
        .fetch_one(&two.db)
        .await
        .unwrap();
    read(&two, admin, third).await;
    assert_eq!(
        listed(&get(app, admin, uri).await),
        [
            row("Last", "dismissed", &[9.0]),
            row("Many", "read", &[2.0, 3.0])
        ]
    );

    let malformed = authed_get("/rest/updates?page=0", admin);
    let res = app.clone().oneshot(malformed).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let res = app.clone().oneshot(get_req(uri)).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn updates_are_split_into_pages_of_series() {
    let two = two_people().await;
    for n in 0..51 {
        let manga = series(&two, &format!("s{n}")).await;
        released(&two.db, manga, &format!("a{n}"), 1.0, "2026-02-01 08:00:00").await;
        released(&two.db, manga, &format!("b{n}"), 2.0, "2026-02-01 08:00:00").await;
    }
    let page = async |uri: &str| {
        let page = get(&two.app, &two.admin, uri).await;
        let series = page["series"].as_array().unwrap().len();
        (
            series,
            page["has_next_page"].clone(),
            page["total_pages"].clone(),
        )
    };
    assert_eq!(
        page("/rest/updates?page=1").await,
        (50, json!(true), json!(2))
    );
    assert_eq!(
        page("/rest/updates?page=2").await,
        (1, json!(false), json!(2))
    );
    assert_eq!(
        page("/rest/updates?page=1&followed=true").await,
        (0, json!(false), json!(0))
    );
}

#[tokio::test]
async fn updates_can_be_dismissed_for_followed_series_alone() {
    let two = two_people().await;
    let (app, admin, reader) = (&two.app, two.admin.as_str(), two.reader.as_str());
    let mut ids = vec![];
    for name in ["Followed", "Other"] {
        let manga = series(&two, name).await;
        released(&two.db, manga, "c1", 1.0, "2026-02-02 00:00:00").await;
        ids.push(manga);
    }
    follow(&two, admin, ids[0], true).await;
    let left = async |cookie: &str| {
        let all = get(app, cookie, "/rest/recent_updates?page=1").await;
        count_new(&all)
    };
    let dismiss = async |followed: bool| {
        let body = json!({ "followed": followed });
        send(
            app,
            authed_post("/rest/recent_updates/dismiss", admin, body),
        )
        .await;
    };

    assert_eq!(left(admin).await, 2);
    dismiss(true).await;
    assert_eq!(left(admin).await, 1);
    dismiss(false).await;
    assert_eq!(left(admin).await, 0);
    assert_eq!(left(reader).await, 2);

    let malformed = authed_post("/rest/recent_updates/dismiss", admin, json!({}));
    let res = app.clone().oneshot(malformed).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
    for request in [
        common::post_json("/rest/recent_updates/dismiss", json!({ "followed": true })),
        get_req("/rest/me/attention"),
    ] {
        let res = app.clone().oneshot(request).await.unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn a_person_follows_what_they_read_unless_they_say_otherwise() {
    let two = two_people().await;
    let (app, admin, reader) = (&two.app, two.admin.as_str(), two.reader.as_str());
    let manga = series(&two, "Series").await;
    let first: i64 = insert_chapter(&two.db, manga.into(), "c1", 1.0)
        .await
        .into();
    released(&two.db, manga, "c2", 2.0, "2026-02-02 00:00:00").await;
    let listed = async |cookie: &str| {
        let page = get(app, cookie, "/rest/recent_updates?page=1&followed=true").await;
        let tracking = get(app, cookie, &format!("/rest/manga/{manga}/tracking")).await;
        let listed = page["recent_updates"].as_array().unwrap().len() == 1;
        assert_eq!(page["total_pages"], i64::from(listed));
        assert_eq!(tracking["followed"], listed);
        listed
    };

    assert!(!listed(admin).await);
    read(&two, admin, first).await;
    assert!(listed(admin).await);
    assert!(!listed(reader).await);

    let uri = format!("/rest/manga/{manga}/tracking");
    send(app, put_json(&uri, admin, json!({ "status": "dropped" }))).await;
    assert!(!listed(admin).await);
    follow(&two, admin, manga, true).await;
    assert!(listed(admin).await);
    follow(&two, admin, manga, false).await;
    assert!(!listed(admin).await);

    let everything = get(app, reader, "/rest/recent_updates?page=1").await;
    assert_eq!(everything["recent_updates"][0]["chapter_number"], 2.0);
}

#[tokio::test]
async fn chapters_from_before_an_account_existed_are_not_new_to_it() {
    let two = two_people().await;
    let manga = series(&two, "Series").await;
    released(&two.db, manga, "c1", 1.0, "2026-02-02 00:00:00").await;
    sqlx::query("UPDATE users SET created_at = '2026-03-01 00:00:00' WHERE username = 'reader'")
        .execute(&two.db)
        .await
        .unwrap();

    let uri = "/rest/recent_updates?page=1";
    assert_eq!(count_new(&get(&two.app, &two.admin, uri).await), 1);
    assert_eq!(count_new(&get(&two.app, &two.reader, uri).await), 0);
}

#[tokio::test]
async fn attention_counts_what_went_wrong_outside_the_trash() {
    let two = two_people().await;
    let (kept, trashed) = (series(&two, "Kept").await, series(&two, "Trashed").await);
    for manga in [kept, trashed] {
        for (key, change) in [
            ("failed", "download_error = 'gone'"),
            ("replaced", "download_error = 'gone', download_status = 2"),
            ("better", "download_status = 2, upgrade_available = 1"),
        ] {
            let id: i64 = insert_chapter(&two.db, manga.into(), key, 1.0).await.into();
            sqlx::query(&format!("UPDATE chapters SET {change} WHERE id = {id}"))
                .execute(&two.db)
                .await
                .unwrap();
        }
        sqlx::query(
            "INSERT INTO series_checks (manga_id, checked_at, outcome) \
             VALUES (?, CURRENT_TIMESTAMP, 'failed')",
        )
        .bind(manga)
        .execute(&two.db)
        .await
        .unwrap();
    }
    send(
        &two.app,
        common::authed_delete(&format!("/rest/manga/{trashed}"), &two.admin),
    )
    .await;

    assert_eq!(
        get(&two.app, &two.admin, "/rest/me/attention").await,
        json!({ "new_chapters": 0, "upgrades": 1, "failed_downloads": 1, "unchecked_series": 1 })
    );
}
