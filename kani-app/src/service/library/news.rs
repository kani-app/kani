use super::super::*;
use crate::ids::UserId;
use kani_shared::types::RecentUpdateItem;

const PAGE: i64 = 50;

#[derive(Debug, serde::Serialize)]
pub struct Attention {
    pub new_chapters: i64,
    pub upgrades: i64,
    pub failed_downloads: i64,
    pub unchecked_series: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateState {
    New,
    Read,
    Dismissed,
    Earlier,
}

#[derive(Debug, serde::Serialize)]
pub struct UpdatedChapter {
    #[serde(skip)]
    pub manga_id: i64,
    pub id: i64,
    pub number: f64,
    pub title: Option<String>,
    pub volume: Option<i64>,
    pub download_status: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_error: Option<sqlx::types::Json<serde_json::Value>>,
    pub is_read: bool,
    #[serde(skip)]
    pub is_new: bool,
    #[serde(skip)]
    pub is_dismissed: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct UpdatedSeries {
    pub manga_id: i64,
    pub name: String,
    pub cover_url: Option<String>,
    #[serde(skip)]
    pub local_cover_path: Option<String>,
    #[serde(skip)]
    pub cover_hash: Option<String>,
    #[serde(skip)]
    pub source_id: i64,
    #[serde(skip)]
    pub base_url: String,
    pub state: UpdateState,
    #[serde(with = "time::serde::rfc3339")]
    pub found_at: time::OffsetDateTime,
    pub chapters: Vec<UpdatedChapter>,
}

fn update_state(chapters: &[UpdatedChapter]) -> UpdateState {
    if chapters.iter().any(|c| c.is_new) {
        UpdateState::New
    } else if chapters.iter().all(|c| c.is_read) {
        UpdateState::Read
    } else if chapters.iter().any(|c| c.is_dismissed) {
        UpdateState::Dismissed
    } else {
        UpdateState::Earlier
    }
}

impl AppService {
    /// One page of released chapters, newest first, with whether more follow and the page count.
    pub async fn get_recent_updates(
        &self,
        user_id: UserId,
        page: i32,
        followed_only: bool,
    ) -> Result<(Vec<RecentUpdateItem>, bool, Option<u32>)> {
        let offset = i64::from(page - 1).max(0) * PAGE;
        let limit = PAGE + 1;
        let mut items = sqlx::query_as!(
            RecentUpdateItem,
            r#"SELECT m.id AS manga_id, m.source_id, m.name AS "manga_name!: String", m.cover_url,
                      m.local_cover_path, m.cover_hash, s.base_url, c.id AS chapter_id,
                      c.chapter_number, c.name AS chapter_name, c.discovered_at,
                      c.download_status = 2 AS "is_downloaded!: bool",
                      EXISTS (SELECT 1 FROM new_chapters n WHERE n.user_id = ?1 AND n.id = c.id)
                          AS "is_new!: bool"
               FROM released_chapters r
               JOIN chapters c ON c.id = r.id
               JOIN series m ON m.id = c.manga_id
               JOIN sources s ON s.id = m.source_id
               WHERE NOT ?2 OR m.id IN (SELECT manga_id FROM followed_series WHERE user_id = ?1)
               ORDER BY c.discovered_at DESC, c.chapter_number DESC LIMIT ?3 OFFSET ?4"#,
            user_id,
            followed_only,
            limit,
            offset
        )
        .fetch_all(&self.db_read)
        .await?;
        let has_next_page = items.len() as i64 > PAGE;
        items.truncate(PAGE as usize);

        let total = sqlx::query_scalar!(
            "SELECT COUNT(*) FROM released_chapters r \
             WHERE NOT ?2 OR r.manga_id IN (SELECT manga_id FROM followed_series WHERE user_id = ?1)",
            user_id,
            followed_only
        )
        .fetch_one(&self.db_read)
        .await?;
        let pages = u32::try_from((total + PAGE - 1) / PAGE).unwrap_or(u32::MAX);
        Ok((items, has_next_page, Some(pages)))
    }

