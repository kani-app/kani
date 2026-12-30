use crate::common;
use common::{insert_manga, insert_source, insert_user, test_service};

use kani_app::AppService;
use kani_app::ids::{ChapterId, MangaId, UserId};
use kani_app::service::library::filter::LibraryFilter;

const YESTERDAY: &str = "2026-06-01 10:00:00";
const LONG_AGO: &str = "2026-01-01 10:00:00";

#[derive(Clone, Copy)]
struct Chapter {
    number: f64,
    group: &'static str,
    downloaded: bool,
    listed: bool,
    read: Option<(bool, i64, &'static str)>,
}

fn chapter(number: f64) -> Chapter {
    Chapter {
        number,
        group: "Group",
        downloaded: true,
        listed: true,
        read: None,
    }
}

impl Chapter {
    fn finished(self, at: &'static str) -> Self {
        Self {
            read: Some((true, 0, at)),
            ..self
        }
    }
    fn stopped_at(self, page: i64, at: &'static str) -> Self {
        Self {
            read: Some((false, page, at)),
            ..self
        }
    }
    fn by(self, group: &'static str) -> Self {
        Self { group, ..self }
    }
    fn not_downloaded(self) -> Self {
        Self {
            downloaded: false,
            ..self
        }
    }
    fn gone_from_the_source(self) -> Self {
        Self {
            listed: false,
            ..self
        }
    }
}

struct State {
    what: &'static str,
    chapters: Vec<Chapter>,
    preferences: &'static str,
    expected: Option<(f64, &'static str, i64, bool)>,
}

fn states() -> Vec<State> {
    let state = |what, chapters, expected| State {
        what,
        chapters,
        preferences: "",
        expected,
    };
    vec![
        state(
            "nothing read",
            vec![chapter(2.0), chapter(1.0).not_downloaded()],
            Some((1.0, "Group", 0, false)),
        ),
        state(
            "the next chapter is not downloaded",
            vec![
                chapter(17.0).finished(YESTERDAY),
                chapter(18.0).not_downloaded(),
                chapter(24.0),
            ],
            Some((18.0, "Group", 0, true)),
        ),
        state(
            "stopped inside the only chapter started",
            vec![
                chapter(8.0).stopped_at(3, YESTERDAY),
                chapter(9.0),
                chapter(1.0),
            ],
            Some((8.0, "Group", 3, true)),
        ),
        state(
            "two chapters part-read",
            vec![
                chapter(3.0).stopped_at(5, LONG_AGO),
                chapter(9.0).stopped_at(2, YESTERDAY),
            ],
            Some((9.0, "Group", 2, true)),
        ),
        state(
            "abandoned long ago, then read past it",
            vec![
                chapter(3.0).stopped_at(5, LONG_AGO),
                chapter(9.0).finished(YESTERDAY),
                chapter(10.0),
            ],
            Some((10.0, "Group", 0, true)),
        ),
        state(
            "nothing after the last one, but one left open",
            vec![
                chapter(1.0),
                chapter(3.0).stopped_at(5, LONG_AGO),
                chapter(9.0).finished(YESTERDAY),
            ],
            Some((3.0, "Group", 5, true)),
        ),
        state(
            "everything read",
            vec![
                chapter(1.0).finished(LONG_AGO),
                chapter(2.0).finished(YESTERDAY),
            ],
            None,
        ),
        state(
            "read in another group's version",
            vec![
                chapter(1.0).by("A").finished(YESTERDAY),
                chapter(1.0).by("B"),
                chapter(2.0).by("B"),
            ],
            Some((2.0, "B", 0, true)),
        ),
        state(
            "the version part-read wins over the others",
            vec![
                chapter(1.0).by("A"),
                chapter(1.0).by("B").stopped_at(4, YESTERDAY),
            ],
            Some((1.0, "B", 4, true)),
        ),
        state(
            "the next one is neither on disk nor at the source",
            vec![
                chapter(1.0).finished(YESTERDAY),
                chapter(2.0).not_downloaded().gone_from_the_source(),
                chapter(3.0),
            ],
            Some((3.0, "Group", 0, true)),
        ),
        State {
            what: "a group blocked for the whole library",
            chapters: vec![
                chapter(1.0).finished(YESTERDAY),
                chapter(2.0).by("Bad"),
                chapter(3.0),
            ],
            preferences: "INSERT INTO scanlator_preferences (manga_id, scanlator, blocked) \
                          VALUES (NULL, 'Bad', 1);",
            expected: Some((3.0, "Group", 0, true)),
        },
        State {
            what: "a group preferred over another",
            chapters: vec![chapter(1.0).by("A"), chapter(1.0).by("B")],
            preferences: "INSERT INTO scanlator_preferences (manga_id, scanlator, priority) \
                          SELECT id, 'B', 5 FROM manga;",
            expected: Some((1.0, "B", 0, false)),
        },
        State {
            what: "only groups allowed for the whole library",
            chapters: vec![
                chapter(1.0).by("Good").finished(YESTERDAY),
                chapter(2.0).by("Other"),
                chapter(3.0).by("Good"),
            ],
            preferences: "UPDATE manga SET scanlator_mode = 'whitelist'; \
                          INSERT INTO scanlator_preferences (manga_id, scanlator) \
                          VALUES (NULL, 'Good');",
            expected: Some((3.0, "Good", 0, true)),
        },
    ]
}

async fn seed(state: &State) -> (AppService, UserId, MangaId) {
    let svc = test_service().await;
    let user = insert_user(&svc.db, "reader").await;
    let source = insert_source(&svc.db, "src").await;
    let manga = insert_manga(&svc.db, source, "m", "Series").await;
    for (i, c) in state.chapters.iter().enumerate() {
        let id: ChapterId = sqlx::query_scalar(
            "INSERT INTO chapters (manga_id, source_chapter_id, chapter_number, language, \
             scanlator, download_status, is_orphaned, page_count) \
             VALUES (?, ?, ?, 'en', ?, ?, ?, 20) RETURNING id",
        )
        .bind(manga)
        .bind(i.to_string())
        .bind(c.number)
        .bind(c.group)
        .bind(if c.downloaded { 2 } else { 0 })
        .bind(!c.listed)
        .fetch_one(&svc.db)
        .await
        .unwrap();
        if let Some((read, page, at)) = c.read {
            sqlx::query(
                "INSERT INTO user_chapter_tracking \
                 (user_id, chapter_id, is_read, last_page_read, last_read_at) \
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(user)
            .bind(id)
            .bind(read)
            .bind(page)
            .bind(at)
            .execute(&svc.db)
            .await
            .unwrap();
        }
    }
    sqlx::raw_sql(state.preferences)
        .execute(&svc.db)
        .await
        .unwrap();
    (svc, user, manga)
}

#[tokio::test]
async fn every_surface_goes_on_with_the_same_chapter() {
    for state in states() {
        let what = state.what;
        let (svc, user, manga) = seed(&state).await;

        let next = svc.get_continue_reading_chapter(user, manga).await.unwrap();
        let mut found = None;
        if let Some(next) = &next {
            let (group, downloaded): (String, bool) =
                sqlx::query_as("SELECT scanlator, download_status = 2 FROM chapters WHERE id = ?")
                    .bind(next.chapter_id)
                    .fetch_one(&svc.db)
                    .await
                    .unwrap();
            assert_eq!(next.downloaded, downloaded, "{what}: on disk");
            found = Some((next.chapter_number, group, next.last_page, next.started));
        }
        let expected = state
            .expected
            .map(|(number, group, page, started)| (number, group.to_string(), page, started));
        assert_eq!(found, expected, "{what}: series page");

        let started = next.filter(|n| n.started);
        let shelf = svc.get_continue_reading_shelf(user, 12).await.unwrap();
        let on_shelf: Vec<_> = shelf
            .iter()
            .map(|i| (i.chapter_id.0, i.last_page))
            .collect();
        let wanted: Vec<_> = started
            .iter()
            .map(|n| (n.chapter_id, n.last_page))
            .collect();
        assert_eq!(on_shelf, wanted, "{what}: shelf");

        let (cards, _, _) = svc
            .get_library_filtered(user, &LibraryFilter::default())
            .await
            .unwrap();
        assert_eq!(cards[0].resume, started, "{what}: library card");
    }
}

#[tokio::test]
async fn finishing_a_chapter_moves_the_library_card_on() {
    let state = &states()[1];
    let (svc, user, _) = seed(state).await;
    let filter = LibraryFilter::default();
    let card = |cards: Vec<kani_app::models::LibraryManga>| {
        cards[0].resume.as_ref().map(|r| r.chapter_number)
    };
    let (before, _, _) = svc.get_library_filtered(user, &filter).await.unwrap();
    let next = before[0].resume.as_ref().unwrap().chapter_id;
    assert_eq!(card(before), Some(18.0));

    svc.set_chapter_read_status(user, vec![ChapterId(next)], true)
        .await
        .unwrap();
    let (after, _, _) = svc.get_library_filtered(user, &filter).await.unwrap();
    assert_eq!(card(after), Some(24.0));
}

#[tokio::test]
async fn the_shelf_stops_at_its_limit_and_starts_with_the_latest() {
    let svc = test_service().await;
    let user = insert_user(&svc.db, "reader").await;
    let source = insert_source(&svc.db, "src").await;
    for (name, day) in [("Old", 1), ("Newest", 3), ("Newer", 2)] {
        let manga = insert_manga(&svc.db, source, name, name).await;
        let chapter = common::insert_chapter(&svc.db, manga, name, 1.0).await;
        sqlx::query(
            "INSERT INTO user_chapter_tracking \
             (user_id, chapter_id, is_read, last_page_read, last_read_at) VALUES (?, ?, 0, 2, ?)",
        )
        .bind(user)
        .bind(chapter)
        .bind(format!("2026-05-0{day} 08:00:00"))
        .execute(&svc.db)
        .await
        .unwrap();
    }
    let shelf = svc.get_continue_reading_shelf(user, 2).await.unwrap();
    let names: Vec<_> = shelf.iter().map(|i| i.manga_name.as_str()).collect();
    assert_eq!(names, ["Newest", "Newer"]);
}

#[tokio::test]
async fn the_reader_goes_on_by_the_same_rule_for_groups() {
    let allowed = |mode: &'static str, preference: &'static str| State {
        what: mode,
        chapters: vec![
            chapter(1.0).by("Good"),
            chapter(2.0).by("Other"),
            chapter(3.0).by("Good"),
            chapter(3.0).by("Good").not_downloaded(),
        ],
        preferences: preference,
        expected: None,
    };
    for state in [
        allowed(
            "allowed for the whole library",
            "UPDATE manga SET scanlator_mode = 'whitelist'; \
             INSERT INTO scanlator_preferences (manga_id, scanlator) VALUES (NULL, 'Good');",
        ),
        allowed(
            "blocked for the whole library",
            "INSERT INTO scanlator_preferences (manga_id, scanlator, blocked) \
             VALUES (NULL, 'Other', 1);",
        ),
    ] {
        let (svc, user, manga) = seed(&state).await;
        let ids: Vec<ChapterId> =
            sqlx::query_scalar("SELECT id FROM chapters WHERE manga_id = ? ORDER BY id")
                .bind(manga)
                .fetch_all(&svc.db)
                .await
                .unwrap();
        let library = svc.settings.read().await.library_path.clone();
        std::fs::create_dir_all(library.join(format!("Series - {manga}"))).unwrap();
        for id in [ids[0], ids[2]] {
            let path = svc.chapter_cbz_path(id).await.unwrap().path;
            let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
            zip.start_file("0001.png", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.finish().unwrap();
        }
        let first = svc.get_chapter_page_manifest(ids[0], user).await.unwrap();
        assert_eq!(first.next_chapter_id, Some(ids[2]), "{}", state.what);
        let last = svc.get_chapter_page_manifest(ids[2], user).await.unwrap();
        assert_eq!(last.prev_chapter_id, Some(ids[0]), "{}", state.what);
    }
}
