use crate::common;
use common::{insert_chapter, insert_manga, insert_source, insert_user, test_service};

use kani_app::ids::{MangaId, UserId};
use kani_app::models::{LibraryManga, LocalMetadataUpdate};
use kani_app::patch::Patch;
use kani_app::service::library::filter::LibraryFilter;
use kani_app::service::smart_collections::SmartCollectionRule;
use kani_app::{AppService, RestoreOptions};
use kani_shared::types::MangaSortOrder;

const USER: UserId = UserId(1);

async fn ids(svc: &AppService, filter: LibraryFilter) -> Vec<MangaId> {
    let filter = LibraryFilter {
        page: 1,
        page_size: 50,
        ..filter
    };
    let (found, _, _): (Vec<LibraryManga>, _, _) =
        svc.get_library_filtered(USER, &filter).await.unwrap();
    found.iter().map(|m| m.id).collect()
}

async fn series_called(svc: &AppService, name: &str) -> MangaId {
    sqlx::query_scalar("SELECT id FROM series WHERE name = ?")
        .bind(name)
        .fetch_one(&svc.db)
        .await
        .unwrap()
}

async fn an_edited_series(svc: &AppService) -> MangaId {
    assert_eq!(insert_user(&svc.db, "me").await, USER);
    let source = insert_source(&svc.db, "src").await;
    let id = insert_manga(&svc.db, source, "m1", "Alpha of the source").await;
    insert_manga(&svc.db, source, "m2", "Middle").await;
    let chapter = insert_chapter(&svc.db, id, "c1", 1.0).await;
    sqlx::raw_sql(&format!(
        "UPDATE chapters SET download_status = 2 WHERE id = {chapter}; \
         UPDATE manga SET status = 0, description = 'Dull'; \
         INSERT INTO tags (id, name) VALUES (70, 'Theirs'); \
         INSERT INTO people (id, name) VALUES (70, 'Their Author'); \
         INSERT INTO manga_tags (manga_id, tag_id) SELECT id, 70 FROM manga; \
         INSERT INTO manga_people (manga_id, person_id, role) \
             SELECT m.id, 70, r.value FROM manga m, json_each('[\"author\",\"artist\"]') r;"
    ))
    .execute(&svc.db)
    .await
    .unwrap();
    let one = |name: &str| Patch::Set(vec![name.to_string()]);
    let edits = LocalMetadataUpdate {
        local_name: Patch::Set("Zeta by me".into()),
        local_description: Patch::Set("Splendid".into()),
        local_status: Patch::Set(1),
        authors: one("My Author"),
        artists: one("My Artist"),
        tags: one("Mine"),
    };
    svc.update_local_metadata(id, edits, USER).await.unwrap();
    id
}

async fn the_edits_count_everywhere(svc: &AppService) {
    let (edited, other) = (
        series_called(svc, "Zeta by me").await,
        series_called(svc, "Middle").await,
    );
    let id_of = |items: Vec<kani_shared::types::NamedItem>, name: &str| {
        items.iter().find(|i| i.name == name).map(|i| i.id)
    };
    let tags = svc.get_filter_tags().await.unwrap();
    let authors = svc.get_filter_authors().await.unwrap();
    let artists = svc.get_filter_artists().await.unwrap();
    let my_tag = id_of(tags, "Mine");
    let my_author = id_of(authors, "My Author");
    let my_artist = id_of(artists, "My Artist");
    assert!(my_tag.is_some() && my_author.is_some() && my_artist.is_some());

    let all = LibraryFilter::default;
    for (what, filter, expected) in [
        (
            "name",
            LibraryFilter {
                sort_by: MangaSortOrder::NameAsc,
                ..all()
            },
            vec![other, edited],
        ),
        (
            "status",
            LibraryFilter {
                status_filter: Some(1),
                ..all()
            },
            vec![edited],
        ),
        (
            "old status",
            LibraryFilter {
                status_filter: Some(0),
                ..all()
            },
            vec![other],
        ),
        (
            "tag",
            LibraryFilter {
                tag_filter: my_tag,
                ..all()
            },
            vec![edited],
        ),
        (
            "author",
            LibraryFilter {
                author_filter: my_author,
                ..all()
            },
            vec![edited],
        ),
        (
            "artist",
            LibraryFilter {
                artist_filter: my_artist,
                ..all()
            },
            vec![edited],
        ),
        (
            "title search",
            LibraryFilter {
                search: Some("Zeta".into()),
                ..all()
            },
            vec![edited],
        ),
        (
            "text search",
            LibraryFilter {
                search: Some("Splendid".into()),
                ..all()
            },
            vec![edited],
        ),
    ] {
        assert_eq!(ids(svc, filter).await, expected, "{what}");
    }

    for (rule, expected) in [
        (
            SmartCollectionRule::Tag {
                name: "Mine".into(),
            },
            vec![edited],
        ),
        (
            SmartCollectionRule::Tag {
                name: "Theirs".into(),
            },
            vec![other],
        ),
        (SmartCollectionRule::Status { value: 1 }, vec![edited]),
    ] {
        assert_eq!(
            svc.evaluate_collection(&rule, USER).await.unwrap(),
            expected,
            "{rule:?}"
        );
    }

    let details = svc.get_local_manga_details(edited).await.unwrap();
    assert_eq!(Some(details.tags[0].id), my_tag);
    assert_eq!(Some(details.authors[0].id), my_author);
    let feed = svc
        .opds_manga_feed(edited, USER, "http://kani")
        .await
        .unwrap();
    assert!(feed.contains("<title>Zeta by me</title>"), "{feed}");
}

