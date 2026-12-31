use super::*;
use crate::error::SourceFailure;
use crate::ids::UserId;
use crate::models::SourceHealthRow;

const DEFAULT_GLOBAL_SEARCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(6);

pub(super) async fn resolve_option_set(
    cache: &dyn kani_core::cache::CacheBackend,
    client: &kani_core::http::SmartClient,
    source_id: i64,
    base_url: &str,
    unrestricted_http: bool,
    def: &kani_shared::FilterFetchDef,
) -> Option<Vec<(String, String)>> {
    use std::time::Duration;
    let cache_ns = format!("fetched_opts:{source_id}");
    let cache_key = def.cache_key.as_deref().unwrap_or(&def.option_set_name);
    let ttl = Duration::from_secs(def.cache_ttl as u64);
    if let Some(cached) = cache.get(&cache_ns, cache_key).await {
        return Some(kani_shared::serde_json::from_slice(&cached).unwrap_or_default());
    }
    match kani_core::option_set_fetcher::fetch_option_set(client, def, base_url, unrestricted_http)
        .await
    {
        Ok(opts) => {
            if let Ok(bytes) = kani_shared::serde_json::to_vec(&opts) {
                cache.put(&cache_ns, cache_key, bytes, ttl).await;
            }
            Some(opts)
        }
        Err(e) => {
            tracing::warn!(source_id, option_set = %def.option_set_name, "failed to fetch option set: {e}");
            None
        }
    }
}

impl AppService {
    pub async fn get_source(&self, id: i64) -> Result<Source> {
        let source = sqlx::query_as!(
            Source,
            "SELECT s.id, s.name, s.version, s.base_url, s.enabled, \
             s.unrestricted_http, s.browser_enabled, s.download_concurrency, \
             s.icon, s.description, s.languages, s.schema_version, \
             s.load_error, st.status AS \"status!: String\", \
             scb.state as circuit_state, \
             rt.name AS \"origin?: String\", s.author_key, \
             s.available_version, s.available_repo_id \
             FROM sources s \
             JOIN source_status st ON st.id = s.id \
             LEFT JOIN repo_trust rt ON rt.url = s.origin_repo \
             LEFT JOIN source_circuit_breakers scb ON scb.source_id = s.id \
             WHERE s.id = ? AND s.deleted_at IS NULL",
            id
        )
        .fetch_optional(&self.db_read)
        .await?
        .ok_or_else(|| ServiceError::NotFound("Source not found".into()))?;

        Ok(source)
    }

    pub async fn list_sources(&self) -> Result<Vec<Source>> {
        self.query_sources(false).await
    }

    pub async fn list_sources_including_removed(&self) -> Result<Vec<Source>> {
        self.query_sources(true).await
    }

    async fn query_sources(&self, include_removed: bool) -> Result<Vec<Source>> {
        sqlx::query_as!(
            Source,
            "SELECT s.id, s.name, s.version, s.base_url, s.enabled, \
             s.unrestricted_http, s.browser_enabled, s.download_concurrency, \
             s.icon, s.description, s.languages, s.schema_version, \
             s.load_error, st.status AS \"status!: String\", \
             scb.state as circuit_state, \
             rt.name AS \"origin?: String\", s.author_key, \
             s.available_version, s.available_repo_id \
             FROM sources s \
             JOIN source_status st ON st.id = s.id \
             LEFT JOIN repo_trust rt ON rt.url = s.origin_repo \
             LEFT JOIN source_circuit_breakers scb ON scb.source_id = s.id \
             WHERE s.deleted_at IS NULL \
             OR (? AND s.id IN (SELECT source_id FROM manga WHERE deleted_at IS NULL)) \
             LIMIT 1000",
            include_removed
        )
        .fetch_all(&self.db_read)
        .await
        .map_err(Into::into)
    }

    /// Updates the name and/or version of an existing source.
    pub async fn update_source(
        &self,
        id: i64,
        name: Option<String>,
        version: Option<String>,
    ) -> Result<()> {
        sqlx::query!(
            "UPDATE sources SET name = COALESCE(?, name), version = COALESCE(?, version) WHERE id = ?",
            name,
            version,
            id
        )
        .execute(&self.db)
        .await?;
        Ok(())
    }

