use super::super::*;
use crate::ids::{ChapterId, MangaId};
use crate::jobs::scan::{ScanJob, ScanTrigger};
use futures::stream::{FuturesUnordered, StreamExt};

/// Consecutive all-known listing pages tolerated before a scan concludes it has
/// caught up. More than one, because hitting a page of already-held chapters is
/// routine at a pagination boundary and says nothing about what follows.
const DEFAULT_BARREN_PAGE_TOLERANCE: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChapterFetch {
    None,
    FirstPageThenRest,
    All,
}

impl AppService {
    /// `force` skips the fuzzy duplicate check (used after the user confirms "add anyway").
    pub async fn save_to_library(
        &self,
        source_id: i64,
        manga_id: &str,
        force: bool,
    ) -> Result<MangaId> {
        self.add_to_library(source_id, manga_id, force, ChapterFetch::FirstPageThenRest)
            .await
    }

    pub(crate) async fn add_to_library(
        &self,
        source_id: i64,
        manga_id: &str,
        force: bool,
        chapters: ChapterFetch,
    ) -> Result<MangaId> {
        let backend = self
            .sources
            .get_backend(source_id)
            .ok_or_else(|| ServiceError::NotFound(format!("Source {source_id} not found")))?;

        let result = backend.get_manga_details(manga_id).await?;

        let manga = convert_to_shared_manga_info(result);

        let trashed = sqlx::query!(
            r#"SELECT id, name AS "title!: String" FROM series
               WHERE source_manga_id = ? AND source_id = ? AND deleted_at IS NOT NULL"#,
            manga.id,
            source_id
        )
        .fetch_optional(&self.db_read)
        .await?;
        if let Some(row) = trashed {
            return Err(ServiceError::InTrash {
                manga_id: row.id,
                title: row.title,
            });
        }

        if !force {
            let hits = crate::service::dedup::find_similar_manga(
                &self.db,
                &manga.title,
                &manga.authors,
                None,
            )
            .await?;
            if !hits.is_empty() {
                return Err(ServiceError::PossibleDuplicate(hits));
            }
        }

        let mut tx = self.db.begin().await?;
        let status: i64 = manga.status.into();

        let insert_result = sqlx::query!(
            "INSERT OR IGNORE INTO manga (source_manga_id, source_id, name, cover_url, description, status) \
             VALUES (?, ?, ?, ?, ?, ?)",
            manga.id,
            source_id,
            manga.title,
            manga.cover_url,
            manga.description,
            status
        )
        .execute(&mut *tx)
        .await?;

        let we_inserted = insert_result.rows_affected() == 1;

        let manga_row_id = MangaId(
            sqlx::query_scalar!(
                "SELECT id FROM manga WHERE source_manga_id = ? AND source_id = ?",
                manga.id,
                source_id
            )
            .fetch_one(&mut *tx)
            .await?,
        );

        if we_inserted {
            Self::sync_manga_metadata(&mut tx, manga_row_id, &manga).await?;
        }

        tx.commit().await?;

        if we_inserted {
            self.after_manga_added(
                manga_row_id,
                source_id,
                manga_id,
                &manga.title,
                manga.cover_url.as_deref(),
                chapters,
            )
            .await;
        }

        Ok(manga_row_id)
    }

