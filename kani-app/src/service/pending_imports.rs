use crate::error::{Result, ServiceError};
use crate::ids::{MangaId, UserId};
use crate::models::{OrphanedManga, PendingImportRow};
use crate::service::AppService;
use crate::service::backup::{BackupChapterProgress, BackupManga, BackupMangaTracking};
use crate::service::library::scan::ChapterFetch;

impl AppService {
    pub async fn list_pending_imports(&self, user_id: UserId) -> Result<Vec<PendingImportRow>> {
        let rows = sqlx::query_as!(
            PendingImportRow,
            r#"SELECT pi.id, pi.origin, pi.title, pi.source_hint AS "source_hint?: crate::ids::SourceId", pi.source_manga_id,
                      pi.description, pi.cover_url, pi.authors, pi.tags, pi.status,
                      pi.tracking, pi.chapter_progress, m.id AS "possible_duplicate_of?",
                      m.name AS possible_duplicate_title,
                      pi.duplicate_similarity,
                      strftime('%Y-%m-%dT%H:%M:%SZ', pi.created_at) AS created_at
               FROM pending_imports pi
               LEFT JOIN series m ON m.id = pi.possible_duplicate_of AND m.deleted_at IS NULL
               WHERE pi.user_id = ? AND pi.resolved = FALSE
               ORDER BY pi.created_at DESC"#,
            user_id
        )
        .fetch_all(&self.db_read)
        .await?;
        Ok(rows)
    }

    pub async fn delete_pending_import(&self, user_id: UserId, id: i64) -> Result<()> {
        let affected = sqlx::query!(
            "DELETE FROM pending_imports WHERE id = ? AND user_id = ?",
            id,
            user_id
        )
        .execute(&self.db)
        .await?
        .rows_affected();

        if affected == 0 {
            return Err(ServiceError::NotFound("Pending import not found".into()));
        }
        Ok(())
    }

    /// Resolve a pending import: the user has found the manga on `source_id`
    /// with the given `source_manga_id`. Inserts the manga and applies stored
    /// tracking. Returns the new manga's DB id.
    pub async fn resolve_pending_import(
        &self,
        user_id: UserId,
        id: i64,
        source_id: i64,
        source_manga_id: &str,
    ) -> Result<MangaId> {
        let row = sqlx::query!(
            "SELECT entry, tracking, chapter_progress FROM pending_imports \
             WHERE id = ? AND user_id = ? AND resolved = FALSE",
            id,
            user_id
        )
        .fetch_optional(&self.db_read)
        .await?
        .ok_or_else(|| ServiceError::NotFound("Pending import not found".into()))?;

        let source_exists = sqlx::query_scalar!(
            "SELECT id FROM sources WHERE id = ? AND deleted_at IS NULL",
            source_id
        )
        .fetch_optional(&self.db_read)
        .await?
        .is_some();

        if !source_exists {
            return Err(ServiceError::NotFound("Source not found".into()));
        }

        let manga_id = self
            .add_to_library(source_id, source_manga_id, true, ChapterFetch::All)
            .await?;

        self.set_manga_followed(user_id, manga_id, true).await?;

        let tracking = row
            .tracking
            .and_then(|json| serde_json::from_str::<BackupMangaTracking>(&json).ok());
        if let Some(tracking) = &tracking {
            self.restore_tracking(manga_id, user_id, tracking).await?;
        }
        if let Some(entry) = row
            .entry
            .and_then(|json| serde_json::from_str::<BackupManga>(&json).ok())
        {
            if let Some(edits) = &entry.edits {
                self.restore_edits(manga_id, edits).await?;
            }
            self.restore_series_note(manga_id, user_id, &entry).await?;
            self.restore_chapter_notes(manga_id, user_id, &entry)
                .await?;
        }
        let progress: Vec<BackupChapterProgress> = row
            .chapter_progress
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        for p in progress {
            self.apply_one_progress(
                manga_id,
                user_id,
                &p.source_chapter_id,
                p.chapter_number,
                p.is_read,
                p.last_page_read,
            )
            .await?;
        }

        sqlx::query!(
            "UPDATE pending_imports SET resolved = TRUE WHERE id = ?",
            id
        )
        .execute(&self.db)
        .await?;

        Ok(manga_id)
    }

    pub async fn list_orphaned_manga(&self) -> Result<Vec<OrphanedManga>> {
        let rows = sqlx::query_as!(
            OrphanedManga,
            r#"SELECT m.id, m.name AS "name!: String", m.cover_url, m.local_cover_path,
                      COALESCE(s.name, 'Unknown') AS "source_name!: String"
               FROM series m
               LEFT JOIN sources s ON s.id = m.source_id
               WHERE m.id IN (SELECT id FROM orphaned_manga) AND m.deleted_at IS NULL
               ORDER BY m.name"#
        )
        .fetch_all(&self.db_read)
        .await?;
        Ok(rows)
    }
}