    /// Flips the operator gate for a source's browser capability, persisting it
    /// and applying it to the loaded source immediately.
    pub async fn set_source_browser_enabled(&self, id: i64, enabled: bool) -> Result<()> {
        sqlx::query!(
            "UPDATE sources SET browser_enabled = ? WHERE id = ? AND deleted_at IS NULL",
            enabled,
            id
        )
        .execute(&self.db)
        .await?;
        if let Some(backend) = self.sources.get_backend(id) {
            backend.set_browser_enabled(enabled);
        }
        Ok(())
    }

    /// Sets or clears the per-source download concurrency override.
    /// `None` clears the override, falling back to the global setting.
    pub async fn set_source_download_concurrency(
        &self,
        id: i64,
        concurrency: Option<i64>,
    ) -> Result<()> {
        if concurrency.is_some_and(|limit| !(1..=16).contains(&limit)) {
            return Err(ServiceError::Validation(
                "The download limit must be 1-16".into(),
            ));
        }
        sqlx::query!(
            "UPDATE sources SET download_concurrency = ? WHERE id = ? AND deleted_at IS NULL",
            concurrency,
            id
        )
        .execute(&self.db)
        .await?;
        self.job_manager.invalidate_source_semaphore(id);
        Ok(())
    }

    /// Soft-deletes a source and everything it owns. The files go first, so a source whose
    /// files cannot be removed stays in place and the delete can be repeated. The row is kept
    /// so manga.source_id FKs remain valid.
    pub async fn delete_source(&self, id: i64, user_id: UserId) -> Result<()> {
        let Ok(row) = self.get_source(id).await else {
            return Ok(());
        };
        let _guard = self.lock_source(&row.name).await;
        if self.get_source(id).await.is_err() {
            return Ok(());
        }

        let storage_path = self.settings.read().await.wasm_storage_path.clone();
        let storage = storage_path
            .to_str()
            .ok_or_else(|| ServiceError::Internal("wasm_storage_path is not valid UTF-8".into()))?;
        kani_core::file_storage::delete_artifacts(storage, &row.name)
            .await
            .map_err(ServiceError::Core)?;

        self.source_host().retire(id, "source-delete").await;

        let mut tx = self.db.begin().await?;
        let orphaned = sqlx::query_scalar!("SELECT COUNT(*) FROM manga WHERE source_id = ?", id)
            .fetch_one(&mut *tx)
            .await?;
        sqlx::query!("DELETE FROM source_preferences WHERE source_id = ?", id)
            .execute(&mut *tx)
            .await?;
        sqlx::query!("DELETE FROM user_favourite_sources WHERE source_id = ?", id)
            .execute(&mut *tx)
            .await?;
        sqlx::query!("DELETE FROM source_health WHERE source_id = ?", id)
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            "DELETE FROM source_circuit_breakers WHERE source_id = ?",
            id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE sources SET deleted_at = datetime('now'), enabled = 0, \
             download_concurrency = NULL, load_error = NULL, browser_enabled = 1, \
             local_hosts = NULL, unrestricted_approved = 0, origin_repo = NULL, \
             author_key = NULL, available_version = NULL, available_repo_id = NULL \
             WHERE id = ?",
            id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        self.source_clients.remove(&id);
        self.job_manager.forget_source(id);
        crate::cache::invalidate_extension_cache(self.ext_cache.as_ref(), &row.name, id).await;
        let profile_dir = kani_core::v8_process::profile_dir_for(&row.name);
        let _ = tokio::fs::remove_dir_all(&profile_dir).await;
        self.invalidate_library();
        self.audit(
            Some(user_id),
            "source.delete",
            Some(&row.name),
            Some(serde_json::json!({ "manga_orphaned": orphaned })),
        )
        .await;

        Ok(())
    }

    pub async fn list_active_source_ids(&self) -> Result<Vec<i64>> {
        Ok(self.sources.active_ids())
    }

    pub async fn toggle_source_enabled(&self, id: i64, enabled: bool) -> Result<()> {
        let name = self.get_source(id).await?.name;
        let _guard = self.lock_source(&name).await;
        self.get_source(id).await?;
        if !enabled {
            sqlx::query!("UPDATE sources SET enabled = 0 WHERE id = ?", id)
                .execute(&self.db)
                .await?;
            self.source_host().retire(id, "source-disabled").await;
            return Ok(());
        }
        let prepared = self.prepare_installed(id, &name).await?;
        sqlx::query!("UPDATE sources SET enabled = 1 WHERE id = ?", id)
            .execute(&self.db)
            .await?;
        self.source_host()
            .record(&prepared.metadata, Some(id), None)
            .await?;
        self.go_live(id, prepared).await
    }

