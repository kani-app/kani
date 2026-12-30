use std::path::{Path, PathBuf};

use kani_core::downloader::{Replaces, move_file, set_aside};
use kani_core::utilities::{relative_within_root, sanitize_filename};
use kani_shared::types::DownloadStatus;

use super::quality::{UpgradeDescriptor, UpgradeKind, remap_progress};
use crate::error::{Result, ServiceError};
use crate::ids::{ChapterId, MangaId, UserId};
use crate::service::{AppService, chapter_name};

const REPLACED_DIR: &str = ".replaced";

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Replacement {
    pub held: ChapterId,
    pub offered_pages: Option<i64>,
}

pub fn series_dir(manga_id: i64, manga_name: &str) -> String {
    format!("{} - {manga_id}", sanitize_filename(manga_name))
}

impl AppService {
    pub async fn apply_upgrade(
        &self,
        held: ChapterId,
        candidate: Option<ChapterId>,
        user_id: Option<UserId>,
    ) -> Result<uuid::Uuid> {
        let stored = sqlx::query_scalar!(
            "SELECT upgrade_available FROM chapters WHERE id = ? AND download_status = ?",
            held,
            DownloadStatus::Complete
        )
        .fetch_optional(&self.db_read)
        .await?
        .flatten();
        let offered = stored
            .and_then(|json| serde_json::from_str::<UpgradeDescriptor>(&json).ok())
            .unwrap_or_default()
            .candidates
            .into_iter()
            .find(|c| {
                c.kind != UpgradeKind::SourceDowngraded
                    && candidate.is_none_or(|id| c.candidate_chapter_id == Some(id.0))
            })
            .ok_or_else(|| {
                ServiceError::NotFound(format!("No upgrade is available for chapter {held}"))
            })?;
        let target = offered.candidate_chapter_id.map_or(held, ChapterId);

        self.refuse_while_downloading(&[held, target]).await?;
        if target != held {
            sqlx::query!(
                "UPDATE chapters SET download_status = ? WHERE id = ? AND download_status = ?",
                DownloadStatus::InProgress,
                target,
                DownloadStatus::Pending
            )
            .execute(&self.db)
            .await?;
        }

        self.audit(
            user_id,
            "chapter.upgrade.apply",
            Some("chapter"),
            Some(serde_json::json!({ "chapter_id": held.0, "replaced_by": target.0 })),
        )
        .await;

        self.enqueue_claimed_chapter(
            target,
            Some(Replacement {
                held,
                offered_pages: offered.candidate_page_count,
            }),
        )
        .await
    }

    pub async fn put_back_replaced(
        &self,
        chapter_id: ChapterId,
        user_id: Option<UserId>,
    ) -> Result<ChapterId> {
        let _library_files = self.library_files.read().await;
        let kept = sqlx::query!(
            r#"SELECT chapter_id AS "held: ChapterId", replaced_by AS "current: ChapterId", file_path
               FROM replaced_chapters WHERE chapter_id = ?1 OR replaced_by = ?1
               ORDER BY replaced_at DESC LIMIT 1"#,
            chapter_id
        )
        .fetch_optional(&self.db)
        .await?
        .ok_or_else(|| {
            ServiceError::NotFound(format!("No earlier copy of chapter {chapter_id} is kept"))
        })?;
        let (held, current) = (kept.held, kept.current);
        self.refuse_while_downloading(&[held, current]).await?;

        let library_path = self.settings.read().await.library_path.clone();
        let kept_file = library_path.join(&kept.file_path);
        if !kept_file.exists() {
            sqlx::query!("DELETE FROM replaced_chapters WHERE chapter_id = ?", held)
                .execute(&self.db)
                .await?;
            return Err(ServiceError::NotFound(
                "The earlier copy was removed when the trash was emptied".into(),
            ));
        }

        let dest = self.chapter_file_path(held, Some(current)).await?;
        let replaces = self.replaces(current, 0).await?;
        let swapped = replaces.as_ref().filter(|r| r.held.exists());
        if let Some(r) = swapped {
            set_aside(&r.held, &r.set_aside_to).await?;
        }
        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        if let Err(e) = move_file(&kept_file, &dest).await {
            if let Some(r) = swapped {
                move_file(&r.set_aside_to, &r.held).await?;
            }
            return Err(e.into());
        }

        sqlx::query!("DELETE FROM replaced_chapters WHERE chapter_id = ?", held)
            .execute(&self.db)
            .await?;
        let declined = sqlx::query!(
            "SELECT source_chapter_id, scanlator FROM chapters WHERE id = ?",
            current
        )
        .fetch_one(&self.db)
        .await?;
        match swapped {
            Some(r) => {
                self.finish_replacement(current, held, &r.set_aside_to)
                    .await?
            }
            None => self.carry_reading_position(current, held).await?,
        }
        self.mark_downloaded(held, &dest).await?;
        self.record_chapter_manifest(held, dest).await;
        self.store_descriptor(
            held,
            &UpgradeDescriptor {
                candidates: Vec::new(),
                dismissed: vec![(declined.source_chapter_id, declined.scanlator)],
            },
        )
        .await?;

        self.audit(
            user_id,
            "chapter.upgrade.undo",
            Some("chapter"),
            Some(serde_json::json!({ "chapter_id": held.0, "instead_of": current.0 })),
        )
        .await;
        Ok(held)
    }

