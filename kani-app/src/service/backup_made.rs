use std::io::{Cursor, Read as _};

use serde::{Deserialize, Serialize};

use super::AppService;
use super::backup::BackupManga;
use crate::error::Result;
use crate::ids::{MangaId, UserId};

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BackupEdits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authors: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artists: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BackupChapterNote {
    pub source_chapter_id: String,
    pub note: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BackupBookmark {
    pub source_chapter_id: String,
    pub page_index: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BackupCollection {
    pub name: String,
    pub rule_json: String,
    pub sort_order: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BackupSavedSearch {
    pub name: String,
    pub query: serde_json::Map<String, serde_json::Value>,
}

const NAMED_FILTERS: [(&str, &str); 5] = [
    ("tag_filter", "tags"),
    ("author_filter", "people"),
    ("artist_filter", "people"),
    ("category_filter", "categories"),
    ("source_id", "sources"),
];

pub(super) fn read_backup_cover(zip: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).ok()?;
    let mut bytes = Vec::new();
    archive
        .by_name(name)
        .ok()?
        .read_to_end(&mut bytes)
        .ok()
        .map(|_| bytes)
}

impl AppService {
    pub(super) async fn backup_edits(&self, manga_id: i64) -> Result<Option<BackupEdits>> {
        let row = sqlx::query!(
            r#"SELECT local_name, local_description, local_status,
                 CASE WHEN authors_overridden THEN
                   (SELECT json_group_array(name) FROM manga_local_authors a
                    WHERE a.manga_id = manga.id AND role = 'author') END AS "authors: String",
                 CASE WHEN artists_overridden THEN
                   (SELECT json_group_array(name) FROM manga_local_authors a
                    WHERE a.manga_id = manga.id AND role = 'artist') END AS "artists: String",
                 CASE WHEN tags_overridden THEN
                   (SELECT json_group_array(name) FROM manga_local_tags t
                    WHERE t.manga_id = manga.id) END AS "tags: String"
               FROM manga WHERE id = ?"#,
            manga_id
        )
        .fetch_one(&self.db_read)
        .await?;
        let list = |json: Option<String>| json.and_then(|j| serde_json::from_str(&j).ok());
        let edits = BackupEdits {
            name: row.local_name,
            description: row.local_description,
            status: row.local_status,
            authors: list(row.authors),
            artists: list(row.artists),
            tags: list(row.tags),
        };
        Ok((edits != BackupEdits::default()).then_some(edits))
    }

    pub(super) async fn backup_cover(&self, manga_id: i64) -> Result<Option<Vec<u8>>> {
        let rel = sqlx::query_scalar!(
            r#"SELECT local_cover_path AS "path!: String" FROM manga
               WHERE id = ? AND cover_overridden AND local_cover_path IS NOT NULL"#,
            manga_id
        )
        .fetch_optional(&self.db_read)
        .await?;
        let Some(rel) = rel else { return Ok(None) };
        let path = self.settings.read().await.library_path.join(rel);
        match tokio::fs::read(&path).await {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tracing::warn!("The custom cover {path:?} is missing and not in the backup");
                Ok(None)
            }
            Err(e) => Err(e.into()),
        }
    }

    pub(super) async fn backup_series_note(
        &self,
        manga_id: i64,
        user_id: UserId,
    ) -> Result<Option<String>> {
        Ok(sqlx::query_scalar!(
            "SELECT note FROM user_manga_notes WHERE manga_id = ? AND user_id = ?",
            manga_id,
            user_id
        )
        .fetch_optional(&self.db_read)
        .await?)
    }

    pub(super) async fn backup_chapter_notes(
        &self,
        manga_id: i64,
        user_id: UserId,
    ) -> Result<Vec<BackupChapterNote>> {
        Ok(sqlx::query_as!(
            BackupChapterNote,
            "SELECT c.source_chapter_id, n.note FROM user_chapter_notes n \
             JOIN chapters c ON c.id = n.chapter_id WHERE c.manga_id = ? AND n.user_id = ?",
            manga_id,
            user_id
        )
        .fetch_all(&self.db_read)
        .await?)
    }

    pub(super) async fn backup_bookmarks(
        &self,
        manga_id: i64,
        user_id: UserId,
    ) -> Result<Vec<BackupBookmark>> {
        Ok(sqlx::query_as!(
            BackupBookmark,
            "SELECT c.source_chapter_id, b.page_index FROM user_page_bookmarks b \
             JOIN chapters c ON c.id = b.chapter_id WHERE c.manga_id = ? AND b.user_id = ?",
            manga_id,
            user_id
        )
        .fetch_all(&self.db_read)
        .await?)
    }

    pub(super) async fn backup_collections(&self) -> Result<Vec<BackupCollection>> {
        Ok(sqlx::query_as!(
            BackupCollection,
            "SELECT name, rule_json, sort_order FROM smart_collections ORDER BY sort_order, id"
        )
        .fetch_all(&self.db_read)
        .await?)
    }

    pub(super) async fn backup_saved_searches(
        &self,
        user_id: UserId,
    ) -> Result<Vec<BackupSavedSearch>> {
        let mut out = Vec::new();
        for search in self.list_saved_searches(user_id).await? {
            let Ok(mut query) =
                serde_json::from_str::<serde_json::Map<_, serde_json::Value>>(&search.query_json)
            else {
                continue;
            };
            for (filter, table) in NAMED_FILTERS {
                let Some(id) = query.get(filter).and_then(serde_json::Value::as_i64) else {
                    continue;
                };
                let name: Option<String> =
                    sqlx::query_scalar(&format!("SELECT name FROM {table} WHERE id = ?"))
                        .bind(id)
                        .fetch_optional(&self.db_read)
                        .await?;
                query.insert(filter.into(), name.into());
            }
            out.push(BackupSavedSearch {
                name: search.name,
                query,
            });
        }
        Ok(out)
    }

    pub(super) async fn restore_edits(&self, manga_id: MangaId, edits: &BackupEdits) -> Result<()> {
        let mut tx = self.db.begin().await?;
        sqlx::query!(
            "UPDATE manga SET local_name = COALESCE(local_name, ?), \
                    local_description = COALESCE(local_description, ?), \
                    local_status = COALESCE(local_status, ?) WHERE id = ?",
            edits.name,
            edits.description,
            edits.status,
            manga_id
        )
        .execute(&mut *tx)
        .await?;
        for (role, names) in [("author", &edits.authors), ("artist", &edits.artists)] {
            let Some(names) = names else { continue };
            let names = serde_json::to_string(names).unwrap_or_default();
            sqlx::query!(
                "INSERT OR IGNORE INTO manga_local_authors (manga_id, name, role) \
                 SELECT m.id, n.value, ?2 FROM manga m, json_each(?3) n WHERE m.id = ?1 \
                   AND CASE ?2 WHEN 'author' THEN m.authors_overridden \
                               ELSE m.artists_overridden END = 0",
                manga_id,
                role,
                names
            )
            .execute(&mut *tx)
            .await?;
            sqlx::query!(
                "UPDATE manga SET authors_overridden = MAX(authors_overridden, ?2 = 'author'), \
                        artists_overridden = MAX(artists_overridden, ?2 = 'artist') WHERE id = ?1",
                manga_id,
                role
            )
            .execute(&mut *tx)
            .await?;
        }
        if let Some(tags) = &edits.tags {
            let tags = serde_json::to_string(tags).unwrap_or_default();
            sqlx::query!(
                "INSERT OR IGNORE INTO manga_local_tags (manga_id, name) \
                 SELECT m.id, n.value FROM manga m, json_each(?2) n \
                 WHERE m.id = ?1 AND m.tags_overridden = 0",
                manga_id,
                tags
            )
            .execute(&mut *tx)
            .await?;
            sqlx::query!(
                "UPDATE manga SET tags_overridden = 1 WHERE id = ?",
                manga_id
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        self.update_manga_fts(manga_id).await?;
        self.invalidate_library();
        Ok(())
    }

    pub(super) async fn restore_cover(
        &self,
        manga_id: MangaId,
        cover: Vec<u8>,
        user_id: UserId,
    ) -> Result<()> {
        let has_one = sqlx::query_scalar!(
            r#"SELECT cover_overridden AS "own: bool" FROM manga WHERE id = ?"#,
            manga_id
        )
        .fetch_one(&self.db)
        .await?;
        if has_one {
            return Ok(());
        }
        self.upload_manga_cover(manga_id, cover, "image/jpeg", user_id)
            .await
    }

    pub(super) async fn restore_series_note(
        &self,
        manga_id: MangaId,
        user_id: UserId,
        m: &BackupManga,
    ) -> Result<()> {
        let Some(note) = &m.note else { return Ok(()) };
        sqlx::query!(
            "INSERT OR IGNORE INTO user_manga_notes (user_id, manga_id, note) VALUES (?, ?, ?)",
            user_id,
            manga_id,
            note
        )
        .execute(&self.db)
        .await?;
        Ok(())
    }

    pub(super) async fn restore_chapter_notes(
        &self,
        manga_id: MangaId,
        user_id: UserId,
        m: &BackupManga,
    ) -> Result<u64> {
        let mut unmatched = 0;
        for n in &m.chapter_notes {
            let chapter = self.chapter_of(manga_id, &n.source_chapter_id).await?;
            unmatched += u64::from(chapter.is_none());
            sqlx::query!(
                "INSERT OR IGNORE INTO user_chapter_notes (user_id, chapter_id, note) \
                 SELECT ?1, ?2, ?3 WHERE ?2 IS NOT NULL",
                user_id,
                chapter,
                n.note
            )
            .execute(&self.db)
            .await?;
        }
        for b in &m.bookmarks {
            let chapter = self.chapter_of(manga_id, &b.source_chapter_id).await?;
            unmatched += u64::from(chapter.is_none());
            sqlx::query!(
                "INSERT OR IGNORE INTO user_page_bookmarks (user_id, chapter_id, page_index) \
                 SELECT ?1, ?2, ?3 WHERE ?2 IS NOT NULL",
                user_id,
                chapter,
                b.page_index
            )
            .execute(&self.db)
            .await?;
        }
        Ok(unmatched)
    }

    async fn chapter_of(&self, manga_id: MangaId, source_chapter_id: &str) -> Result<Option<i64>> {
        Ok(sqlx::query_scalar!(
            "SELECT id FROM chapters WHERE manga_id = ? AND source_chapter_id = ?",
            manga_id,
            source_chapter_id
        )
        .fetch_optional(&self.db)
        .await?)
    }

    pub(super) async fn restore_collections(&self, collections: &[BackupCollection]) -> Result<()> {
        for c in collections {
            sqlx::query!(
                "INSERT INTO smart_collections (name, rule_json, sort_order) SELECT ?1, ?2, ?3 \
                 WHERE NOT EXISTS (SELECT 1 FROM smart_collections WHERE name = ?1)",
                c.name,
                c.rule_json,
                c.sort_order
            )
            .execute(&self.db)
            .await?;
        }
        Ok(())
    }

    pub(super) async fn restore_saved_searches(
        &self,
        user_id: UserId,
        searches: &[BackupSavedSearch],
    ) -> Result<Vec<String>> {
        let mut left_out = Vec::new();
        for search in searches {
            match self.saved_search_here(&search.query).await? {
                None => left_out.push(search.name.clone()),
                Some(query) => {
                    sqlx::query!(
                        "INSERT INTO saved_searches (user_id, name, query_json) SELECT ?1, ?2, ?3 \
                         WHERE NOT EXISTS ( \
                           SELECT 1 FROM saved_searches WHERE user_id = ?1 AND name = ?2)",
                        user_id,
                        search.name,
                        query
                    )
                    .execute(&self.db)
                    .await?;
                }
            }
        }
        Ok(left_out)
    }

    async fn saved_search_here(
        &self,
        query: &serde_json::Map<String, serde_json::Value>,
    ) -> Result<Option<String>> {
        let mut query = query.clone();
        for (filter, table) in NAMED_FILTERS {
            let Some(wanted) = query.get(filter).cloned() else {
                continue;
            };
            let Some(name) = wanted.as_str() else {
                return Ok(None);
            };
            if matches!(table, "tags" | "people") {
                sqlx::query(&format!("INSERT OR IGNORE INTO {table} (name) VALUES (?)"))
                    .bind(name)
                    .execute(&self.db)
                    .await?;
            }
            let id: Option<i64> =
                sqlx::query_scalar(&format!("SELECT id FROM {table} WHERE name = ?"))
                    .bind(name)
                    .fetch_optional(&self.db)
                    .await?;
            let Some(id) = id else { return Ok(None) };
            query.insert(filter.into(), id.into());
        }
        Ok(Some(serde_json::Value::Object(query).to_string()))
    }
}