    pub async fn approve_unrestricted_access(&self, id: i64, user_id: UserId) -> Result<()> {
        let name = self.get_source(id).await?.name;
        let _guard = self.lock_source(&name).await;
        let source = self.get_source(id).await?;
        if !source.unrestricted_http {
            return Err(ServiceError::Validation(format!(
                "Source '{name}' does not ask for unrestricted access"
            )));
        }
        sqlx::query!(
            "UPDATE sources SET unrestricted_approved = 1 WHERE id = ?",
            id
        )
        .execute(&self.db)
        .await?;
        self.audit(
            Some(user_id),
            "source.approve_unrestricted",
            Some(&name),
            Some(serde_json::json!({ "version": source.version })),
        )
        .await;
        if !source.enabled {
            return Ok(());
        }
        self.relaunch(id, &name).await
    }

    pub async fn toggle_source_favourite(
        &self,
        user_id: crate::ids::UserId,
        id: i64,
        favourited: bool,
    ) -> Result<()> {
        if favourited {
            sqlx::query!(
                "INSERT OR IGNORE INTO user_favourite_sources (user_id, source_id) \
                 SELECT ?, id FROM sources WHERE id = ? AND deleted_at IS NULL",
                user_id,
                id
            )
            .execute(&self.db)
            .await?;
        } else {
            sqlx::query!(
                "DELETE FROM user_favourite_sources WHERE user_id = ? AND source_id = ?",
                user_id,
                id
            )
            .execute(&self.db)
            .await?;
        }
        Ok(())
    }

    pub async fn favourite_source_ids(
        &self,
        user_id: crate::ids::UserId,
    ) -> Result<std::collections::HashSet<i64>> {
        let ids = sqlx::query_scalar!(
            "SELECT source_id FROM user_favourite_sources WHERE user_id = ?",
            user_id
        )
        .fetch_all(&self.db_read)
        .await?;
        Ok(ids.into_iter().collect())
    }

    /// Returns the base URL of a source, or an empty string if the source has none.
    pub async fn get_source_base_url(&self, id: i64) -> Result<String> {
        Ok(sqlx::query_scalar!(
            "SELECT base_url FROM sources WHERE id = ? AND deleted_at IS NULL",
            id
        )
        .fetch_optional(&self.db_read)
        .await?
        .unwrap_or_default())
    }

    pub async fn get_metadata(&self, id: i64) -> Result<String> {
        self.require_source_active(id).await?;
        let backend = self
            .sources
            .get_backend(id)
            .ok_or_else(|| ServiceError::NotFound(format!("Source {id} not found")))?;

        let result = backend.get_metadata().await.map_err(ServiceError::Core);
        if let Err(e) = &result {
            self.record_source_failure(id, "metadata", e).await;
        }
        result
    }

    /// Fills in the filter defaults an extension declares but the caller left
    /// unset.
    ///
    /// A `default:` is what the source's own UI submits. Sending nothing lets
    /// the site apply its own default instead, so an identical query can come
    /// back in a different order and with a different set.
    async fn with_filter_defaults(
        &self,
        id: i64,
        mut active: Vec<kani_shared::types::ActiveFilter>,
    ) -> Vec<kani_shared::types::ActiveFilter> {
        let defaults = match self.cache.get_filter_defaults(id) {
            Some(cached) => cached,
            None => {
                let Some(backend) = self.sources.get_backend(id) else {
                    return active;
                };
                // Deliberately not `self.get_filter_list`: that records source
                // health, and a local config read is not evidence a source works.
                let Ok((list, _)) = backend.get_filter_list_with_options().await else {
                    return active;
                };
                let defaults: Vec<kani_shared::types::ActiveFilter> = list
                    .filters
                    .into_iter()
                    .filter_map(|def| {
                        def.default_value
                            .map(|state| kani_shared::types::ActiveFilter {
                                filter_name: def.id,
                                state: state.into(),
                            })
                    })
                    .collect();
                self.cache.insert_filter_defaults(id, defaults.clone());
                defaults
            }
        };

        for default in defaults {
            if !active.iter().any(|f| f.filter_name == default.filter_name) {
                active.push(default);
            }
        }
        active
    }

