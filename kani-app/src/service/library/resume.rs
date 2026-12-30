use std::collections::HashMap;

use super::super::*;
use crate::ids::{MangaId, UserId};
use kani_shared::types::ContinueReadingChapter;

impl AppService {
    pub async fn get_continue_reading_chapter(
        &self,
        user_id: UserId,
        manga_id: MangaId,
    ) -> Result<Option<ContinueReadingChapter>> {
        let mut points = self.resume_points(user_id, &[manga_id]).await?;
        Ok(points.remove(&manga_id))
    }

    /// Where `user_id` goes on in each series: the chapter they were last part of
    /// the way through, or the first unread one after the chapter they last
    /// finished. A series with nothing left to read is absent.
    pub(crate) async fn resume_points(
        &self,
        user_id: UserId,
        manga_ids: &[MangaId],
    ) -> Result<HashMap<MangaId, ContinueReadingChapter>> {
        let ids = serde_json::to_string(manga_ids).unwrap_or_default();
        let rows = sqlx::query!(
            r#"
            WITH history AS (
                SELECT c.manga_id, c.chapter_number, t.is_read, t.last_read_at
                FROM json_each(?2) wanted
                CROSS JOIN chapters c ON c.manga_id = wanted.value
                CROSS JOIN user_chapter_tracking t ON t.chapter_id = c.id AND t.user_id = ?1
                WHERE t.is_read OR t.last_page_read > 0
            ),
            latest AS (
                SELECT manga_id, chapter_number,
                       ROW_NUMBER() OVER (
                           PARTITION BY manga_id ORDER BY last_read_at DESC, chapter_number DESC
                       ) AS position
                FROM history
            ),
            unread AS (
                SELECT c.id, c.manga_id, c.chapter_number, c.page_count, c.scanlator_priority,
                       c.download_status = 2 AS downloaded,
                       COALESCE(t.last_page_read, 0) AS last_page, t.last_read_at,
                       latest.manga_id IS NOT NULL AS started,
                       CASE WHEN c.chapter_number = latest.chapter_number THEN 0
                            WHEN c.chapter_number > latest.chapter_number THEN 1
                            WHEN t.last_page_read > 0 THEN 2
                            ELSE 3 END AS choice
                FROM json_each(?2) wanted
                CROSS JOIN allowed_chapters c ON c.manga_id = wanted.value
                LEFT JOIN user_chapter_tracking t ON t.chapter_id = c.id AND t.user_id = ?1
                LEFT JOIN latest ON latest.manga_id = c.manga_id AND latest.position = 1
                WHERE NOT EXISTS (
                    SELECT 1 FROM history read
                    WHERE read.manga_id = c.manga_id AND read.chapter_number = c.chapter_number
                      AND read.is_read
                )
            ),
            ranked AS (
                SELECT *, ROW_NUMBER() OVER (
                    PARTITION BY manga_id
                    ORDER BY choice,
                             CASE WHEN choice = 2 THEN last_read_at END DESC,
                             chapter_number,
                             last_page > 0 DESC, last_read_at DESC,
                             downloaded DESC, scanlator_priority DESC, id
                ) AS position
                FROM unread
            )
            SELECT id AS "id!: i64", manga_id AS "manga_id!: i64",
                   chapter_number AS "chapter_number!: f64", last_page AS "last_page!: i64",
                   COALESCE(page_count, 0) AS "page_count!: i64",
                   downloaded AS "downloaded!: bool", started AS "started!: bool"
            FROM ranked WHERE position = 1
            "#,
            user_id,
            ids
        )
        .fetch_all(&self.db_read)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let chapter = ContinueReadingChapter {
                    chapter_id: r.id,
                    chapter_number: r.chapter_number,
                    last_page: r.last_page,
                    page_count: r.page_count,
                    downloaded: r.downloaded,
                    started: r.started,
                };
                (MangaId(r.manga_id), chapter)
            })
            .collect())
    }
}
