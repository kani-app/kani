use super::super::*;
use crate::ids::{MangaId, UserId};

impl AppService {
    /// Returns the continue-reading shelf: manga the user has started that still have
    /// unread chapters, ordered by most-recently-read first.
    pub async fn get_continue_reading_shelf(
        &self,
        user_id: UserId,
        limit: i64,
    ) -> Result<Vec<crate::models::ContinueReadingItem>> {
        let started = sqlx::query!(
            r#"
            SELECT m.id AS "id!: MangaId", m.source_id, m.name AS "name!: String", m.cover_url,
                   m.local_cover_path, m.cover_hash, s.base_url
            FROM (
                SELECT c.manga_id, MAX(t.last_read_at) AS read_at
                FROM user_chapter_tracking t JOIN chapters c ON c.id = t.chapter_id
                WHERE t.user_id = ? AND (t.is_read OR t.last_page_read > 0)
                GROUP BY c.manga_id
            ) history
            JOIN series m ON m.id = history.manga_id
            JOIN sources s ON s.id = m.source_id
            WHERE m.deleted_at IS NULL
            ORDER BY history.read_at DESC, m.id
            "#,
            user_id
        )
        .fetch_all(&self.db_read)
        .await?;

        let ids: Vec<MangaId> = started.iter().map(|m| m.id).collect();
        let mut points = self.resume_points(user_id, &ids).await?;
        Ok(started
            .into_iter()
            .filter_map(|m| {
                let next = points.remove(&m.id)?;
                Some(crate::models::ContinueReadingItem {
                    manga_id: m.id,
                    source_id: m.source_id,
                    manga_name: m.name,
                    cover_url: m.cover_url,
                    local_cover_path: m.local_cover_path,
                    cover_hash: m.cover_hash,
                    base_url: m.base_url,
                    chapter_id: crate::ids::ChapterId(next.chapter_id),
                    chapter_number: next.chapter_number,
                    last_page: next.last_page,
                    page_count: next.page_count,
                    downloaded: next.downloaded,
                })
            })
            .take(usize::try_from(limit).unwrap_or(0))
            .collect())
    }
}