    pub(crate) async fn replace_with_downloaded(
        &self,
        held: ChapterId,
        by: ChapterId,
    ) -> Result<()> {
        if let Some(r) = self.replaces(held, 0).await?
            && r.held.exists()
        {
            set_aside(&r.held, &r.set_aside_to).await?;
            self.finish_replacement(held, by, &r.set_aside_to).await?;
        }
        Ok(())
    }

    pub(crate) async fn finish_replacement(
        &self,
        held: ChapterId,
        by: ChapterId,
        kept_file: &Path,
    ) -> Result<()> {
        let library_path = self.settings.read().await.library_path.clone();
        if held == by {
            sqlx::query!(
                "UPDATE chapters SET upgrade_available = NULL WHERE id = ?",
                held
            )
            .execute(&self.db)
            .await?;
        } else {
            sqlx::query!(
                "UPDATE chapters SET download_status = ?, file_path = NULL, content_hash = NULL, \
                 manifest_json = NULL, file_verified_at = NULL, upgrade_available = NULL, \
                 delete_status = NULL WHERE id = ?",
                DownloadStatus::Pending,
                held
            )
            .execute(&self.db)
            .await?;
            self.carry_reading_position(held, by).await?;
        }
        let Some(file_path) = relative_within_root(&library_path, kept_file) else {
            return Ok(());
        };
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        sqlx::query!(
            "INSERT OR REPLACE INTO replaced_chapters (chapter_id, replaced_by, file_path, replaced_at) \
             VALUES (?, ?, ?, ?)",
            held,
            by,
            file_path,
            now
        )
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub(crate) async fn mark_downloaded(&self, chapter_id: ChapterId, file: &Path) -> Result<()> {
        let library_path = self.settings.read().await.library_path.clone();
        let file_path = relative_within_root(&library_path, file);
        let now = time::OffsetDateTime::now_utc();
        sqlx::query!(
            "UPDATE chapters SET download_status = ?, resume_offset = 0, download_error = NULL, \
             delete_status = NULL, downloaded_at = ?, file_path = ?, content_hash = NULL, \
             manifest_json = NULL, file_verified_at = NULL WHERE id = ?",
            DownloadStatus::Complete,
            now,
            file_path,
            chapter_id,
        )
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub(crate) async fn replaces(
        &self,
        held: ChapterId,
        offered_pages: usize,
    ) -> Result<Option<Replaces>> {
        let Ok(info) = self.chapter_cbz_path(held).await else {
            return Ok(None);
        };
        let library_path = self.settings.read().await.library_path.clone();
        Ok(Some(Replaces {
            held: info.path,
            set_aside_to: library_path
                .join(REPLACED_DIR)
                .join(format!("{held}-{}.cbz", uuid::Uuid::new_v4().simple())),
            offered_pages,
        }))
    }

    pub(crate) async fn chapter_file_path(
        &self,
        chapter_id: ChapterId,
        leaving: Option<ChapterId>,
    ) -> Result<PathBuf> {
        let library_path = self.settings.read().await.library_path.clone();
        let row = sqlx::query!(
            "SELECT c.volume, c.chapter_number, c.name, c.scanlator, c.manga_id, m.name AS manga_name \
             FROM chapters c JOIN manga m ON m.id = c.manga_id WHERE c.id = ?",
            chapter_id
        )
        .fetch_optional(&self.db_read)
        .await?
        .ok_or_else(|| ServiceError::NotFound(format!("Chapter {chapter_id} not found")))?;
        let dir = series_dir(row.manga_id, &row.manga_name);
        let title = chapter_name(row.volume, row.chapter_number, row.name);

        let taken = self
            .taken_file_paths(
                MangaId(row.manga_id),
                &dir,
                row.chapter_number,
                chapter_id,
                leaving,
            )
            .await?;
        let named = |stem: String| format!("{dir}/{}.cbz", sanitize_filename(&stem));
        let rel = [
            Some(title.clone()),
            row.scanlator.map(|group| format!("{title} [{group}]")),
        ]
        .into_iter()
        .flatten()
        .map(named)
        .find(|rel| !taken.contains(rel))
        .unwrap_or_else(|| named(format!("{title} ({chapter_id})")));
        Ok(library_path.join(rel))
    }

    async fn taken_file_paths(
        &self,
        manga_id: MangaId,
        dir: &str,
        chapter_number: f64,
        chapter_id: ChapterId,
        leaving: Option<ChapterId>,
    ) -> Result<Vec<String>> {
        let others = sqlx::query!(
            "SELECT volume, chapter_number, name, file_path FROM chapters \
             WHERE manga_id = ?1 AND id != ?2 AND id IS NOT ?3 \
               AND ((download_status = 2 AND (file_path IS NOT NULL OR chapter_number = ?4)) \
                 OR (download_status = 1 AND chapter_number = ?4 AND id < ?2))",
            manga_id,
            chapter_id,
            leaving,
            chapter_number
        )
        .fetch_all(&self.db)
        .await?;
        Ok(others
            .into_iter()
            .map(|r| {
                r.file_path.unwrap_or_else(|| {
                    let title = chapter_name(r.volume, r.chapter_number, r.name);
                    format!("{dir}/{}.cbz", sanitize_filename(&title))
                })
            })
            .collect())
    }

    pub(crate) async fn discard_partial_download(&self, chapter_id: ChapterId) -> Result<()> {
        let staging = self
            .chapter_file_path(chapter_id, None)
            .await?
            .with_file_name(format!(".tmp_staging_{chapter_id}"));
        match tokio::fs::remove_dir_all(staging).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    async fn refuse_while_downloading(&self, chapter_ids: &[ChapterId]) -> Result<()> {
        let ids = serde_json::to_string(chapter_ids)
            .map_err(|e| ServiceError::Internal(e.to_string()))?;
        let busy = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                 SELECT 1 FROM jobs j JOIN json_each(?1) asked
                 WHERE j.job_type = 'chapter_download'
                   AND j.status IN ('pending', 'running', 'paused')
                   AND asked.value IN (json_extract(j.params_json, '$.chapter_id'),
                                       json_extract(j.params_json, '$.replacement.held'))
                 UNION ALL
                 SELECT 1 FROM chapters
                 WHERE id IN (SELECT value FROM json_each(?1)) AND download_status = 1
               ) AS "busy!: bool""#,
            ids
        )
        .fetch_one(&self.db)
        .await?;
        if busy {
            return Err(ServiceError::Conflict(
                "This chapter is already being downloaded.".into(),
            ));
        }
        Ok(())
    }

    async fn carry_reading_position(&self, from: ChapterId, to: ChapterId) -> Result<()> {
        if from == to {
            return Ok(());
        }
        let pages = sqlx::query!(
            r#"SELECT (SELECT page_count FROM chapters WHERE id = ?) AS "from: i64",
                      (SELECT page_count FROM chapters WHERE id = ?) AS "to: i64""#,
            from,
            to
        )
        .fetch_one(&self.db)
        .await?;
        let positions = sqlx::query!(
            "SELECT user_id, is_read, last_page_read, last_read_at FROM user_chapter_tracking \
             WHERE chapter_id = ? AND (is_read OR last_page_read > 0)",
            from
        )
        .fetch_all(&self.db)
        .await?;
        for position in positions {
            let page = match (pages.from, pages.to) {
                (Some(old), Some(new)) => remap_progress(position.last_page_read, old, new),
                _ => position.last_page_read,
            };
            sqlx::query!(
                "INSERT INTO user_chapter_tracking \
                   (user_id, chapter_id, is_read, last_page_read, last_read_at) \
                 VALUES (?, ?, ?, ?, ?) \
                 ON CONFLICT(user_id, chapter_id) DO UPDATE SET \
                   is_read = MAX(is_read, excluded.is_read), \
                   last_page_read = CASE \
                     WHEN COALESCE(excluded.last_read_at, '') >= COALESCE(last_read_at, '') \
                     THEN excluded.last_page_read ELSE last_page_read END, \
                   last_read_at = NULLIF(MAX(COALESCE(excluded.last_read_at, ''), \
                                             COALESCE(last_read_at, '')), '')",
                position.user_id,
                to,
                position.is_read,
                page,
                position.last_read_at
            )
            .execute(&self.db)
            .await?;
        }
        Ok(())
    }

    pub async fn purge_replaced(&self, retention_days: i64) -> Result<u64> {
        let library_path = self.settings.read().await.library_path.clone();
        let cutoff =
            time::OffsetDateTime::now_utc().unix_timestamp() - retention_days.max(0) * 86_400;

        let Ok(mut entries) = tokio::fs::read_dir(library_path.join(REPLACED_DIR)).await else {
            return Ok(0);
        };
        let mut removed = 0u64;
        while let Ok(Some(entry)) = entries.next_entry().await {
            let Ok(meta) = entry.metadata().await else {
                continue;
            };
            let set_aside_at = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            if set_aside_at <= cutoff && tokio::fs::remove_file(entry.path()).await.is_ok() {
                removed += 1;
                let rel = format!("{REPLACED_DIR}/{}", entry.file_name().to_string_lossy());
                sqlx::query!("DELETE FROM replaced_chapters WHERE file_path = ?", rel)
                    .execute(&self.db)
                    .await?;
            }
        }
        Ok(removed)
    }
}
