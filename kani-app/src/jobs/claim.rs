use kani_shared::types::DownloadStatus;
use sqlx::{QueryBuilder, Sqlite, SqliteConnection, SqlitePool};

use crate::jobs::error::DownloadErrorKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadClaim {
    Chapter(i64),
    Manga(i64),
}

pub(crate) async fn release(
    conn: &mut SqliteConnection,
    claim: DownloadClaim,
    reason: Option<&DownloadErrorKind>,
) -> sqlx::Result<u64> {
    release_where(conn, Some(claim), reason).await
}

pub(crate) async fn release_all_without_live_job(pool: &SqlitePool) -> sqlx::Result<u64> {
    release_where(&mut *pool.acquire().await?, None, None).await
}

async fn release_where(
    conn: &mut SqliteConnection,
    claim: Option<DownloadClaim>,
    reason: Option<&DownloadErrorKind>,
) -> sqlx::Result<u64> {
    let mut query = QueryBuilder::<Sqlite>::new("UPDATE chapters SET download_status = ");
    query.push_bind(DownloadStatus::Pending);
    if let Some(reason) = reason.and_then(|r| serde_json::to_string(r).ok()) {
        query.push(", download_error = ").push_bind(reason);
    }
    query
        .push(" WHERE download_status = ")
        .push_bind(DownloadStatus::InProgress);
    match claim {
        Some(DownloadClaim::Chapter(id)) => query.push(" AND id = ").push_bind(id),
        Some(DownloadClaim::Manga(id)) => query.push(" AND manga_id = ").push_bind(id),
        None => &mut query,
    };
    query.push(
        " AND NOT EXISTS (SELECT 1 FROM jobs j WHERE \
         (j.job_type = 'chapter_download' \
          AND j.status IN ('pending', 'running', 'paused') \
          AND json_extract(j.params_json, '$.chapter_id') = chapters.id) \
         OR (j.job_type = 'manga_download_all' \
          AND j.status = 'running' \
          AND json_extract(j.params_json, '$.manga_id') = chapters.manga_id))",
    );
    Ok(query.build().execute(conn).await?.rows_affected())
}
