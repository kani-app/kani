use crate::common;
use common::{insert_chapter, insert_manga, insert_source, start_mock_page_server, test_service};
use kani_app::ServiceError;
use kani_app::ids::{ChapterId, MangaId};
use kani_app::service::AppService;
use kani_core::downloader::MockPageListFetcher;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

struct Shelf {
    svc: AppService,
    source: i64,
    manga: MangaId,
    port: u16,
}

async fn shelf() -> Shelf {
    let svc = test_service().await;
    let source = insert_source(&svc.db, "src").await;
    let manga = insert_manga(&svc.db, source, "m1", "Series").await;
    sqlx::query(
        "INSERT INTO users (id, username, email, password_hash, change_id) VALUES (7, 'r', 'r@x', '', X'00')",
    )
    .execute(&svc.db)
    .await
    .unwrap();
    let port = start_mock_page_server().await;
    Shelf {
        svc,
        source,
        manga,
        port,
    }
}

impl Shelf {
    async fn chapter(&self, source_id: &str, group: &str) -> ChapterId {
        let id = insert_chapter(&self.svc.db, self.manga, source_id, 1.0).await;
        self.set(id, &format!("scanlator = '{group}', name = 'One'"))
            .await;
        id
    }

    async fn held(&self, source_id: &str, group: &str, pages: usize) -> ChapterId {
        let id = self.chapter(source_id, group).await;
        let library = self.svc.settings.read().await.library_path.clone();
        std::fs::create_dir_all(library.join(format!("Series - {}", self.manga))).unwrap();
        self.set(id, "download_status = 2").await;
        let file = self.file(id).await;
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
        for page in 0..pages {
            zip.start_file(
                format!("{page:04}.jpg"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(b"held page").unwrap();
        }
        zip.finish().unwrap();
        self.svc.record_chapter_manifest(id, file).await;
        id
    }

    async fn set(&self, id: ChapterId, change: &str) {
        sqlx::query(&format!("UPDATE chapters SET {change} WHERE id = ?"))
            .bind(id)
            .execute(&self.svc.db)
            .await
            .unwrap();
    }

    async fn file(&self, id: ChapterId) -> PathBuf {
        self.svc.chapter_cbz_path(id).await.unwrap().path
    }

    async fn pages(&self, id: ChapterId) -> Option<usize> {
        let info = self.svc.chapter_cbz_path(id).await.ok()?;
        Some(kani_core::cbz::list_cbz_pages(&info.path).unwrap().len())
    }

    async fn read_up_to(&self, id: ChapterId, page: i64) {
        sqlx::query(
            "INSERT INTO user_chapter_tracking (user_id, chapter_id, last_page_read, last_read_at) \
             VALUES (7, ?, ?, '2026-01-01T00:00:00Z')",
        )
        .bind(id)
        .bind(page)
        .execute(&self.svc.db)
        .await
        .unwrap();
    }

    async fn position(&self, id: ChapterId) -> Option<i64> {
        sqlx::query_scalar(
            "SELECT last_page_read FROM user_chapter_tracking WHERE user_id = 7 AND chapter_id = ?",
        )
        .bind(id)
        .fetch_optional(&self.svc.db)
        .await
        .unwrap()
    }

    fn serve(&self, pages: usize) {
        self.svc.register_mock_source(
            self.source,
            MockPageListFetcher::succeeding(pages, self.port),
        );
    }

    async fn ended(&self, job: uuid::Uuid) -> String {
        for _ in 0..500 {
            let status = self.svc.job_manager.status(job).await.unwrap().status;
            if matches!(status.as_str(), "completed" | "failed" | "cancelled") {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the replacement never ended");
    }

    async fn prefer(&self, group: &str) {
        self.svc
            .set_scanlator_pref(self.manga, group, 10, false)
            .await
            .unwrap();
    }

    async fn offers(&self) -> usize {
        self.svc.evaluate_upgrades(self.manga).await.unwrap().len()
    }
}

#[tokio::test]
async fn a_better_upload_takes_over_only_once_it_has_arrived_and_can_be_undone() {
    let s = shelf().await;
    let chapter = s.held("c1", "A", 3).await;
    s.read_up_to(chapter, 2).await;
    s.set(
        chapter,
        "source_page_count = 6, delete_status = 'pending_delete'",
    )
    .await;
    assert_eq!(s.offers().await, 1);
    s.svc
        .register_mock_source(s.source, MockPageListFetcher::slow(300, 6, s.port));

    let job = s.svc.apply_upgrade(chapter, None, None).await.unwrap();
    assert_eq!(s.pages(chapter).await, Some(3), "readable while it waits");
    let again = s.svc.apply_upgrade(chapter, None, None).await.unwrap_err();
    assert!(matches!(again, ServiceError::Conflict(_)), "{again:?}");
    let undo = s.svc.put_back_replaced(chapter, None).await.unwrap_err();
    assert!(matches!(undo, ServiceError::NotFound(_)), "{undo:?}");
    assert_eq!(s.ended(job).await, "completed");

    assert_eq!(s.pages(chapter).await, Some(6));
    assert_eq!(
        s.position(chapter).await,
        Some(4),
        "two thirds of the way in"
    );
    let owed: Option<String> =
        sqlx::query_scalar("SELECT delete_status FROM chapters WHERE id = ?")
            .bind(chapter)
            .fetch_one(&s.svc.db)
            .await
            .unwrap();
    assert_eq!(
        owed, None,
        "a delete owed to the old copy must not hit the new one"
    );
    assert_eq!(s.offers().await, 0);

    assert_eq!(
        s.svc.put_back_replaced(chapter, None).await.unwrap(),
        chapter
    );
    assert_eq!(s.pages(chapter).await, Some(3));
    assert_eq!(s.position(chapter).await, Some(2));
    assert_eq!(
        s.offers().await,
        0,
        "a copy put back on purpose is not nagged about"
    );

    s.svc.put_back_replaced(chapter, None).await.unwrap();
    assert_eq!(s.pages(chapter).await, Some(6), "and switched again");
}

#[tokio::test]
async fn a_replacement_that_fails_leaves_the_chapter_as_it_was() {
    let broken = common::origin::TestOrigin::start().await;
    for source in [
        MockPageListFetcher::failing("404 not found"),
        MockPageListFetcher::succeeding(4, 0),
        MockPageListFetcher::succeeding(6, broken.port()),
    ] {
        let s = shelf().await;
        let chapter = s.held("c1", "A", 3).await;
        s.set(chapter, "source_page_count = 6").await;
        s.offers().await;
        s.svc.register_mock_source(s.source, source);

        let job = s.svc.apply_upgrade(chapter, None, None).await.unwrap();
        assert_eq!(s.ended(job).await, "failed");
        assert_eq!(s.pages(chapter).await, Some(3));
        let (status, error): (i64, Option<String>) =
            sqlx::query_as("SELECT download_status, download_error FROM chapters WHERE id = ?")
                .bind(chapter)
                .fetch_one(&s.svc.db)
                .await
                .unwrap();
        assert_eq!((status, error), (2, None));
        assert_eq!(s.offers().await, 1, "it can be tried again");
    }
}

#[tokio::test]
async fn the_preferred_groups_version_replaces_the_held_one_and_can_be_undone() {
    let s = shelf().await;
    let held = s.held("c1", "A", 4).await;
    let better = s.chapter("c2", "B").await;
    s.read_up_to(held, 2).await;
    s.prefer("B").await;
    assert_eq!(s.offers().await, 1);
    s.serve(8);

    let job = s.svc.apply_upgrade(held, Some(better), None).await.unwrap();
    assert_eq!(s.ended(job).await, "completed");
    assert_eq!(s.pages(better).await, Some(8));
    assert_eq!(
        s.pages(held).await,
        None,
        "only one copy counts as downloaded"
    );
    assert_eq!(s.position(better).await, Some(4));

    assert_eq!(s.svc.put_back_replaced(better, None).await.unwrap(), held);
    assert_eq!(s.pages(held).await, Some(4));
    assert_eq!(s.pages(better).await, None);
    assert_eq!(s.offers().await, 0);
}

#[tokio::test]
async fn a_better_version_that_is_already_downloaded_is_not_fetched_again() {
    let s = shelf().await;
    let held = s.held("c1", "A", 3).await;
    let better = s.chapter("c2", "B").await;
    s.serve(5);
    let job = s.svc.download_chapter(better).await.unwrap();
    assert_eq!(s.ended(job).await, "completed");
    assert_ne!(s.file(held).await, s.file(better).await);
    assert_eq!(
        s.pages(held).await,
        Some(3),
        "two groups never share a file"
    );
    assert_eq!(s.pages(better).await, Some(5));

    s.prefer("B").await;
    s.offers().await;
    s.svc
        .register_mock_source(s.source, MockPageListFetcher::failing("404 not found"));
    let job = s.svc.apply_upgrade(held, None, None).await.unwrap();
    assert_eq!(s.ended(job).await, "completed");
    assert_eq!(s.pages(held).await, None);
    assert_eq!(s.pages(better).await, Some(5));
}

#[tokio::test]
async fn only_what_is_offered_can_be_applied_and_only_what_is_kept_can_be_put_back() {
    let s = shelf().await;
    let held = s.held("c1", "A", 3).await;
    let other = s.chapter("c2", "B").await;
    for candidate in [None, Some(other)] {
        let refused = s
            .svc
            .apply_upgrade(held, candidate, None)
            .await
            .unwrap_err();
        assert!(matches!(refused, ServiceError::NotFound(_)), "{refused:?}");
    }
    assert_eq!(s.pages(held).await, Some(3));

    s.set(held, "source_page_count = 5").await;
    s.offers().await;
    s.serve(5);
    let job = s.svc.apply_upgrade(held, None, None).await.unwrap();
    assert_eq!(s.ended(job).await, "completed");
    assert_eq!(
        s.svc.purge_replaced(30).await.unwrap(),
        0,
        "set aside just now"
    );
    assert_eq!(s.svc.purge_replaced(0).await.unwrap(), 1);
    let gone = s.svc.put_back_replaced(held, None).await.unwrap_err();
    assert!(matches!(gone, ServiceError::NotFound(_)), "{gone:?}");
    assert_eq!(s.pages(held).await, Some(5));
}