    pub async fn get_popular_manga(
        &self,
        id: i64,
        page: i32,
        page_size: i32,
        filters: Option<String>,
    ) -> Result<String> {
        self.require_source_active(id).await?;
        let filters_key = filters.clone().unwrap_or_default();
        let active_filters: Vec<kani_shared::types::ActiveFilter> = filters
            .as_deref()
            .filter(|s| !s.is_empty())
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let unfiltered = page == 1 && active_filters.is_empty();
        let active_filters = self.with_filter_defaults(id, active_filters).await;
        let sources = self.sources.clone();
        let svc = self.clone();

        self.cache
            .get_or_fetch_popular_manga(id, page, page_size, filters_key, async move {
                let started = std::time::Instant::now();
                let outcome = async {
                    let backend = sources
                        .get_backend(id)
                        .ok_or_else(|| ServiceError::NotFound(format!("Source {id} not found")))?;
                    let result = backend
                        .get_popular_manga(page, page_size, &active_filters)
                        .await?;
                    let answer = serde_json::to_string(&result)
                        .map_err(|e| ServiceError::Core(kani_core::Error::Json(e)))?;
                    if unfiltered && result.manga.is_empty() {
                        return Err(ServiceError::NothingMatched(answer));
                    }
                    Ok(answer)
                }
                .await;
                svc.record_source_call(id, "popular", started, &outcome)
                    .await;
                outcome
            })
            .await
            .or_else(uncached_answer)
    }

    pub async fn search_manga(
        &self,
        id: i64,
        query: &str,
        page: i32,
        page_size: i32,
        filters: Option<String>,
    ) -> Result<String> {
        self.require_source_active(id).await?;
        let filters_key = filters.clone().unwrap_or_default();
        let active_filters: Vec<kani_shared::types::ActiveFilter> = filters
            .as_deref()
            .filter(|s| !s.is_empty())
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let unfiltered = page == 1 && query.trim().is_empty() && active_filters.is_empty();
        let active_filters = self.with_filter_defaults(id, active_filters).await;
        let sources = self.sources.clone();
        let svc = self.clone();
        let q = query.to_string();
        self.cache
            .get_or_fetch_search_results(id, query, page, page_size, filters_key, async move {
                let started = std::time::Instant::now();
                let outcome = async {
                    let backend = sources
                        .get_backend(id)
                        .ok_or_else(|| ServiceError::NotFound(format!("Source {id} not found")))?;
                    let result = backend
                        .search_manga(&q, page, page_size, &active_filters)
                        .await?;
                    let answer = serde_json::to_string(&result)
                        .map_err(|e| ServiceError::Core(kani_core::Error::Json(e)))?;
                    if unfiltered && result.manga.is_empty() {
                        return Err(ServiceError::NothingMatched(answer));
                    }
                    Ok(answer)
                }
                .await;
                svc.record_source_call(id, "search", started, &outcome)
                    .await;
                outcome
            })
            .await
            .or_else(uncached_answer)
    }

    pub async fn get_filter_list(&self, id: i64) -> Result<kani_core::WitFilterList> {
        self.require_source_active(id).await?;
        let backend = self
            .sources
            .get_backend(id)
            .ok_or_else(|| ServiceError::NotFound(format!("Source {id} not found")))?;
        let (mut filter_list, fetched_defs_json) =
            match backend.get_filter_list_with_options().await {
                Ok(pair) => pair,
                Err(e) => {
                    let e = ServiceError::Core(e);
                    self.record_source_failure(id, "filters", &e).await;
                    return Err(e);
                }
            };
        if let Ok(defs) = kani_shared::serde_json::from_str::<Vec<kani_shared::FilterFetchDef>>(
            &fetched_defs_json,
        ) {
            filter_list = self.inject_fetched_options(id, filter_list, &defs).await;
        }
        Ok(filter_list)
    }

    async fn inject_fetched_options(
        &self,
        source_id: i64,
        mut filter_list: kani_core::WitFilterList,
        defs: &[kani_shared::FilterFetchDef],
    ) -> kani_core::WitFilterList {
        let (base_url, unrestricted_http) = sqlx::query!(
            "SELECT base_url, unrestricted_http AS \"unrestricted_http: bool\" \
             FROM sources WHERE id = ?",
            source_id
        )
        .fetch_optional(&self.db_read)
        .await
        .ok()
        .flatten()
        .map(|r| (r.base_url, r.unrestricted_http))
        .unwrap_or_default();

        for def in defs {
            let options = resolve_option_set(
                &*self.ext_cache,
                &self.smart_client,
                source_id,
                &base_url,
                unrestricted_http,
                def,
            )
            .await;
            let Some(options) = options else { continue };

            if let Some(filter) = filter_list
                .filters
                .iter_mut()
                .find(|f| f.id == def.filter_id)
            {
                filter.options = options
                    .into_iter()
                    .map(
                        |(name, value)| kani_core::wasm::kani::extension::types::FilterOption {
                            filter_name: def.filter_id.clone(),
                            name,
                            value,
                        },
                    )
                    .collect();
            }
        }
        filter_list
    }