    /// Everything a newly created manga row needs beyond the row itself:
    /// search indexing, a local cover, its chapter list, duplicate detection
    /// and the webhook.
    ///
    /// Shared with the importers so a manga that arrives from a backup is not
    /// half-added — unsearchable, coverless, and with no chapters to read.
    /// A failed chapter fetch is logged, not surfaced: the manga is still
    /// added and the next scan fills it in.
    pub(crate) async fn after_manga_added(
        &self,
        manga_row_id: MangaId,
        source_id: i64,
        source_manga_id: &str,
        title: &str,
        cover_url: Option<&str>,
        chapters: ChapterFetch,
    ) {
        self.update_manga_fts(manga_row_id)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!("FTS update failed for manga {manga_row_id}: {e}");
            });
        self.invalidate_library();

        if let Some(url) = cover_url {
            let base_url =
                sqlx::query_scalar!("SELECT base_url FROM sources WHERE id = ?", source_id)
                    .fetch_optional(&self.db_read)
                    .await
                    .ok()
                    .flatten()
                    .unwrap_or_default();

            if let Err(e) = self
                .download_and_store_cover(manga_row_id, url, &base_url)
                .await
            {
                tracing::warn!(
                    "Failed to download cover for manga {}: {} — library entry still saved, scheduling retry",
                    manga_row_id,
                    e
                );
                self.schedule_cover_download(manga_row_id).await;
            }
        }

        let has_next_page = if chapters != ChapterFetch::None {
            let first = self
                .fetch_and_store_chapter_page(source_id, source_manga_id, manga_row_id, 1)
                .await;
            match first {
                Ok(more) => more,
                Err(e) => {
                    tracing::error!("Failed to fetch initial chapters: {}", e);
                    self.record_check(manga_row_id, &Err(e)).await;
                    false
                }
            }
        } else {
            false
        };

        if has_next_page && chapters == ChapterFetch::All {
            self.fetch_and_store_remaining_chapters(
                source_id,
                source_manga_id.to_string(),
                manga_row_id,
                2,
            )
            .await;
        } else if has_next_page {
            let bg_self = self.clone();
            let bg_manga_id = source_manga_id.to_string();
            tokio::spawn(async move {
                bg_self
                    .fetch_and_store_remaining_chapters(source_id, bg_manga_id, manga_row_id, 2)
                    .await;
            });
        }

        let pool = self.db.clone();
        tokio::spawn(async move {
            if let Err(e) =
                crate::service::dedup::record_duplicates_for_manga(&pool, manga_row_id).await
            {
                tracing::warn!("Duplicate recording failed for manga {manga_row_id}: {e}");
            }
        });

        self.fire_webhooks(crate::service::webhooks::WebhookPayload::MangaAdded {
            manga_id: manga_row_id,
            manga_name: title.to_string(),
            source_id,
        })
        .await;
    }

    pub(super) async fn sync_manga_people(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        manga_row_id: MangaId,
        manga: &wit_types::MangaInfo,
    ) -> Result<()> {
        for author in &manga.authors {
            sqlx::query!("INSERT OR IGNORE INTO people (name) VALUES (?)", author)
                .execute(&mut **tx)
                .await?;
            sqlx::query!(
                "INSERT OR IGNORE INTO manga_people (manga_id, role, person_id) \
                SELECT ?, 'author', id FROM people WHERE name = ?",
                manga_row_id,
                author
            )
            .execute(&mut **tx)
            .await?;
        }

        for artist in &manga.artists {
            sqlx::query!("INSERT OR IGNORE INTO people (name) VALUES (?)", artist)
                .execute(&mut **tx)
                .await?;
            sqlx::query!(
                "INSERT OR IGNORE INTO manga_people (manga_id, role, person_id) \
                SELECT ?, 'artist', id FROM people WHERE name = ?",
                manga_row_id,
                artist
            )
            .execute(&mut **tx)
            .await?;
        }

        Ok(())
    }

    pub(super) async fn sync_manga_tags(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        manga_row_id: MangaId,
        manga: &wit_types::MangaInfo,
    ) -> Result<()> {
        for tag in &manga.tags {
            sqlx::query!("INSERT OR IGNORE INTO tags (name) VALUES (?)", tag)
                .execute(&mut **tx)
                .await?;
            sqlx::query!(
                "INSERT OR IGNORE INTO manga_tags (manga_id, tag_id) \
                SELECT ?, id FROM tags WHERE name = ?",
                manga_row_id,
                tag
            )
            .execute(&mut **tx)
            .await?;
        }

        Ok(())
    }

    pub(in crate::service) async fn sync_manga_metadata(
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        manga_row_id: MangaId,
        manga: &wit_types::MangaInfo,
    ) -> Result<()> {
        Self::sync_manga_people(tx, manga_row_id, manga).await?;
        Self::sync_manga_tags(tx, manga_row_id, manga).await?;
        Ok(())
    }

    pub async fn refresh_manga_with_options(
        &self,
        manga_row_id: MangaId,
        opts: crate::models::RefreshOptions,
    ) -> Result<()> {
        let ids = sqlx::query!(
            "SELECT source_id, source_manga_id, s.base_url as base_url, m.cover_overridden
            FROM manga m
            JOIN sources s ON m.source_id = s.id
            WHERE m.id = ?",
            manga_row_id
        )
        .fetch_optional(&self.db_read)
        .await?
        .ok_or_else(|| ServiceError::NotFound(format!("Manga {manga_row_id} not found")))?;

        // Read current scalar fields so we can keep unselected ones unchanged.
        let current = sqlx::query_as!(
            crate::models::Manga,
            r#"SELECT *, id IN (SELECT id FROM orphaned_manga) AS "is_orphaned!: bool" FROM manga WHERE id = ?"#,
            manga_row_id
        )
        .fetch_optional(&self.db_read)
        .await?
        .ok_or_else(|| ServiceError::NotFound(format!("Manga {manga_row_id} not found")))?;

        let manga_info_raw = self
            .get_manga_details(ids.source_id, &ids.source_manga_id)
            .await?;
        let manga_info: wit_types::MangaInfo = serde_json::from_str(&manga_info_raw)
            .map_err(|e| ServiceError::Internal(format!("Failed to parse manga: {}", e)))?;

        let mut tx = self.db.begin().await?;

        let new_name: String = if opts.fields.title {
            manga_info.title.clone()
        } else {
            current.name.clone()
        };
        let new_cover_url: Option<String> = if opts.fields.cover {
            manga_info.cover_url.clone()
        } else {
            current.cover_url.clone()
        };
        let new_description: Option<String> = if opts.fields.description {
            manga_info.description.clone()
        } else {
            current.description.clone()
        };
        let new_status: i64 = if opts.fields.status {
            manga_info.status as i64
        } else {
            i64::from(current.status)
        };

        sqlx::query!(
            "UPDATE manga SET name = ?, cover_url = ?, description = ?, status = ? WHERE id = ?",
            new_name,
            new_cover_url,
            new_description,
            new_status,
            manga_row_id
        )
        .execute(&mut *tx)
        .await?;

        if opts.clear_overrides {
            if opts.fields.title {
                sqlx::query!(
                    "UPDATE manga SET local_name = NULL WHERE id = ?",
                    manga_row_id
                )
                .execute(&mut *tx)
                .await?;
            }
            if opts.fields.description {
                sqlx::query!(
                    "UPDATE manga SET local_description = NULL WHERE id = ?",
                    manga_row_id
                )
                .execute(&mut *tx)
                .await?;
            }
            if opts.fields.status {
                sqlx::query!(
                    "UPDATE manga SET local_status = NULL WHERE id = ?",
                    manga_row_id
                )
                .execute(&mut *tx)
                .await?;
            }
            if opts.fields.cover {
                sqlx::query!(
                    "UPDATE manga SET local_cover_path = NULL, cover_overridden = FALSE WHERE id = ?",
                    manga_row_id
                )
                .execute(&mut *tx)
                .await?;
            }
            if opts.fields.people {
                sqlx::query!(
                    "DELETE FROM manga_local_authors WHERE manga_id = ?",
                    manga_row_id
                )
                .execute(&mut *tx)
                .await?;
                sqlx::query!(
                    "UPDATE manga SET authors_overridden = 0, artists_overridden = 0 WHERE id = ?",
                    manga_row_id
                )
                .execute(&mut *tx)
                .await?;
            }
            if opts.fields.tags {
                sqlx::query!(
                    "DELETE FROM manga_local_tags WHERE manga_id = ?",
                    manga_row_id
                )
                .execute(&mut *tx)
                .await?;
                sqlx::query!(
                    "UPDATE manga SET tags_overridden = 0 WHERE id = ?",
                    manga_row_id
                )
                .execute(&mut *tx)
                .await?;
            }
        }

        if opts.fields.people {
            sqlx::query!("DELETE FROM manga_people WHERE manga_id = ?", manga_row_id)
                .execute(&mut *tx)
                .await?;
            Self::sync_manga_people(&mut tx, manga_row_id, &manga_info).await?;
        }

        if opts.fields.tags {
            sqlx::query!("DELETE FROM manga_tags WHERE manga_id = ?", manga_row_id)
                .execute(&mut *tx)
                .await?;
            Self::sync_manga_tags(&mut tx, manga_row_id, &manga_info).await?;
        }

        tx.commit().await?;

        self.update_manga_fts(manga_row_id)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!("FTS update failed for manga {manga_row_id}: {e}");
            });
        self.invalidate_library();

        let cover_overridden_now = if opts.clear_overrides && opts.fields.cover {
            false
        } else {
            ids.cover_overridden
        };
        if opts.fields.cover
            && !cover_overridden_now
            && let Some(ref url) = manga_info.cover_url
            && let Err(e) = self
                .download_and_store_cover(manga_row_id, url, &ids.base_url)
                .await
        {
            tracing::warn!(
                "Failed to refresh cover for manga {}: {}, scheduling retry",
                manga_row_id,
                e
            );
            self.schedule_cover_download(manga_row_id).await;
        }

        if !opts.fetch_chapters {
            self.look_for_upgrades(manga_row_id).await;
        } else if let Err(e) = self.check_manga(manga_row_id).await {
            tracing::error!("Failed to fetch chapters during refresh: {e}");
        }

        Ok(())
    }

    pub(super) async fn insert_chapters_batch(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        manga_row_id: MangaId,
        chapters: &[wit_types::ChapterInfo],
        announced: bool,
    ) -> Result<Vec<i64>> {
        let mut ids = Vec::new();
        for chunk in chapters.chunks(100) {
            let mut qb = sqlx::QueryBuilder::new(
                "INSERT OR IGNORE INTO chapters \
                (manga_id, source_chapter_id, name, chapter_number, language, volume, scanlator, uploaded_at, source_page_count, discovered_at) ",
            );
            qb.push_values(chunk, |mut b, ch| {
                b.push_bind(manga_row_id)
                    .push_bind(ch.id.clone())
                    .push_bind(ch.title.clone())
                    .push_bind(ch.number)
                    .push_bind(ch.language.clone())
                    .push_bind(ch.volume)
                    .push_bind(ch.scanlator.clone())
                    .push_bind(ch.date_uploaded)
                    .push_bind(ch.page_count.map(i64::from));
                b.push(if announced {
                    "CURRENT_TIMESTAMP"
                } else {
                    "NULL"
                });
            });
            qb.push(" RETURNING id");
            let mut rows: Vec<i64> = qb.build_query_scalar().fetch_all(&mut **tx).await?;
            ids.append(&mut rows);
        }
        Ok(ids)
    }

    async fn refresh_source_page_counts(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
        manga_row_id: MangaId,
        chapters: &[wit_types::ChapterInfo],
    ) -> Result<()> {
        for ch in chapters {
            let Some(count) = ch.page_count.map(i64::from) else {
                continue;
            };
            let source_chapter_id = &ch.id;
            sqlx::query!(
                "UPDATE chapters SET source_page_count = ? \
                 WHERE manga_id = ? AND source_chapter_id = ? \
                 AND (source_page_count IS NULL OR source_page_count != ?)",
                count,
                manga_row_id,
                source_chapter_id,
                count
            )
            .execute(&mut **tx)
            .await?;
        }
        Ok(())
    }

    /// Fetches chapters from the source and stores them without broadcasting any SSE events.
    /// Used during bulk import to avoid spamming `NewChapters` notifications.
    /// Returns the IDs of newly inserted chapters.
    pub async fn fetch_and_store_chapters_silent(&self, manga_row_id: MangaId) -> Result<Vec<i64>> {
        self.fetch_and_store_chapters_impl(manga_row_id, false)
            .await
    }

    /// Core chapter fetch/store loop shared by the silent (bulk import) and streaming
    /// (scan jobs) callers. `emit_progress` gates `ChapterListPartial`/`Complete`/`Error`
    /// broadcasts so bulk import keeps its documented zero-SSE-events guarantee.
    async fn fetch_and_store_chapters_impl(
        &self,
        manga_row_id: MangaId,
        emit_progress: bool,
    ) -> Result<Vec<i64>> {
        let ids = sqlx::query!(
            "SELECT source_id, source_manga_id, chapters_listed AS listed FROM manga WHERE id = ?",
            manga_row_id
        )
        .fetch_optional(&self.db_read)
        .await?
        .ok_or_else(|| ServiceError::NotFound(format!("Manga {manga_row_id} not found")))?;

        let backend = self
            .sources
            .get_backend(ids.source_id)
            .ok_or_else(|| ServiceError::NotFound(format!("Source {} not found", ids.source_id)))?;

        // Collect pages before taking the single write connection; see the engineering
        // constraints register.
        let mut known_ids: std::collections::HashSet<String> = sqlx::query_scalar!(
            "SELECT source_chapter_id FROM chapters WHERE manga_id = ? AND ?",
            manga_row_id,
            ids.listed
        )
        .fetch_all(&self.db_read)
        .await?
        .into_iter()
        .collect();

        let mut collected: Vec<wit_types::ChapterInfo> = Vec::new();
        let mut total_received = 0usize;
        let mut page = 1;
        let mut barren_pages = 0usize;
        let barren_tolerance =
            usize::try_from(self.settings.read().await.scan_barren_page_tolerance)
                .unwrap_or(DEFAULT_BARREN_PAGE_TOLERANCE)
                .max(1);

        loop {
            let started = std::time::Instant::now();
            let attempt = backend
                .get_chapter_list(&ids.source_manga_id, page, None, None)
                .await
                .map_err(ServiceError::Core)
                .and_then(|list| {
                    let vanished = page == 1 && list.chapters.is_empty() && !known_ids.is_empty();
                    if vanished {
                        Err(ServiceError::NoChaptersListed)
                    } else {
                        Ok(list)
                    }
                });
            self.record_source_call(ids.source_id, "chapters", started, &attempt)
                .await;
            let res = match attempt {
                Ok(res) => res,
                Err(e) => {
                    if emit_progress {
                        let _ = self.refresh_tx.send(AppEvent::ChapterListError {
                            manga_id: manga_row_id,
                            error: e.to_string(),
                        });
                    }
                    return Err(e);
                }
            };
            let json = serde_json::to_string(&res)
                .map_err(|e| ServiceError::Core(kani_core::Error::Json(e)))?;
            let chapter_list: wit_types::ChapterList =
                serde_json::from_str(&json).map_err(|e| {
                    ServiceError::Internal(format!("Failed to parse chapter list: {}", e))
                })?;

            if chapter_list.chapters.is_empty() {
                break;
            }

            let new_on_page = chapter_list
                .chapters
                .iter()
                .filter(|ch| known_ids.insert(ch.id.clone()))
                .count();

            total_received += chapter_list.chapters.len();
            collected.extend(chapter_list.chapters.iter().cloned());

            if emit_progress {
                let _ = self.refresh_tx.send(AppEvent::ChapterListPartial {
                    manga_id: manga_row_id,
                    received: total_received,
                });
            }

            // Stop only after the configured run of barren pages; see the engineering
            // constraints register.
            if new_on_page == 0 {
                barren_pages += 1;
            } else {
                barren_pages = 0;
            }
            if barren_pages >= barren_tolerance || !chapter_list.has_next_page {
                break;
            }

            page += 1;
        }

        // One short checkout of the single write connection, with no network in
        // scope. Still all-or-nothing: a page failure above returns before this
        // runs, so a partial listing is never half-stored.
        let mut tx = self.db.begin().await?;
        let new_chapter_ids = self
            .insert_chapters_batch(&mut tx, manga_row_id, &collected, ids.listed)
            .await?;

        if emit_progress && ids.listed {
            let to_announce = serde_json::to_string(&new_chapter_ids).unwrap_or_default();
            sqlx::query!(
                "INSERT INTO chapters_to_announce (chapter_id) SELECT value FROM json_each(?)",
                to_announce
            )
            .execute(&mut *tx)
            .await?;
        }

        // Refresh known rows because batch insertion intentionally ignores them.
        self.refresh_source_page_counts(&mut tx, manga_row_id, &collected)
            .await?;
        if !ids.listed {
            Self::mark_chapters_listed(&mut *tx, manga_row_id).await?;
        }
        tx.commit().await?;

        if !new_chapter_ids.is_empty() {
            self.cache
                .invalidate_chapter_list_for_manga(ids.source_id, &ids.source_manga_id)
                .await;
            self.invalidate_library();
        }

        if emit_progress {
            let _ = self.refresh_tx.send(AppEvent::ChapterListComplete {
                manga_id: manga_row_id,
                total: total_received,
            });
        }

        Ok(new_chapter_ids)
    }

    async fn mark_chapters_listed(
        executor: impl sqlx::Executor<'_, Database = sqlx::Sqlite>,
        manga_row_id: MangaId,
    ) -> Result<()> {
        sqlx::query!(
            "UPDATE manga SET chapters_listed = 1 WHERE id = ?",
            manga_row_id
        )
        .execute(executor)
        .await?;
        Ok(())
    }

    /// Looks for new chapters of one series, whoever asked, and records the result.
    pub async fn check_manga(&self, manga_row_id: MangaId) -> Result<Vec<i64>> {
        let result = self.look_for_new_chapters(manga_row_id).await;
        self.record_check(manga_row_id, &result).await;
        result
    }

    async fn look_for_new_chapters(&self, manga_row_id: MangaId) -> Result<Vec<i64>> {
        let source = sqlx::query!(
            r#"SELECT s.id, s.name, s.enabled, s.deleted_at IS NOT NULL AS "removed!: bool"
               FROM manga m JOIN sources s ON s.id = m.source_id WHERE m.id = ?"#,
            manga_row_id
        )
        .fetch_optional(&self.db_read)
        .await?
        .ok_or_else(|| ServiceError::NotFound(format!("Manga {manga_row_id} not found")))?;
        let unavailable = match (source.removed, source.enabled) {
            (true, _) => Some(SourceState::Removed),
            (false, false) => Some(SourceState::Off),
            _ if self.sources.get_backend(source.id).is_none() => Some(SourceState::NotLoaded),
            _ => None,
        };
        if let Some(state) = unavailable {
            return Err(ServiceError::SourceUnavailable {
                name: source.name,
                state,
            });
        }

        self.fetch_and_store_chapters_impl(manga_row_id, true)
            .await?;
        let new_ids = sqlx::query_scalar!(
            "SELECT a.chapter_id AS \"id!: i64\" FROM chapters_to_announce a \
             JOIN chapters c ON c.id = a.chapter_id WHERE c.manga_id = ? ORDER BY a.chapter_id",
            manga_row_id
        )
        .fetch_all(&self.db)
        .await?;
        if !new_ids.is_empty() {
            self.announce_new_chapters(manga_row_id, &new_ids).await?;
            if let Err(e) = self.download_new_chapters(manga_row_id, &new_ids).await {
                tracing::error!("Automatic download failed for manga {manga_row_id}: {e}");
            }
            let announced = serde_json::to_string(&new_ids).unwrap_or_default();
            sqlx::query!(
                "DELETE FROM chapters_to_announce \
                 WHERE chapter_id IN (SELECT value FROM json_each(?))",
                announced
            )
            .execute(&self.db)
            .await?;
        }
        self.look_for_upgrades(manga_row_id).await;
        Ok(new_ids)
    }

    async fn record_check(&self, manga_row_id: MangaId, result: &Result<Vec<i64>>) {
        let found = result.as_ref().map_or(0, |ids| ids.len() as i64);
        let (outcome, reason, detail) = match result {
            Ok(ids) if ids.is_empty() => ("nothing", None, None),
            Ok(_) => ("found", None, None),
            Err(ServiceError::NotFound(_)) => return,
            Err(ServiceError::SourceUnavailable { state, .. }) => {
                ("skipped", Some(state.as_str()), None)
            }
            Err(ServiceError::NoChaptersListed) => ("failed", Some("no_chapters"), None),
            Err(e) => (
                "failed",
                Some("source_error"),
                e.source_failure().message_for_everyone(),
            ),
        };
        let now = time::OffsetDateTime::now_utc();
        let saved = sqlx::query!(
            "INSERT INTO series_checks (manga_id, checked_at, outcome, found, reason, detail) \
             VALUES (?, ?, ?, ?, ?, ?) \
             ON CONFLICT (manga_id) DO UPDATE SET checked_at = excluded.checked_at, \
               outcome = excluded.outcome, found = excluded.found, reason = excluded.reason, \
               detail = excluded.detail",
            manga_row_id,
            now,
            outcome,
            found,
            reason,
            detail
        )
        .execute(&self.db)
        .await;
        if let Err(e) = saved {
            tracing::warn!("Could not record the check of manga {manga_row_id}: {e}");
        }
    }

    pub async fn last_check(
        &self,
        manga_row_id: MangaId,
    ) -> Result<Option<crate::models::SeriesCheck>> {
        Ok(sqlx::query_as!(
            crate::models::SeriesCheck,
            r#"SELECT checked_at AS "checked_at: time::OffsetDateTime", outcome, reason, detail
               FROM series_checks WHERE manga_id = ?"#,
            manga_row_id
        )
        .fetch_optional(&self.db_read)
        .await?)
    }

    /// How the last checks went, with the problems grouped by source.
    pub async fn library_checks(&self) -> Result<crate::models::LibraryChecks> {
        let last_checked_at = sqlx::query_scalar!(
            r#"SELECT MAX(c.checked_at) AS "at: time::OffsetDateTime" FROM series_checks c
               JOIN manga m ON m.id = c.manga_id
               WHERE m.deleted_at IS NULL AND c.outcome != 'skipped'"#
        )
        .fetch_one(&self.db_read)
        .await?;
        let problems = sqlx::query_as!(
            crate::models::CheckProblem,
            r#"SELECT s.id AS "source_id!: i64", s.name AS "source_name!: String", c.reason AS "reason!: String",
                      MAX(c.detail) AS "detail: String", COUNT(*) AS "series!: i64",
                      MIN(m.id) AS "manga_id!: MangaId", MIN(m.name) AS "manga_name!: String"
               FROM series_checks c
               JOIN series m ON m.id = c.manga_id
               JOIN sources s ON s.id = m.source_id
               WHERE m.deleted_at IS NULL AND c.outcome IN ('failed', 'skipped')
               GROUP BY s.id, c.reason
               ORDER BY COUNT(*) DESC, s.name"#
        )
        .fetch_all(&self.db_read)
        .await?;
        Ok(crate::models::LibraryChecks {
            last_checked_at,
            automatic: self.settings.read().await.auto_scan,
            problems,
        })
    }

    async fn download_new_chapters(&self, manga_row_id: MangaId, new_ids: &[i64]) -> Result<()> {
        let category_ids = self
            .settings
            .read()
            .await
            .auto_download_category_ids
            .clone();
        let wanted = sqlx::query_scalar!(
            r#"SELECT (auto_download OR EXISTS (
                   SELECT 1 FROM manga_categories mc
                   WHERE mc.manga_id = manga.id
                     AND mc.category_id IN (SELECT value FROM json_each(?))
               )) AS "wanted!: bool"
               FROM manga WHERE id = ?"#,
            category_ids,
            manga_row_id
        )
        .fetch_optional(&self.db_read)
        .await?
        .unwrap_or(false);
        if !wanted {
            return Ok(());
        }

        let allowed = self
            .filter_chapters_by_rules(
                manga_row_id,
                new_ids.iter().copied().map(ChapterId).collect(),
            )
            .await;
        let suppressed = if allowed.is_empty() {
            new_ids.len() as i64
        } else {
            0
        };
        tracing::info!(
            "{} of {} new chapters passed the download rules for manga {manga_row_id}",
            allowed.len(),
            new_ids.len()
        );
        sqlx::query!(
            "UPDATE manga SET suppressed_chapter_count = ? WHERE id = ?",
            suppressed,
            manga_row_id
        )
        .execute(&self.db)
        .await?;
        self.download_chapters(&allowed).await;
        Ok(())
    }

    async fn announce_new_chapters(&self, manga_row_id: MangaId, new_ids: &[i64]) -> Result<()> {
        let ids = serde_json::to_string(new_ids).unwrap_or_default();
        let manga_name = self
            .series_names(&[manga_row_id])
            .await
            .remove(&manga_row_id)
            .unwrap_or_default();
        let chapter_names = sqlx::query!(
            "SELECT volume, chapter_number, name FROM chapters \
             WHERE id IN (SELECT value FROM json_each(?))",
            ids
        )
        .fetch_all(&self.db_read)
        .await?
        .into_iter()
        .map(|c| crate::service::chapter_name(c.volume, c.chapter_number, c.name))
        .collect();
        let _ = self.refresh_tx.send(AppEvent::NewChapters {
            manga_id: manga_row_id,
            manga_name,
            count: new_ids.len(),
            chapter_ids: new_ids.to_vec(),
            chapter_names,
        });
        Ok(())
    }

    pub(crate) async fn series_names(&self, ids: &[MangaId]) -> HashMap<MangaId, String> {
        let ids = serde_json::to_string(ids).unwrap_or_default();
        sqlx::query!(
            r#"SELECT id AS "id: MangaId", name AS "name!: String" FROM series
               WHERE id IN (SELECT value FROM json_each(?))"#,
            ids
        )
        .fetch_all(&self.db_read)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.id, r.name))
        .collect()
    }

    async fn look_for_upgrades(&self, manga_row_id: MangaId) {
        // Upgrade detection runs on freshly-upserted chapters. It is
        // metadata-only and must never fail a refresh, so a problem here is
        // logged rather than propagated.
        match self.evaluate_upgrades(manga_row_id).await {
            Ok(found) if !found.is_empty() => {
                let _ = self
                    .refresh_tx
                    .send(crate::events::AppEvent::UpgradesFound {
                        manga_id: manga_row_id.0,
                        count: found.len() as u64,
                    });
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("Upgrade evaluation failed for {manga_row_id}: {e}"),
        }
    }

    pub async fn start_refresh_all(&self) -> Result<()> {
        let mut task_guard = self.refresh_task.lock().await;

        if let Some(handle) = &*task_guard
            && !handle.is_finished()
        {
            return Err(ServiceError::Internal("Refresh already in progress".into()));
        }

        let ids: Vec<(MangaId, String)> = sqlx::query!(
            "SELECT id, name AS \"name!: String\" FROM series WHERE deleted_at IS NULL AND id NOT IN (SELECT id FROM orphaned_manga) ORDER BY id"
        )
        .fetch_all(&self.db_read)
        .await?
        .into_iter()
        .map(|r| (r.id.into(), r.name))
        .collect();

        let total = ids.len();
        let state = self.clone();

        let handle = tokio::spawn(async move {
            let manga_ids: Vec<MangaId> = ids.iter().map(|(id, _)| *id).collect();
            let _ = state
                .refresh_tx
                .send(AppEvent::Refresh(RefreshProgressEvent::Started {
                    kind: RefreshKind::Details,
                    total,
                    manga_ids,
                }));

            let mut futures = FuturesUnordered::new();
            for (id, name) in ids {
                let s = state.clone();
                futures.push(async move {
                    let opts = crate::models::RefreshOptions {
                        fetch_chapters: false,
                        ..Default::default()
                    };
                    let success = s.refresh_manga_with_options(id, opts).await.is_ok();
                    (id, name, success)
                });
            }

            let mut completed = 0usize;
            let mut failed = 0usize;

            while let Some((manga_id, manga_name, success)) = futures.next().await {
                completed += 1;
                if !success {
                    failed += 1;
                }

                let _ = state.refresh_tx.send(AppEvent::Refresh(
                    RefreshProgressEvent::MangaRefreshed {
                        kind: RefreshKind::Details,
                        manga_id,
                        manga_name,
                        completed,
                        total,
                        success,
                        // start_refresh_all does metadata refresh, not chapter scanning,
                        // so new_chapters is not meaningful here.
                        new_chapters: 0,
                    },
                ));
            }

            let _ = state
                .refresh_tx
                .send(AppEvent::Refresh(RefreshProgressEvent::Completed {
                    kind: RefreshKind::Details,
                    total,
                    failed,
                }));

            *state.refresh_task.lock().await = None;
        })
        .abort_handle();

        *task_guard = Some(handle);
        Ok(())
    }

    pub async fn is_refreshing(&self) -> bool {
        self.refresh_task
            .lock()
            .await
            .as_ref()
            .is_some_and(|h| !h.is_finished())
    }

    /// Aborts the currently running on-demand refresh task, if any.
    pub async fn abort_refresh(&self) {
        if let Some(handle) = self.refresh_task.lock().await.take() {
            handle.abort();
        }
    }

    pub(crate) async fn fetch_and_store_chapter_page(
        &self,
        source_id: i64,
        manga_id: &str,
        manga_row_id: MangaId,
        page: i32,
    ) -> Result<bool> {
        let backend = self
            .sources
            .get_backend(source_id)
            .ok_or_else(|| ServiceError::NotFound(format!("Source {} not found", source_id)))?;
        let started = std::time::Instant::now();
        let attempt = backend
            .get_chapter_list(manga_id, page, None, None)
            .await
            .map_err(ServiceError::Core);
        self.record_source_call(source_id, "chapters", started, &attempt)
            .await;
        let res = attempt?;
        let json = serde_json::to_string(&res)
            .map_err(|e| ServiceError::Core(kani_core::Error::Json(e)))?;
        let chapter_list: wit_types::ChapterList = serde_json::from_str(&json)
            .map_err(|e| ServiceError::Internal(format!("Failed to parse chapter list: {}", e)))?;

        let has_next_page = chapter_list.has_next_page && !chapter_list.chapters.is_empty();
        let mut tx = self.db.begin().await?;
        self.insert_chapters_batch(&mut tx, manga_row_id, &chapter_list.chapters, false)
            .await?;
        if !has_next_page {
            Self::mark_chapters_listed(&mut *tx, manga_row_id).await?;
        }
        tx.commit().await?;

        Ok(has_next_page)
    }

    /// Scans the whole library, or only the series in one category.
    pub async fn scan_all_manga(&self, category_id: Option<i64>) -> Result<uuid::Uuid> {
        let ids = sqlx::query_scalar!(
            r#"SELECT id AS "id: MangaId" FROM manga
               WHERE deleted_at IS NULL AND id NOT IN (SELECT id FROM orphaned_manga)
                 AND (?1 IS NULL OR id IN (
                     SELECT manga_id FROM manga_categories WHERE category_id = ?1))
               ORDER BY id"#,
            category_id
        )
        .fetch_all(&self.db_read)
        .await?;
        self.scan_manga_ids(ids).await
    }

    /// Starts the scan that the schedule runs.
    pub async fn scan_due_series(&self) -> Result<uuid::Uuid> {
        let skip_completed = self.settings.read().await.scan_exclude_completed;
        let ids = sqlx::query_scalar!(
            r#"SELECT id AS "id!: MangaId" FROM series
               WHERE auto_scan AND deleted_at IS NULL
                 AND id NOT IN (SELECT id FROM orphaned_manga)
                 AND NOT (? AND status = 1)
               ORDER BY id"#,
            skip_completed
        )
        .fetch_all(&self.db_read)
        .await?;
        self.submit_scan(ScanJob::new(ids, ScanTrigger::Schedule))
            .await
    }

    pub async fn scan_manga_ids(&self, ids: Vec<MangaId>) -> Result<uuid::Uuid> {
        self.submit_scan(ScanJob::new(ids, ScanTrigger::Manual))
            .await
    }

    pub async fn queue_manga_scan(&self, manga_id: MangaId) -> Result<uuid::Uuid> {
        let name = self
            .series_names(&[manga_id])
            .await
            .remove(&manga_id)
            .ok_or_else(|| ServiceError::NotFound(format!("Manga {manga_id} not found")))?;
        self.submit_scan(ScanJob::one(manga_id, name)).await
    }

    async fn submit_scan(&self, job: ScanJob) -> Result<uuid::Uuid> {
        self.job_manager
            .submit(job)
            .await
            .map_err(|e| ServiceError::Internal(e.to_string()))
    }

    pub async fn stop_scans(&self) -> Result<()> {
        self.abort_refresh().await;
        let running = sqlx::query_scalar!(
            r#"SELECT id AS "id!: String" FROM jobs
               WHERE job_type = 'library_scan' AND status IN ('pending', 'running')"#
        )
        .fetch_all(&self.db_read)
        .await?;
        for id in running {
            if let Ok(id) = id.parse::<uuid::Uuid>() {
                self.job_manager
                    .cancel(id)
                    .await
                    .map_err(|e| ServiceError::Internal(e.to_string()))?;
            }
        }
        Ok(())
    }

    pub(crate) async fn fetch_and_store_remaining_chapters(
        &self,
        source_id: i64,
        manga_id: String,
        manga_row_id: MangaId,
        start_page: i32,
    ) {
        let mut page = start_page;
        loop {
            match self
                .fetch_and_store_chapter_page(source_id, &manga_id, manga_row_id, page)
                .await
            {
                Ok(has_next_page) => {
                    if !has_next_page {
                        break;
                    }
                    page += 1;
                }
                Err(e) => {
                    tracing::error!(
                        "Failed to fetch chapter page {} for manga {}: {:?}",
                        page,
                        manga_id,
                        e
                    );
                    break;
                }
            }
        }
    }
}