#[tokio::test]
async fn every_edit_counts_in_every_list() {
    let svc = test_service().await;
    let id = an_edited_series(&svc).await;
    the_edits_count_everywhere(&svc).await;

    let chapter: kani_app::ids::ChapterId =
        sqlx::query_scalar("SELECT id FROM chapters WHERE manga_id = ?")
            .bind(id)
            .fetch_one(&svc.db)
            .await
            .unwrap();
    let library = svc.settings.read().await.library_path.clone();
    std::fs::create_dir_all(library.join(format!("Alpha of the source - {id}"))).unwrap();
    let file = svc.chapter_cbz_path(chapter).await.unwrap();
    assert_eq!(file.manga_name, "Zeta by me");
    assert!(file.path.to_string_lossy().contains("Alpha of the source"));
}

#[tokio::test]
async fn a_backup_brings_back_what_a_person_made() {
    let svc = test_service().await;
    let id = an_edited_series(&svc).await;
    let cover = {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(40, 60, image::Rgb([200, 10, 10]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        png.into_inner()
    };
    svc.upload_manga_cover(id, cover, "image/png", USER)
        .await
        .unwrap();
    svc.update_manga_notes(USER, id, Some("Lent to a friend".into()))
        .await
        .unwrap();
    let rule = SmartCollectionRule::Tag {
        name: "Mine".into(),
    };
    svc.create_collection("My shelf".into(), &rule, 0)
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO categories (id, name, sort_order) VALUES (40, 'Cosy', 0), (41, 'Gone', 1);",
    )
    .execute(&svc.db)
    .await
    .unwrap();
    let query = serde_json::json!({"search": "z", "tag_filter": 70, "category_filter": 40});
    svc.create_saved_search(USER, "Mine and cosy".into(), query.to_string())
        .await
        .unwrap();

    let backup = svc.export_backup(USER, true, None).await.unwrap();
    let other = test_service().await;
    assert_eq!(insert_user(&other.db, "me").await, USER);
    insert_source(&other.db, "padding").await;
    insert_source(&other.db, "src").await;
    sqlx::raw_sql(
        "INSERT INTO categories (id, name, sort_order) VALUES (90, 'Cosy', 0); \
         INSERT INTO tags (id, name) VALUES (91, 'Theirs');",
    )
    .execute(&other.db)
    .await
    .unwrap();
    for merge in [false, true] {
        let options = RestoreOptions {
            merge,
            import_categories: false,
            ..RestoreOptions::default()
        };
        other
            .restore_backup(USER, &backup, options, None)
            .await
            .unwrap();
    }

    let restored = series_called(&other, "Zeta by me").await;
    let manga = other.get_manga_by_id(restored).await.unwrap();
    assert_eq!(manga.name, "Alpha of the source");
    assert_eq!(manga.local_description.as_deref(), Some("Splendid"));
    assert_eq!(manga.local_status, Some(1));
    assert!(manga.cover_overridden);
    let stored = other.settings.read().await.library_path.clone();
    assert!(stored.join(manga.local_cover_path.unwrap()).exists());
    let details = other.get_local_manga_details(restored).await.unwrap();
    assert_eq!(details.local_tags, ["Mine"]);
    assert_eq!(details.local_authors, ["My Author"]);
    assert_eq!(details.local_artists, ["My Artist"]);
    let note = other.get_manga_note(USER, restored).await.unwrap();
    assert_eq!(note.as_deref(), Some("Lent to a friend"));

    let collections = other.list_collections().await.unwrap();
    assert_eq!(collections.len(), 1);
    assert_eq!(collections[0].name, "My shelf");
    let searches = other.list_saved_searches(USER).await.unwrap();
    assert_eq!(searches.len(), 1);
    let query: serde_json::Value = serde_json::from_str(&searches[0].query_json).unwrap();
    assert_eq!(
        query,
        serde_json::json!({"search": "z", "tag_filter": 91, "category_filter": 90})
    );
}