    pub async fn get_source_url(&self, id: i64, manga_id: &str) -> Result<String> {
        self.require_source_active(id).await?;
        let backend = self
            .sources
            .get_backend(id)
            .ok_or_else(|| ServiceError::NotFound(format!("Source {id} not found")))?;
        backend
            .get_source_url(manga_id)
            .await
            .map_err(ServiceError::Core)
    }

    pub async fn get_manga_details(&self, id: i64, manga_id: &str) -> Result<String> {
        self.require_source_active(id).await?;
        let sources = self.sources.clone();
        let manga_id_d = manga_id.to_string();

        let svc = self.clone();

        self.cache
            .get_or_fetch_manga_details(id, &manga_id_d.clone(), async move {
                let started = std::time::Instant::now();
                let outcome = async {
                    let backend = sources
                        .get_backend(id)
                        .ok_or_else(|| ServiceError::NotFound(format!("Source {id} not found")))?;
                    let result = backend.get_manga_details(&manga_id_d).await?;
                    serde_json::to_string(&convert_to_shared_manga_info(result))
                        .map_err(|e| ServiceError::Core(kani_core::Error::Json(e)))
                }
                .await;
                svc.record_source_call(id, "details", started, &outcome)
                    .await;
                outcome
            })
            .await
            .map_err(unwrap_cache_err)
    }

    pub async fn get_pages(&self, id: i64, manga_id: &str, chapter_id: &str) -> Result<String> {
        self.require_source_active(id).await?;
        let sources = self.sources.clone();
        let svc = self.clone();
        let manga_id_d = manga_id.to_string();
        let chapter_id_d = chapter_id.to_string();

        self.cache
            .get_or_fetch_pages(id, &manga_id_d.clone(), &chapter_id_d.clone(), async move {
                let started = std::time::Instant::now();
                let outcome = async {
                    let backend = sources
                        .get_backend(id)
                        .ok_or_else(|| ServiceError::NotFound(format!("Source {id} not found")))?;
                    let result = backend.get_pages(&manga_id_d, &chapter_id_d).await?;
                    serde_json::to_string(&result)
                        .map_err(|e| ServiceError::Core(kani_core::Error::Json(e)))
                }
                .await;
                svc.record_source_call(id, "pages", started, &outcome).await;
                outcome
            })
            .await
            .map_err(unwrap_cache_err)
    }

    pub async fn get_chapter_list_paged(
        &self,
        id: i64,
        manga_id: &str,
        page: i32,
        page_size: i32,
        sort: Option<String>,
    ) -> Result<String> {
        self.require_source_active(id).await?;
        let sources = self.sources.clone();
        let svc = self.clone();
        let manga_id_d = manga_id.to_string();
        let sort_key = sort.clone().unwrap_or_default();

        self.cache
            .get_or_fetch_chapter_list(
                id,
                &manga_id_d.clone(),
                page,
                page_size,
                &sort_key,
                async move {
                    let started = std::time::Instant::now();
                    let outcome = async {
                        let backend = sources.get_backend(id).ok_or_else(|| {
                            ServiceError::NotFound(format!("Source {id} not found"))
                        })?;
                        let result = backend
                            .get_chapter_list(&manga_id_d, page, Some(page_size), sort)
                            .await?;
                        let answer = serde_json::to_string(&result)
                            .map_err(|e| ServiceError::Core(kani_core::Error::Json(e)))?;
                        if page == 1 && result.chapters.is_empty() {
                            return Err(ServiceError::NothingMatched(answer));
                        }
                        Ok(answer)
                    }
                    .await;
                    if !matches!(outcome, Err(ServiceError::NothingMatched(_)))
                        || svc.has_listed_chapters(id, &manga_id_d).await
                    {
                        svc.record_source_call(id, "chapters", started, &outcome)
                            .await;
                    }
                    outcome
                },
            )
            .await
            .or_else(uncached_answer)
    }

