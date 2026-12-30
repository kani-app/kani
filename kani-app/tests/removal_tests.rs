use crate::common;
use common::{insert_chapter, insert_manga, insert_source, insert_user, test_service};

use kani_app::ids::{MangaId, UserId};
use kani_app::jobs::trash_purge::TrashPurgeJob;
use kani_app::{AppService, RestoreOptions};
use sqlx::Row;

async fn rows(svc: &AppService, sql: &str) -> Vec<String> {
    sqlx::query(sql)
        .fetch_all(&svc.db)
        .await
        .unwrap()
        .iter()
        .map(|r| r.get::<String, _>(0))
        .collect()
}

async fn run(svc: &AppService, sql: &str) {
    sqlx::raw_sql(sql).execute(&svc.db).await.unwrap();
}

async fn files(svc: &AppService) -> Vec<String> {
    let root = svc.settings.read().await.library_path.clone();
    let mut found = vec![];
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let rel = path.strip_prefix(&root).unwrap();
            found.push(rel.to_string_lossy().into_owned());
            if path.is_dir() {
                folders.push(path);
            }
        }
    }
    found.sort_unstable();
    found
}

async fn write(svc: &AppService, rel: &str) {
    let path = svc.settings.read().await.library_path.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

async fn trashed_series_that_was_renamed(svc: &AppService, title: &str) -> MangaId {
    let source = insert_source(&svc.db, title).await;
    let id = insert_manga(&svc.db, source, title, "Old Name").await;
    let held = insert_chapter(&svc.db, id, "c1", 1.0).await;
    let old = insert_chapter(&svc.db, id, "c2", 1.0).await;
    let stored = format!("Old Name - {id}/Ch. 1.cbz");
    let set_aside = format!(".replaced/{title}.cbz");
    for rel in [
        stored.clone(),
        format!("{title} - {id}/ComicInfo.xml"),
        set_aside.clone(),
        format!("covers/{id}.jpg"),
        format!("covers/{id}_local.jpg"),
        format!("covers/{id}/small.webp"),
    ] {
        write(svc, &rel).await;
    }
    run(
        svc,
        &format!(
            "UPDATE manga SET name = '{title}', local_cover_path = 'covers/{id}_local.jpg' WHERE id = {id}; \
             UPDATE chapters SET file_path = '{stored}', download_status = 2 WHERE id = {held}; \
             INSERT INTO replaced_chapters VALUES ({old}, {held}, '{set_aside}', 0); \
             INSERT INTO cover_thumbnails (manga_id, size, format, path, file_size) \
                 VALUES ({id}, 'small', 'webp', 'covers/{id}/small.webp', 1);"
        ),
    )
    .await;
    svc.trash_manga(id, UserId(1)).await.unwrap();
    id
}

#[tokio::test]
async fn every_way_of_deleting_from_the_trash_leaves_nothing_but_a_log_entry() {
    for way in ["one", "all", "expired"] {
        let svc = test_service().await;
        run(
            &svc,
            "INSERT INTO users (id, username, email, password_hash, change_id) \
             VALUES (1, 'a', 'a@test.local', 'x', x'00') ON CONFLICT DO NOTHING",
        )
        .await;
        write(&svc, "covers/unrelated.jpg").await;
        write(&svc, "Mine - 77/Ch. 1.cbz").await;
        let before = files(&svc).await;
        let id = trashed_series_that_was_renamed(&svc, "New Name").await;
        assert!(files(&svc).await.len() > before.len());

        match way {
            "one" => svc.delete_manga(id, UserId(1)).await.unwrap(),
            "all" => assert_eq!(svc.purge_all_trash(UserId(1)).await.unwrap(), 1),
            _ => {
                run(
                    &svc,
                    "UPDATE manga SET deleted_at = '2020-01-01 00:00:00+00:00'",
                )
                .await;
                let job = svc
                    .job_manager
                    .submit(TrashPurgeJob::new(30))
                    .await
                    .unwrap();
                for _ in 0..200 {
                    if rows(&svc, "SELECT name FROM manga").await.is_empty()
                        || svc.job_manager.status(job).await.unwrap().status == "failed"
                    {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }
        }

        let after: Vec<_> = files(&svc)
            .await
            .into_iter()
            .filter(|f| f != ".replaced")
            .collect();
        assert_eq!(after, before, "{way}");
        assert!(
            rows(&svc, "SELECT name FROM manga").await.is_empty(),
            "{way}"
        );
        let mut log = vec![];
        for _ in 0..50 {
            log = rows(
                &svc,
                "SELECT target FROM audit_log WHERE action = 'manga.delete'",
            )
            .await;
            if !log.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(log, ["New Name"], "{way}");
    }
}

#[tokio::test]
async fn only_a_series_in_the_trash_can_be_deleted_for_good() {
    let svc = test_service().await;
    let source = insert_source(&svc.db, "src").await;
    let id = insert_manga(&svc.db, source, "m", "Kept").await;
    write(&svc, &format!("Kept - {id}/Ch. 1.cbz")).await;

    let refused = svc.delete_manga(id, UserId(1)).await.unwrap_err();

    assert!(refused.to_string().contains("in trash"), "{refused}");
    assert_eq!(rows(&svc, "SELECT name FROM manga").await, ["Kept"]);
    assert!(
        files(&svc)
            .await
            .contains(&format!("Kept - {id}/Ch. 1.cbz"))
    );
}

#[tokio::test]
async fn a_backup_leaves_out_the_trash() {
    let svc = test_service().await;
    let source = insert_source(&svc.db, "src").await;
    insert_manga(&svc.db, source, "kept", "Kept").await;
    let gone = insert_manga(&svc.db, source, "gone", "Gone").await;
    svc.trash_manga(gone, UserId(1)).await.unwrap();

    let backup = svc.export_backup(UserId(1), false, None).await.unwrap();

    let fresh = common::service_with_user().await;
    insert_source(&fresh.db, "src").await;
    fresh
        .restore_backup(UserId(1), &backup, RestoreOptions::default(), None)
        .await
        .unwrap();
    assert_eq!(rows(&fresh, "SELECT name FROM manga").await, ["Kept"]);
}

struct Pair {
    svc: AppService,
    keep: MangaId,
    other: MangaId,
}

async fn duplicates() -> Pair {
    let svc = test_service().await;
    let source = insert_source(&svc.db, "src").await;
    let keep = insert_manga(&svc.db, source, "keep", "Keep").await;
    let other = insert_manga(&svc.db, source, "other", "Other").await;
    for (series, number) in [
        (keep, 1.0),
        (keep, 2.0),
        (other, 1.0),
        (other, 2.0),
        (other, 3.0),
    ] {
        insert_chapter(&svc.db, series, &format!("c{number}"), number).await;
    }
    Pair { svc, keep, other }
}

async fn chapter(svc: &AppService, series: MangaId, number: i64) -> i64 {
    sqlx::query_scalar("SELECT id FROM chapters WHERE manga_id = ? AND chapter_number = ?")
        .bind(series)
        .bind(number)
        .fetch_one(&svc.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_merge_takes_over_what_the_remaining_series_lacks_and_trashes_the_other() {
    let Pair { svc, keep, other } = duplicates().await;
    let (a, b) = (
        insert_user(&svc.db, "a").await,
        insert_user(&svc.db, "b").await,
    );
    let (k1, k2) = (chapter(&svc, keep, 1).await, chapter(&svc, keep, 2).await);
    let (o1, o2) = (chapter(&svc, other, 1).await, chapter(&svc, other, 2).await);
    write(&svc, &format!("covers/{other}_local.jpg")).await;
    run(
        &svc,
        &format!(
            "INSERT INTO user_chapter_tracking (user_id, chapter_id, is_read, last_page_read, last_read_at) VALUES \
                 ({a}, {k1}, 0, 2, '2026-01-01'), ({a}, {o1}, 1, 9, '2026-02-01'), \
                 ({a}, {k2}, 1, 7, '2026-03-01'), ({a}, {o2}, 0, 1, NULL); \
             INSERT INTO user_manga_tracking (user_id, manga_id, status, score) VALUES \
                 ({a}, {keep}, 1, NULL), ({a}, {other}, 4, 8), ({b}, {other}, 4, 6); \
             INSERT INTO user_manga_notes VALUES \
                 ({a}, {keep}, 'mine'), ({a}, {other}, 'lost'), ({b}, {other}, 'theirs'); \
             INSERT INTO user_chapter_notes (user_id, chapter_id, note) VALUES ({a}, {o1}, 'good one'); \
             INSERT INTO user_page_bookmarks (user_id, chapter_id, page_index) VALUES ({a}, {o1}, 4); \
             INSERT INTO trackers (id, name) VALUES (900, 'x'), (901, 'y'); \
             INSERT INTO tracker_manga_mappings (user_id, tracker_id, manga_id, tracker_manga_id) VALUES \
                 ({a}, 900, {keep}, 'k'), ({a}, 900, {other}, 'o'), ({a}, 901, {other}, 'o'); \
             INSERT INTO download_rules (manga_id, rule_type, value) VALUES ({other}, 'language_include', 'en'); \
             INSERT INTO scanlator_preferences (manga_id, scanlator, priority) VALUES ({other}, 'Group', 3); \
             INSERT INTO manga_local_tags (manga_id, name) VALUES ({other}, 'Cosy'); \
             INSERT INTO manga_local_authors (manga_id, name, role) VALUES ({other}, 'Wrong', 'author'); \
             UPDATE manga SET local_name = 'My title', local_description = 'Mine' WHERE id = {keep}; \
             UPDATE manga SET local_name = 'Their title', local_status = 3, tags_overridden = 1, \
                 authors_overridden = 0, scanlator_mode = 'whitelist', cover_overridden = 1, \
                 local_cover_path = 'covers/{other}_local.jpg' WHERE id = {other};"
        ),
    )
    .await;

    svc.merge_duplicate(keep.0, other.0, a).await.unwrap();

    let read = format!(
        "SELECT (user_id = {a}) || ' ' || c.chapter_number || ' ' || is_read || ' ' || last_page_read || ' ' || last_read_at \
         FROM user_chapter_tracking t JOIN chapters c ON c.id = t.chapter_id \
         WHERE c.manga_id = {keep} ORDER BY c.chapter_number"
    );
    let expect = [
        (read, vec!["1 1.0 1 9 2026-02-01", "1 2.0 1 7 2026-03-01"]),
        (
            format!(
                "SELECT status || ' ' || score FROM user_manga_tracking WHERE manga_id = {keep} ORDER BY user_id"
            ),
            vec!["1 8.0", "4 6.0"],
        ),
        (
            format!("SELECT note FROM user_manga_notes WHERE manga_id = {keep} ORDER BY user_id"),
            vec!["mine", "theirs"],
        ),
        (
            format!("SELECT note FROM user_chapter_notes WHERE chapter_id = {k1}"),
            vec!["good one"],
        ),
        (
            format!("SELECT page_index || '' FROM user_page_bookmarks WHERE chapter_id = {k1}"),
            vec!["4"],
        ),
        (
            format!(
                "SELECT tracker_id || tracker_manga_id FROM tracker_manga_mappings WHERE manga_id = {keep} ORDER BY 1"
            ),
            vec!["900k", "901o"],
        ),
        (
            format!("SELECT value FROM download_rules WHERE manga_id = {keep}"),
            vec!["en"],
        ),
        (
            format!(
                "SELECT scanlator || priority FROM scanlator_preferences WHERE manga_id = {keep}"
            ),
            vec!["Group3"],
        ),
        (
            format!("SELECT name FROM manga_local_tags WHERE manga_id = {keep}"),
            vec!["Cosy"],
        ),
        (
            format!("SELECT name FROM manga_local_authors WHERE manga_id = {keep}"),
            vec![],
        ),
        (
            format!(
                "SELECT local_name || '|' || local_description || '|' || local_status || '|' || tags_overridden || \
                 authors_overridden || cover_overridden || '|' || scanlator_mode FROM manga WHERE id = {keep}"
            ),
            vec!["My title|Mine|3|101|whitelist"],
        ),
        (
            "SELECT name FROM manga WHERE deleted_at IS NOT NULL".into(),
            vec!["Other"],
        ),
        (
            format!("SELECT note FROM user_manga_notes WHERE manga_id = {other} ORDER BY user_id"),
            vec!["lost", "theirs"],
        ),
    ];
    for (sql, expected) in expect {
        assert_eq!(rows(&svc, &sql).await, expected, "{sql}");
    }
    assert!(
        files(&svc)
            .await
            .contains(&format!("covers/{keep}_local.jpg"))
    );
}

#[tokio::test]
async fn a_merge_keeps_what_someone_chose_to_hear_about() {
    let Pair { svc, keep, other } = duplicates().await;
    let (a, b) = (
        insert_user(&svc.db, "a").await,
        insert_user(&svc.db, "b").await,
    );
    run(
        &svc,
        &format!(
            "INSERT INTO user_manga_tracking (user_id, manga_id, notify_new_chapters, followed) VALUES \
                 ({a}, {keep}, 1, NULL), ({a}, {other}, 0, 1), ({b}, {keep}, 1, 0), ({b}, {other}, 1, 1)"
        ),
    )
    .await;

    svc.merge_duplicate(keep.0, other.0, a).await.unwrap();

    let kept: Vec<(bool, Option<bool>)> = sqlx::query_as(
        "SELECT notify_new_chapters, followed FROM user_manga_tracking \
         WHERE manga_id = ? ORDER BY user_id",
    )
    .bind(keep)
    .fetch_all(&svc.db)
    .await
    .unwrap();
    assert_eq!(kept, [(false, Some(true)), (true, Some(false))]);
}

#[tokio::test]
async fn a_merge_with_a_series_in_the_trash_is_refused() {
    let Pair { svc, keep, other } = duplicates().await;
    svc.trash_manga(other, UserId(1)).await.unwrap();

    for (stays, goes) in [(keep, other), (other, keep)] {
        let refused = svc.merge_duplicate(stays.0, goes.0, UserId(1)).await;
        assert!(matches!(refused, Err(kani_app::ServiceError::NotFound(_))));
    }
}