    pub async fn updated_series(
        &self,
        user_id: UserId,
        page: i32,
        followed_only: bool,
    ) -> Result<(Vec<UpdatedSeries>, u32)> {
        let offset = i64::from(page - 1).max(0) * PAGE;
        let rows = sqlx::query!(
            r#"WITH mine AS MATERIALIZED (SELECT id FROM new_chapters WHERE user_id = ?1),
                    found AS (
                        SELECT r.manga_id, MAX(mine.id IS NOT NULL) AS is_new,
                               COALESCE(MAX(CASE WHEN mine.id IS NOT NULL THEN r.discovered_at END),
                                        MAX(r.discovered_at)) AS found_at
                        FROM released_chapters r LEFT JOIN mine ON mine.id = r.id
                        GROUP BY r.manga_id)
               SELECT m.id AS "id!: i64", m.source_id AS "source_id!: i64",
                      m.name AS "name!: String", m.cover_url, m.local_cover_path, m.cover_hash,
                      s.base_url, found.found_at AS "found_at!: time::OffsetDateTime"
               FROM found
               JOIN series m ON m.id = found.manga_id
               JOIN sources s ON s.id = m.source_id
               WHERE NOT ?2 OR m.id IN (SELECT manga_id FROM followed_series WHERE user_id = ?1)
               ORDER BY found.is_new DESC, found.found_at DESC, m.id LIMIT ?3 OFFSET ?4"#,
            user_id,
            followed_only,
            PAGE,
            offset
        )
        .fetch_all(&self.db_read)
        .await?;

        let ids = serde_json::json!(rows.iter().map(|r| r.id).collect::<Vec<_>>()).to_string();
        let mut chapters: HashMap<i64, Vec<UpdatedChapter>> = HashMap::new();
        for chapter in sqlx::query_as!(
            UpdatedChapter,
            r#"WITH mine AS MATERIALIZED (SELECT id FROM new_chapters WHERE user_id = ?1),
                    listed AS MATERIALIZED (
                        SELECT * FROM released_chapters
                        WHERE manga_id IN (SELECT value FROM json_each(?2))),
                    newest AS (
                        SELECT manga_id, MAX(discovered_at) AS at FROM listed GROUP BY manga_id)
               SELECT c.manga_id, c.id AS "id!: i64", c.chapter_number AS number, c.name AS title,
                      c.volume, c.download_status AS "download_status!: i64",
                      c.download_error AS "download_error: sqlx::types::Json<serde_json::Value>",
                      EXISTS (SELECT 1 FROM chapters version
                              JOIN user_chapter_tracking read ON read.chapter_id = version.id
                              WHERE version.manga_id = c.manga_id
                                AND version.chapter_number = c.chapter_number
                                AND read.user_id = ?1 AND read.is_read) AS "is_read!: bool",
                      mine.id IS NOT NULL AS "is_new!: bool",
                      COALESCE(t.last_seen_at >= listed.discovered_at, FALSE)
                          AS "is_dismissed!: bool"
               FROM listed
               JOIN newest ON newest.manga_id = listed.manga_id
               JOIN chapters c ON c.id = listed.id
               LEFT JOIN mine ON mine.id = listed.id
               LEFT JOIN user_manga_tracking t
                   ON t.user_id = ?1 AND t.manga_id = listed.manga_id
               WHERE mine.id IS NOT NULL
                  OR listed.discovered_at >= datetime(newest.at, '-1 hour')
               ORDER BY c.chapter_number"#,
            user_id,
            ids
        )
        .fetch_all(&self.db_read)
        .await?
        {
            chapters.entry(chapter.manga_id).or_default().push(chapter);
        }

        let series = rows
            .into_iter()
            .map(|r| {
                let mut chapters = chapters.remove(&r.id).unwrap_or_default();
                let state = update_state(&chapters);
                if state == UpdateState::New {
                    chapters.retain(|c| c.is_new);
                }
                UpdatedSeries {
                    manga_id: r.id,
                    name: r.name,
                    cover_url: r.cover_url,
                    local_cover_path: r.local_cover_path,
                    cover_hash: r.cover_hash,
                    source_id: r.source_id,
                    base_url: r.base_url,
                    state,
                    found_at: r.found_at,
                    chapters,
                }
            })
            .collect();

        let total = sqlx::query_scalar!(
            "SELECT COUNT(DISTINCT manga_id) FROM released_chapters \
             WHERE NOT ?2 OR manga_id IN (SELECT manga_id FROM followed_series WHERE user_id = ?1)",
            user_id,
            followed_only
        )
        .fetch_one(&self.db_read)
        .await?;
        let pages = u32::try_from((total + PAGE - 1) / PAGE).unwrap_or(u32::MAX);
        Ok((series, pages))
    }