    pub async fn get_chapter_sort_list(
        &self,
        id: i64,
    ) -> Result<Vec<kani_shared::types::SortOption>> {
        self.require_source_active(id).await?;
        let backend = self
            .sources
            .get_backend(id)
            .ok_or_else(|| ServiceError::NotFound(format!("Source {id} not found")))?;
        let wit_opts = backend.get_chapter_sort_list().await?;
        Ok(wit_opts
            .into_iter()
            .map(|o| kani_shared::types::SortOption {
                id: o.id,
                name: o.name,
            })
            .collect())
    }

    pub(super) async fn require_source_active(&self, id: i64) -> Result<()> {
        if self.sources.contains_key(id) {
            return Ok(());
        }
        let row = sqlx::query!(
            "SELECT s.name, s.load_error, st.status AS \"status!: String\" \
             FROM sources s JOIN source_status st ON st.id = s.id \
             WHERE s.id = ? AND s.deleted_at IS NULL",
            id
        )
        .fetch_optional(&self.db_read)
        .await?
        .ok_or_else(|| ServiceError::NotFound(format!("Source {id} not found")))?;
        if matches!(row.status.as_str(), "off" | "needs_approval") {
            return Err(ServiceError::SourceDisabled(id));
        }
        Err(ServiceError::NotFound(format!(
            "Source '{}' is not loaded: {}",
            row.name,
            row.load_error
                .as_deref()
                .unwrap_or("reload it from its settings")
        )))
    }

    pub async fn global_search(
        &self,
        user_id: crate::ids::UserId,
        query: &str,
        scope: SearchScope,
        page: i32,
        page_size: i32,
    ) -> Result<Vec<GlobalSearchResult>> {
        let favourites = self.favourite_source_ids(user_id).await?;

        let ids_to_search: IndexMap<i64, String> = sqlx::query!(
            "SELECT s.id, s.name FROM sources s JOIN source_status st ON st.id = s.id \
             WHERE st.status IN ('on', 'failed')"
        )
        .fetch_all(&self.db_read)
        .await?
        .into_iter()
        .filter(|r| match &scope {
            SearchScope::Sources(ids) => ids.contains(&r.id),
            SearchScope::FavouritedOnly => favourites.contains(&r.id),
            SearchScope::AllEnabled => true,
        })
        .map(|r| (r.id, r.name))
        .collect();

        let per_source_timeout =
            u64::try_from(self.settings.read().await.global_search_timeout_secs)
                .map(std::time::Duration::from_secs)
                .unwrap_or(DEFAULT_GLOBAL_SEARCH_TIMEOUT)
                .max(std::time::Duration::from_secs(1));

        let tasks: Vec<_> = ids_to_search
            .iter()
            .map(|(&source_id, source_name)| {
                let state = self.clone();
                let q = query.to_string();
                let source_name = source_name.clone();

                tokio::spawn(async move {
                    // One unresponsive source must not hold the whole aggregate hostage for the
                    // client's full timeout. Every other source has already answered; this one
                    // reports as failed and the results ship.
                    let result = match tokio::time::timeout(
                        per_source_timeout,
                        state.search_manga(source_id, &q, page, page_size, None),
                    )
                    .await
                    {
                        Ok(r) => r,
                        Err(_) => {
                            let late = ServiceError::Internal(format!(
                                "Source {source_id} did not answer within {}s",
                                per_source_timeout.as_secs()
                            ));
                            state
                                .record_source_failure(source_id, "search", &late)
                                .await;
                            Err(late)
                        }
                    };
                    (source_id, source_name, result)
                })
            })
            .collect();

        let outcomes = futures::future::join_all(tasks).await;

        let mut per_source_results: Vec<GlobalSearchResult> = Vec::new();

        for outcome in outcomes {
            match outcome {
                Ok((source_id, source_name, Ok(json))) => {
                    match serde_json::from_str::<MangaList>(&json) {
                        Ok(manga_list) => {
                            per_source_results.push(GlobalSearchResult {
                                source_id,
                                source_name,
                                has_next_page: manga_list.has_next_page,
                                manga: manga_list.manga,
                                error: None,
                            });
                        }
                        Err(e) => {
                            tracing::warn!("Failed to parse results for source {source_id}: {e}");
                            return Err(ServiceError::Core(kani_core::Error::Json(e)));
                        }
                    }
                }
                Ok((source_id, _, Err(e))) => {
                    tracing::warn!("Search failed for source {source_id}: {e}");
                    per_source_results.push(GlobalSearchResult {
                        source_id,
                        source_name: ids_to_search.get(&source_id).cloned().unwrap_or_default(),
                        has_next_page: false,
                        manga: vec![],
                        error: Some(e.to_string()),
                    });
                }
                Err(join_err) => {
                    tracing::error!("Task panicked: {join_err}");
                }
            }
        }

        Ok(per_source_results)
    }

