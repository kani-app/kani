//! Shared integration-test fixtures for kani-app and kani-web.
//!
//! Provides an in-memory SQLite pool with migrations applied, a test
//! `AppService`, and minimal row inserters. Consumed via `[dev-dependencies]`.
#![allow(clippy::unwrap_used)]

pub mod origin;

pub use origin::TestOrigin;

use kani_app::ids::{ChapterId, MangaId, UserId};
use kani_app::service::AppService;
use sqlx::SqlitePool;

/// Fails when a file in `tests/` belongs to no test binary, because its tests would never run.
pub fn assert_every_test_file_is_compiled(manifest_dir: &str) {
    let root = std::path::Path::new(manifest_dir);
    let main = std::fs::read_to_string(root.join("tests/main.rs")).unwrap();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let missing: Vec<String> = std::fs::read_dir(root.join("tests"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .map(|path| path.file_stem().unwrap().to_string_lossy().into_owned())
        .filter(|name| {
            let module = format!("mod {name};");
            let target = format!("name = \"{name}\"");
            name != "main"
                && !main.lines().any(|line| line == module)
                && !manifest.lines().any(|line| line == target)
        })
        .collect();
    assert!(
        missing.is_empty(),
        "add these to tests/main.rs, or their tests never run: {missing:?}"
    );
}

/// In-memory SQLite pool with all migrations applied.
pub async fn test_db() -> SqlitePool {
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    sqlx::migrate!("../migrations").run(&pool).await.unwrap();
    pool
}

/// An `AppService` wired to a fresh in-memory database.
pub async fn test_service() -> AppService {
    AppService::new_for_test(test_db().await).await
}

/// Inserts a minimal source row; returns its id.
pub async fn insert_source(pool: &SqlitePool, name: &str) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO sources (name, version, enabled) VALUES (?, '0.1', 1) RETURNING id",
    )
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Inserts a minimal manga row (status 0 = Unknown) whose chapters were listed before; returns its id.
pub async fn insert_manga(
    pool: &SqlitePool,
    source_id: i64,
    source_manga_id: &str,
    name: &str,
) -> MangaId {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO manga (source_id, source_manga_id, name, status, chapters_listed) \
         VALUES (?, ?, ?, 0, 1) RETURNING id",
    )
    .bind(source_id)
    .bind(source_manga_id)
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap();
    MangaId(id)
}

/// Inserts a chapter row; returns its id.
pub async fn insert_chapter(
    pool: &SqlitePool,
    manga_id: MangaId,
    source_chapter_id: &str,
    number: f64,
) -> ChapterId {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO chapters (manga_id, source_chapter_id, chapter_number, language) \
         VALUES (?, ?, ?, 'en') RETURNING id",
    )
    .bind(manga_id)
    .bind(source_chapter_id)
    .bind(number)
    .fetch_one(pool)
    .await
    .unwrap();
    ChapterId(id)
}

/// Inserts a minimal user row; returns its id.
pub async fn insert_user(pool: &SqlitePool, username: &str) -> UserId {
    UserId(
        sqlx::query_scalar(
            "INSERT INTO users (username, email, password_hash, change_id) \
             VALUES (?, ?, 'hash', randomblob(16)) RETURNING id",
        )
        .bind(username)
        .bind(format!("{username}@test.local"))
        .fetch_one(pool)
        .await
        .unwrap(),
    )
}