    /// Marks every new chapter this person's Updates page counts as dealt with.
    pub async fn dismiss_updates(&self, user_id: UserId, followed_only: bool) -> Result<()> {
        sqlx::query!(
            "INSERT INTO user_manga_tracking (user_id, manga_id, last_seen_at) \
             SELECT DISTINCT ?1, manga_id, CURRENT_TIMESTAMP FROM new_chapters \
             WHERE user_id = ?1 AND (NOT ?2 OR manga_id IN ( \
                 SELECT manga_id FROM followed_series WHERE user_id = ?1)) \
             ON CONFLICT (user_id, manga_id) DO UPDATE SET last_seen_at = excluded.last_seen_at",
            user_id,
            followed_only
        )
        .execute(&self.db)
        .await?;
        self.cache.invalidate_library();
        Ok(())
    }

    pub async fn set_manga_followed(
        &self,
        user_id: UserId,
        manga_id: MangaId,
        followed: bool,
    ) -> Result<()> {
        sqlx::query!(
            "INSERT INTO user_manga_tracking (user_id, manga_id, followed) VALUES (?, ?, ?) \
             ON CONFLICT (user_id, manga_id) DO UPDATE SET followed = excluded.followed",
            user_id,
            manga_id,
            followed
        )
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub async fn is_followed(&self, user_id: UserId, manga_id: MangaId) -> Result<bool> {
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM followed_series WHERE user_id = ? AND manga_id = ?)
               AS "followed!: bool""#,
            user_id,
            manga_id
        )
        .fetch_one(&self.db_read)
        .await?)
    }

    pub async fn new_chapter_count(&self, user_id: UserId, manga_id: MangaId) -> Result<i64> {
        Ok(sqlx::query_scalar!(
            "SELECT COUNT(*) FROM new_chapters WHERE user_id = ? AND manga_id = ?",
            user_id,
            manga_id
        )
        .fetch_one(&self.db_read)
        .await?)
    }

    /// The counts the navigation and the bell show one person.
    pub async fn attention(&self, user_id: UserId) -> Result<Attention> {
        Ok(sqlx::query_as!(
            Attention,
            r#"SELECT
                 (SELECT COUNT(*) FROM new_chapters WHERE user_id = ?1 AND manga_id IN (
                     SELECT manga_id FROM followed_series WHERE user_id = ?1))
                   AS "new_chapters!: i64",
                 (SELECT COUNT(*) FROM chapters c JOIN manga m ON m.id = c.manga_id
                  WHERE c.upgrade_available IS NOT NULL AND m.deleted_at IS NULL)
                   AS "upgrades!: i64",
                 (SELECT COUNT(*) FROM chapters c JOIN manga m ON m.id = c.manga_id
                  WHERE c.download_error IS NOT NULL AND c.download_status = 0
                    AND m.deleted_at IS NULL)
                   AS "failed_downloads!: i64",
                 (SELECT COUNT(*) FROM series_checks k JOIN manga m ON m.id = k.manga_id
                  WHERE k.outcome IN ('failed', 'skipped') AND m.deleted_at IS NULL)
                   AS "unchecked_series!: i64""#,
            user_id
        )
        .fetch_one(&self.db_read)
        .await?)
    }
}