    pub async fn get_source_health(&self) -> Result<Vec<SourceHealthRow>> {
        let rows = sqlx::query_as::<_, SourceHealthRow>(
            r#"SELECT
                s.id AS source_id,
                s.name AS source_name,
                sh.last_success_at,
                sh.last_error_at,
                COALESCE(sh.consecutive_error_count, 0) AS consecutive_error_count,
                sh.avg_response_ms,
                sh.last_error_operation,
                sh.last_error_kind,
                sh.last_error_message,
                sh.last_error_address
            FROM sources s
            LEFT JOIN source_health sh ON sh.source_id = s.id
            WHERE s.deleted_at IS NULL
            ORDER BY s.name"#,
        )
        .fetch_all(&self.db_read)
        .await?;
        Ok(rows)
    }

    /// Records health for a call whose result we already have.
    ///
    /// All source operations must report through this path to keep health complete.
    /// Records health for a call whose result we already have.
    ///
    /// All source operations must report through this path to keep health complete.
    pub(crate) async fn record_source_call<T>(
        &self,
        source_id: i64,
        operation: &str,
        started: std::time::Instant,
        result: &Result<T>,
    ) {
        match result {
            Ok(_) => {
                self.record_source_success(source_id, started.elapsed().as_millis() as u64)
                    .await
            }
            Err(e) => self.record_source_failure(source_id, operation, e).await,
        }
    }

