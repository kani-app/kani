use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::error::{Result, ServiceError};
use crate::ids::{MangaId, UserId};
use crate::service::AppService;
use crate::service::replacement::series_dir;

struct TrashedSeries {
    id: i64,
    name: String,
    title: String,
    local_cover_path: Option<String>,
}

pub(in crate::service) async fn move_to_trash(
    tx: &mut sqlx::SqliteConnection,
    id: i64,
) -> Result<String> {
    let now = time::OffsetDateTime::now_utc();
    sqlx::query_scalar!(
        r#"UPDATE manga SET deleted_at = ? WHERE id = ? AND deleted_at IS NULL
           RETURNING COALESCE(local_name, name) AS "title!: String""#,
        now,
        id
    )
    .fetch_optional(tx)
    .await?
    .ok_or_else(|| ServiceError::NotFound(format!("Manga {id} not found")))
}

fn absent_is_fine(result: std::io::Result<()>) -> Result<()> {
    match result {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(ServiceError::Io(e)),
        _ => Ok(()),
    }
}

async fn remove_library_file(library_path: &Path, rel: &str) -> Result<()> {
    let path = library_path.join(rel);
    if tokio::fs::symlink_metadata(&path).await.is_err() {
        return Ok(());
    }
    match kani_core::utilities::assert_within_root(library_path, &path) {
        Ok(path) => absent_is_fine(tokio::fs::remove_file(path).await),
        Err(e) => {
            tracing::warn!("Not removing {path:?}: {e}");
            Ok(())
        }
    }
}

impl AppService {
    pub async fn trash_manga(&self, id: MangaId, user_id: UserId) -> Result<()> {
        let mut tx = self.db.begin().await?;
        let title = move_to_trash(&mut tx, id.0).await?;
        tx.commit().await?;
        self.invalidate_library();
        self.audit(Some(user_id), "manga.trash", Some(&title), None)
            .await;
        Ok(())
    }

    pub async fn untrash_manga(&self, id: MangaId, user_id: UserId) -> Result<()> {
        let title = sqlx::query_scalar!(
            r#"UPDATE manga SET deleted_at = NULL WHERE id = ? AND deleted_at IS NOT NULL
               RETURNING COALESCE(local_name, name) AS "title!: String""#,
            id
        )
        .fetch_optional(&self.db)
        .await?
        .ok_or_else(|| ServiceError::NotFound(format!("Manga {id} not found in trash")))?;
        self.invalidate_library();
        self.audit(Some(user_id), "manga.untrash", Some(&title), None)
            .await;
        Ok(())
    }

    pub async fn list_trash(&self) -> Result<Vec<crate::models::Manga>> {
        sqlx::query_as!(
            crate::models::Manga,
            r#"SELECT *, id IN (SELECT id FROM orphaned_manga) AS "is_orphaned!: bool" FROM manga WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC"#
        )
        .fetch_all(&self.db_read)
        .await
        .map_err(Into::into)
    }

    /// Deletes a series that is in the trash, together with its files.
    pub async fn delete_manga(&self, id: MangaId, user_id: UserId) -> Result<()> {
        let series = sqlx::query_as!(
            TrashedSeries,
            r#"SELECT id, name, COALESCE(local_name, name) AS "title!: String", local_cover_path
               FROM manga WHERE id = ? AND deleted_at IS NOT NULL"#,
            id
        )
        .fetch_optional(&self.db_read)
        .await?
        .ok_or_else(|| ServiceError::NotFound(format!("Manga {id} not found in trash")))?;
        self.purge_series(vec![series], Some(user_id)).await?;
        Ok(())
    }

    pub async fn purge_all_trash(&self, user_id: UserId) -> Result<u64> {
        let trashed = self.trashed_before(time::OffsetDateTime::now_utc()).await?;
        self.purge_series(trashed, Some(user_id)).await
    }

    pub(crate) async fn purge_expired_trash(&self, days: u32) -> Result<u64> {
        let cutoff = time::OffsetDateTime::now_utc() - time::Duration::days(i64::from(days));
        let trashed = self.trashed_before(cutoff).await?;
        self.purge_series(trashed, None).await
    }

    async fn trashed_before(&self, cutoff: time::OffsetDateTime) -> Result<Vec<TrashedSeries>> {
        sqlx::query_as!(
            TrashedSeries,
            r#"SELECT id, name, COALESCE(local_name, name) AS "title!: String", local_cover_path
               FROM manga WHERE deleted_at <= ?"#,
            cutoff
        )
        .fetch_all(&self.db_read)
        .await
        .map_err(Into::into)
    }

    async fn purge_series(
        &self,
        series: Vec<TrashedSeries>,
        user_id: Option<UserId>,
    ) -> Result<u64> {
        let _library_files = self.library_files.read().await;
        let library_path = self.settings.read().await.library_path.clone();
        let mut purged = 0;
        let mut failure = None;
        for one in series {
            match self.purge_one(&library_path, &one, user_id).await {
                Ok(()) => purged += 1,
                Err(e) => {
                    tracing::warn!("Could not delete {:?} from the trash: {e}", one.title);
                    failure.get_or_insert(e);
                }
            }
        }
        self.invalidate_library();
        failure.map_or(Ok(purged), Err)
    }

    async fn purge_one(
        &self,
        library_path: &Path,
        series: &TrashedSeries,
        user_id: Option<UserId>,
    ) -> Result<()> {
        let files = sqlx::query_scalar!(
            r#"SELECT file_path AS "path!: String" FROM chapters
               WHERE manga_id = ?1 AND file_path != ''
               UNION
               SELECT r.file_path FROM replaced_chapters r
               JOIN chapters c ON c.id = r.chapter_id WHERE c.manga_id = ?1"#,
            series.id
        )
        .fetch_all(&self.db_read)
        .await?;

        let suffix = format!(" - {}", series.id);
        let mut folders = BTreeSet::from([PathBuf::from(series_dir(series.id, &series.name))]);
        for rel in &files {
            remove_library_file(library_path, rel).await?;
            let folder = Path::new(rel)
                .parent()
                .filter(|p| p.components().count() == 1 && p.to_string_lossy().ends_with(&suffix));
            folders.extend(folder.map(Path::to_path_buf));
        }
        for folder in folders {
            absent_is_fine(tokio::fs::remove_dir_all(library_path.join(folder)).await)?;
        }
        self.clear_thumbnails(MangaId(series.id)).await;
        let stored = [
            format!("covers/{}.jpg", series.id),
            format!("covers/{}_local.jpg", series.id),
        ];
        for rel in stored.iter().chain(&series.local_cover_path) {
            remove_library_file(library_path, rel).await?;
        }

        let deleted = sqlx::query!(
            "DELETE FROM manga WHERE id = ? AND deleted_at IS NOT NULL",
            series.id
        )
        .execute(&self.db)
        .await?
        .rows_affected();
        if deleted == 0 {
            return Err(ServiceError::NotFound(format!(
                "Manga {} not found in trash",
                series.id
            )));
        }
        self.audit(user_id, "manga.delete", Some(&series.title), None)
            .await;
        self.fire_webhooks(crate::service::webhooks::WebhookPayload::MangaDeleted {
            manga_id: MangaId(series.id),
            manga_name: series.title.clone(),
        })
        .await;
        Ok(())
    }
}