    async fn has_listed_chapters(&self, source_id: i64, source_manga_id: &str) -> bool {
        sqlx::query_scalar!(
            r#"SELECT EXISTS(
                   SELECT 1 FROM manga m JOIN chapters c ON c.manga_id = m.id
                   WHERE m.source_id = ? AND m.source_manga_id = ? AND m.chapters_listed
                     AND m.deleted_at IS NULL) AS "had!: bool""#,
            source_id,
            source_manga_id
        )
        .fetch_one(&self.db_read)
        .await
        .unwrap_or(false)
    }

    pub(crate) async fn record_source_success(&self, source_id: i64, elapsed_ms: u64) {
        let ms = elapsed_ms as f64;
        let _ = sqlx::query(
            r#"INSERT INTO source_health (source_id, last_success_at, consecutive_error_count, avg_response_ms)
               VALUES (?, datetime('now'), 0, ?)
               ON CONFLICT(source_id) DO UPDATE SET
                 last_success_at = datetime('now'),
                 consecutive_error_count = 0,
                 avg_response_ms = CASE
                   WHEN avg_response_ms IS NULL THEN excluded.avg_response_ms
                   ELSE (avg_response_ms * 0.8 + excluded.avg_response_ms * 0.2)
                 END"#,
        )
        .bind(source_id)
        .bind(ms)
        .execute(&self.db)
        .await;
    }

    pub(crate) async fn record_source_failure(
        &self,
        source_id: i64,
        operation: &str,
        error: &ServiceError,
    ) {
        let SourceFailure {
            kind,
            message,
            address,
        } = error.source_failure();
        let message = message.map(|m| m.chars().take(500).collect::<String>());
        let _ = sqlx::query!(
            "INSERT INTO source_health (source_id, last_error_at, consecutive_error_count, \
                 last_error_operation, last_error_kind, last_error_message, last_error_address) \
             VALUES (?, datetime('now'), 1, ?, ?, ?, ?) \
             ON CONFLICT(source_id) DO UPDATE SET \
                 last_error_at = excluded.last_error_at, \
                 consecutive_error_count = consecutive_error_count + 1, \
                 last_error_operation = excluded.last_error_operation, \
                 last_error_kind = excluded.last_error_kind, \
                 last_error_message = excluded.last_error_message, \
                 last_error_address = excluded.last_error_address",
            source_id,
            operation,
            kind,
            message,
            address
        )
        .execute(&self.db)
        .await;
    }

    pub async fn reload_source(&self, id: i64) -> Result<()> {
        let name = self.get_source(id).await?.name;
        let _guard = self.lock_source(&name).await;
        self.get_source(id).await?;
        self.relaunch(id, &name).await?;
        tracing::info!("Reloaded extension {id} ({name})");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::resolve_option_set;
    use kani_core::cache::{CacheBackend, InMemoryCache};
    use kani_shared::FilterFetchDef;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    fn make_def(cache_key: Option<&str>) -> FilterFetchDef {
        FilterFetchDef {
            filter_id: "genre".to_string(),
            option_set_name: "genres".to_string(),
            route: "https://example.invalid/api/genres".to_string(),
            response_type: "json".to_string(),
            container: None,
            fields: BTreeMap::new(),
            nsfw_field: None,
            cache_key: cache_key.map(str::to_owned),
            cache_ttl: 600,
        }
    }

    #[tokio::test]
    async fn resolve_option_set_returns_cached_values_without_network_call() {
        let cache = Arc::new(InMemoryCache::new());
        let client = kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true);

        let options: Vec<(String, String)> = vec![
            ("Action".to_string(), "action".to_string()),
            ("Comedy".to_string(), "comedy".to_string()),
        ];
        let bytes = kani_shared::serde_json::to_vec(&options).unwrap();
        cache
            .put(
                "fetched_opts:1",
                "genres-v1",
                bytes,
                std::time::Duration::from_secs(600),
            )
            .await;

        let def = make_def(Some("genres-v1"));
        let result =
            resolve_option_set(&*cache, &client, 1, "https://example.invalid", false, &def).await;

        let result = result.expect("cache hit must return Some");
        assert_eq!(result.len(), 2);
        assert_eq!(result[0], ("Action".to_string(), "action".to_string()));
        assert_eq!(result[1], ("Comedy".to_string(), "comedy".to_string()));
    }

    #[tokio::test]
    async fn resolve_option_set_returns_none_on_network_failure() {
        let cache = Arc::new(InMemoryCache::new());
        let client = kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true)
            .with_timings(kani_core::http::Timings {
                retry_base_delay: std::time::Duration::from_millis(1),
                retry_jitter: std::time::Duration::ZERO,
                ..Default::default()
            });
        let def = make_def(None);
        let result =
            resolve_option_set(&*cache, &client, 1, "https://example.invalid", false, &def).await;
        assert!(
            result.is_none(),
            "unreachable URL must return None (no cache, fetch fails)"
        );
    }

    #[tokio::test]
    async fn a_failed_option_set_fetch_does_not_write_the_cache() {
        use kani_shared_test::origin::{Response, TestOrigin};
        let origin = TestOrigin::start().await;
        origin.set("/genres", Response::status(500));

        let cache = Arc::new(InMemoryCache::new());
        let client = kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true);
        let mut def = make_def(Some("genres-v1"));
        def.route = origin.url("/genres");

        let result = resolve_option_set(&*cache, &client, 1, &origin.base(), true, &def).await;
        assert!(result.is_none(), "a 500 fetch returns None");
        assert!(
            cache.get("fetched_opts:1", "genres-v1").await.is_none(),
            "a failed fetch must leave the cache empty so the next call re-fetches"
        );
    }

    #[tokio::test]
    async fn a_declared_option_set_cache_ttl_is_honoured() {
        use kani_shared_test::origin::{Response, TestOrigin};
        let origin = TestOrigin::start().await;
        origin.set(
            "/genres",
            Response::json(r#"[{"name":"Action","value":"action"}]"#),
        );

        let cache = Arc::new(InMemoryCache::new());
        let client = kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true);
        let mut def = make_def(Some("genres-v1"));
        def.route = origin.url("/genres");
        def.cache_ttl = 1;

        let first = resolve_option_set(&*cache, &client, 1, &origin.base(), true, &def).await;
        assert_eq!(first.expect("first fetch succeeds").len(), 1);
        assert_eq!(origin.hits("/genres"), 1);

        let cached = resolve_option_set(&*cache, &client, 1, &origin.base(), true, &def).await;
        assert_eq!(cached.expect("cache hit").len(), 1);
        assert_eq!(
            origin.hits("/genres"),
            1,
            "within the declared TTL the cache is honoured, no re-fetch"
        );

        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        let refetched = resolve_option_set(&*cache, &client, 1, &origin.base(), true, &def).await;
        assert_eq!(refetched.expect("re-fetch succeeds").len(), 1);
        assert_eq!(
            origin.hits("/genres"),
            2,
            "once the declared TTL elapses the value is re-fetched"
        );
    }
}
