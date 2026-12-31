use serde::{Deserialize, Serialize};

use kani_core::http::SmartResponse;

use crate::{
    events::AppEvent,
    models::{BlockedRepo, RepoRow},
    source::signing,
};

use super::activation::Origin;
use super::{AppService, Result, ServiceError};
use crate::ids::UserId;
use kani_core::file_storage::ArtifactFormat;

#[derive(Debug, Clone, Default)]
pub struct Installer {
    pub user_id: Option<UserId>,
    pub confirm_author: Option<String>,
}

impl From<Option<UserId>> for Installer {
    fn from(user_id: Option<UserId>) -> Self {
        Self {
            user_id,
            confirm_author: None,
        }
    }
}

#[derive(Default)]
struct InstallRequest<'a> {
    existing_id: Option<i64>,
    expected_id: Option<&'a str>,
    updating: Option<&'a str>,
    repo_url: Option<String>,
    author_key: Option<String>,
    by: Installer,
}

const UNSIGNED: &str = "unsigned";

const MAX_INDEX_BYTES: usize = 1024 * 1024;
const MAX_ARTIFACT_BYTES: usize = 10 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RepoIndex {
    pub name: String,
    pub maintainer_key: String,
    pub extensions: Vec<RepoExtensionEntry>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct RepoExtensionEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub format: String,
    pub sha256: String,
    pub signature: String,
    pub author_key: String,
    pub min_kani_version: Option<String>,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nsfw: bool,
}

#[derive(Debug)]
pub enum RepoAddResult {
    Added {
        id: i64,
        name: String,
    },
    ConfirmationRequired {
        fingerprint: String,
        repo_url: String,
    },
    KeyChanged {
        old_fingerprint: String,
        new_fingerprint: String,
        repo_url: String,
    },
}

impl AppService {
    pub async fn list_repos(&self) -> Result<Vec<RepoRow>> {
        let rows = sqlx::query_as!(
            RepoRow,
            r#"SELECT id as "id!", url, name, maintainer_key, trusted_level, last_refreshed_at, index_cache, created_at, index_sig FROM repo_trust ORDER BY name"#
        )
        .fetch_all(&self.db_read)
        .await?;
        Ok(rows)
    }

    pub async fn get_repo(&self, id: i64) -> Result<RepoRow> {
        sqlx::query_as!(
            RepoRow,
            r#"SELECT id as "id!", url, name, maintainer_key, trusted_level, last_refreshed_at, index_cache, created_at, index_sig FROM repo_trust WHERE id = ?"#,
            id
        )
        .fetch_optional(&self.db_read)
        .await?
        .ok_or_else(|| ServiceError::NotFound(format!("Repository {id} not found")))
    }

    pub async fn add_repo(
        &self,
        url: &str,
        confirm_fingerprint: Option<&str>,
        user_id: Option<crate::ids::UserId>,
    ) -> Result<RepoAddResult> {
        let address = repo_address(url);
        kani_core::network::require_http_url(&address).map_err(ServiceError::Validation)?;
        let known = sqlx::query!(r#"SELECT id as "id!", url, maintainer_key FROM repo_trust"#)
            .fetch_all(&self.db_read)
            .await?;
        let existing = known
            .into_iter()
            .find(|repo| repo_address(&repo.url) == address);
        let url = existing.as_ref().map_or(address.as_str(), |repo| &repo.url);
        self.check_repo_blocked(url).await?;

        let (index, index_text, index_sig) = self.fetch_and_verify_index(url).await?;
        let new_key = index.maintainer_key.clone();
        let new_fp = fingerprint_from_b64(&new_key).map_err(ServiceError::Validation)?;

        if let Some(row) = &existing {
            let key_changed = row.maintainer_key != new_key;
            let old_fp =
                fingerprint_from_b64(&row.maintainer_key).map_err(ServiceError::Validation)?;
            if key_changed && confirm_fingerprint != Some(new_fp.as_str()) {
                return Ok(RepoAddResult::KeyChanged {
                    old_fingerprint: old_fp,
                    new_fingerprint: new_fp,
                    repo_url: url.to_string(),
                });
            }
            let name = index.name.clone();
            sqlx::query!(
                "UPDATE repo_trust SET name = ?, maintainer_key = ?, \
                 last_refreshed_at = datetime('now'), index_cache = ?, index_sig = ? WHERE id = ?",
                name,
                new_key,
                index_text,
                index_sig,
                row.id
            )
            .execute(&self.db)
            .await?;
            if key_changed {
                let details =
                    serde_json::json!({ "old_fingerprint": old_fp, "new_fingerprint": new_fp });
                self.audit(user_id, "repo.key_change", Some(url), Some(details))
                    .await;
            } else {
                self.audit(user_id, "repo.refresh", Some(url), None).await;
            }
            self.relate_installed(row.id, url, &index).await?;
            return Ok(RepoAddResult::Added { id: row.id, name });
        }

        if let Some(fp) = confirm_fingerprint {
            if fp != new_fp {
                return Ok(RepoAddResult::ConfirmationRequired {
                    fingerprint: new_fp,
                    repo_url: url.to_string(),
                });
            }
            let name = index.name.clone();
            let id = sqlx::query_scalar!(
                "INSERT INTO repo_trust (url, name, maintainer_key, index_cache, index_sig) \
                 VALUES (?, ?, ?, ?, ?) RETURNING id",
                url,
                name,
                new_key,
                index_text,
                index_sig
            )
            .fetch_one(&self.db)
            .await?;
            self.audit(
                user_id,
                "repo.trust",
                Some(url),
                Some(serde_json::json!({ "fingerprint": new_fp })),
            )
            .await;
            self.relate_installed(id, url, &index).await?;
            Ok(RepoAddResult::Added { id, name })
        } else {
            Ok(RepoAddResult::ConfirmationRequired {
                fingerprint: new_fp,
                repo_url: url.to_string(),
            })
        }
    }

    pub async fn refresh_repo(&self, id: i64, user_id: Option<crate::ids::UserId>) -> Result<()> {
        let repo = self.get_repo(id).await?;
        self.check_repo_blocked(&repo.url).await?;

        let base = repo.url.trim_end_matches('/');
        let index_url = format!("{base}/index.json");

        let index_resp = if verified_index(&repo).is_ok() {
            self.proxy_client
                .safe_get_conditional(&index_url, None)
                .await
        } else {
            self.proxy_client.safe_get(&index_url, None).await
        }
        .map_err(|e| ServiceError::Internal(format!("Failed to fetch index.json: {e}")))?;

        let index = if matches!(index_resp, SmartResponse::NotModified { .. }) {
            sqlx::query!(
                "UPDATE repo_trust SET last_refreshed_at = datetime('now') WHERE id = ?",
                id
            )
            .execute(&self.db)
            .await?;
            verified_index(&repo)?
        } else {
            let index_bytes = index_resp
                .bytes_limited(MAX_INDEX_BYTES)
                .await
                .map_err(|e| ServiceError::Internal(format!("Failed to read index.json: {e}")))?
                .to_vec();
            let sig_url = format!("{base}/index.json.sig");
            let sig_raw = self
                .proxy_client
                .safe_get(&sig_url, None)
                .await
                .map_err(|e| {
                    ServiceError::Internal(format!("Failed to fetch index.json.sig: {e}"))
                })?
                .bytes_limited(512)
                .await
                .map_err(|e| {
                    ServiceError::Internal(format!("Failed to read index.json.sig: {e}"))
                })?;
            let sig_b64 = std::str::from_utf8(&sig_raw)
                .map_err(|_| {
                    ServiceError::Validation("index.json.sig is not valid UTF-8".to_string())
                })?
                .trim()
                .to_string();

            let index_text = String::from_utf8(index_bytes)
                .map_err(|_| ServiceError::Validation("index.json is not UTF-8".to_string()))?;
            let parsed = verify_index(&index_text, &sig_b64, &repo.maintainer_key).map_err(|e| {
                ServiceError::Validation(format!(
                    "{e} — if the maintainer key changed, re-add the repo to confirm the new key."
                ))
            })?;
            sqlx::query!(
                "UPDATE repo_trust SET name = ?, last_refreshed_at = datetime('now'), \
                 index_cache = ?, index_sig = ? WHERE id = ?",
                parsed.name,
                index_text,
                sig_b64,
                id
            )
            .execute(&self.db)
            .await?;

            parsed
        };

        if user_id.is_some() {
            self.audit(user_id, "repo.refresh", Some(&repo.url), None)
                .await;
        }
        self.relate_installed(id, &repo.url, &index).await?;
        let _ = self.refresh_tx.send(AppEvent::RepoRefreshed {
            repo_id: id,
            repo_name: index.name.clone(),
        });

        Ok(())
    }

    pub async fn refresh_all_repos(&self) -> Result<Vec<String>> {
        let mut failures = Vec::new();
        for repo in self.list_repos().await? {
            match self.refresh_repo(repo.id, None).await {
                Ok(()) | Err(ServiceError::Forbidden(_)) => {}
                Err(e) => {
                    tracing::warn!("Could not check repository {}: {e}", repo.url);
                    failures.push(format!("{}: {e}", repo.name));
                }
            }
        }
        Ok(failures)
    }

    async fn relate_installed(&self, repo_id: i64, url: &str, index: &RepoIndex) -> Result<()> {
        let installed = sqlx::query!(
            "SELECT id AS \"id!\", name, version, origin_repo, author_key, available_version, \
             available_repo_id FROM sources WHERE deleted_at IS NULL"
        )
        .fetch_all(&self.db)
        .await?;
        let address = repo_address(url);
        for source in installed {
            if let Some(origin) = &source.origin_repo
                && repo_address(origin) != address
            {
                continue;
            }
            let entry = index.extensions.iter().find(|e| e.id == source.name);
            if let Some(entry) = entry
                && source.author_key.is_none()
            {
                let _guard = self.lock_source(&source.name).await;
                if source.origin_repo.is_some() || self.is_installed_artifact(entry).await {
                    sqlx::query!(
                        "UPDATE sources SET origin_repo = ?, author_key = ? \
                         WHERE id = ? AND author_key IS NULL AND origin_repo IS ? \
                         AND deleted_at IS NULL",
                        url,
                        entry.author_key,
                        source.id,
                        source.origin_repo
                    )
                    .execute(&self.db)
                    .await?;
                }
            }

            let Some(update) = entry.filter(|e| is_newer_version(&e.version, &source.version))
            else {
                sqlx::query!(
                    "UPDATE sources SET available_version = NULL, available_repo_id = NULL \
                     WHERE id = ? AND available_repo_id = ?",
                    source.id,
                    repo_id
                )
                .execute(&self.db)
                .await?;
                continue;
            };
            let known = source.available_version.as_deref();
            if source.available_repo_id != Some(repo_id)
                && known.is_some_and(|known| !is_newer_version(&update.version, known))
            {
                continue;
            }
            sqlx::query!(
                "UPDATE sources SET available_version = ?, available_repo_id = ? \
                 WHERE id = ? AND version = ?",
                update.version,
                repo_id,
                source.id,
                source.version
            )
            .execute(&self.db)
            .await?;
            if known != Some(update.version.as_str()) {
                let _ = self.refresh_tx.send(AppEvent::UpdateAvailable {
                    source_id: source.id,
                    source_name: update.name.clone(),
                    installed_version: source.version,
                    available_version: update.version.clone(),
                    repo_id,
                });
            }
        }
        Ok(())
    }

    async fn is_installed_artifact(&self, entry: &RepoExtensionEntry) -> bool {
        let dir = self.settings.read().await.wasm_storage_path.clone();
        tokio::fs::read(dir.join(format!("{}.{}", entry.id, entry.format)))
            .await
            .is_ok_and(|bytes| signing::verify_sha256(&bytes, &entry.sha256).is_ok())
    }

    pub async fn remove_repo(&self, id: i64, user_id: Option<crate::ids::UserId>) -> Result<()> {
        let repo = self.get_repo(id).await?;
        let mut tx = self.db.begin().await?;
        sqlx::query!("DELETE FROM repo_trust WHERE id = ?", id)
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            "UPDATE sources SET available_version = NULL, available_repo_id = NULL \
             WHERE available_repo_id = ?",
            id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.audit(user_id, "repo.remove", Some(&repo.url), None)
            .await;
        Ok(())
    }

    pub async fn list_repo_extensions(&self, id: i64) -> Result<Vec<RepoExtensionEntry>> {
        let (_, index) = self.signed_index(id).await?;
        Ok(index.extensions)
    }

    async fn signed_index(&self, id: i64) -> Result<(RepoRow, RepoIndex)> {
        let mut repo = self.get_repo(id).await?;
        if repo.index_sig.is_none() {
            self.refresh_repo(id, None).await?;
            repo = self.get_repo(id).await?;
        }
        let index = verified_index(&repo)?;
        Ok((repo, index))
    }

    pub async fn install_source_from_repo(
        &self,
        repo_id: i64,
        extension_id: &str,
        by: impl Into<Installer>,
    ) -> Result<i64> {
        self.install_or_update_from_repo(repo_id, extension_id, None, by.into())
            .await
    }

    pub async fn update_source_from_repo(
        &self,
        repo_id: i64,
        extension_id: &str,
        existing_source_id: i64,
        by: impl Into<Installer>,
    ) -> Result<()> {
        self.install_or_update_from_repo(
            repo_id,
            extension_id,
            Some(existing_source_id),
            by.into(),
        )
        .await?;
        Ok(())
    }

    pub async fn list_blocked_repos(&self) -> Result<Vec<BlockedRepo>> {
        let rows = sqlx::query_as!(
            BlockedRepo,
            r#"SELECT id as "id!", url, reason, created_at FROM blocked_repos ORDER BY url"#
        )
        .fetch_all(&self.db_read)
        .await?;
        Ok(rows)
    }

    pub async fn block_repo(
        &self,
        url: &str,
        reason: &str,
        user_id: Option<crate::ids::UserId>,
    ) -> Result<()> {
        let url = repo_address(url);
        sqlx::query!(
            "INSERT INTO blocked_repos (url, reason) VALUES (?, ?) \
             ON CONFLICT(url) DO UPDATE SET reason = excluded.reason",
            url,
            reason
        )
        .execute(&self.db)
        .await?;
        self.audit(
            user_id,
            "repo.block",
            Some(&url),
            Some(serde_json::json!({ "reason": reason })),
        )
        .await;
        Ok(())
    }

    pub async fn delete_blocked_repo(
        &self,
        id: i64,
        user_id: Option<crate::ids::UserId>,
    ) -> Result<()> {
        let url = sqlx::query_scalar!(r#"SELECT url FROM blocked_repos WHERE id = ?"#, id)
            .fetch_optional(&self.db_read)
            .await?
            .ok_or_else(|| ServiceError::NotFound(format!("Blocked repo {id} not found")))?;
        let address = repo_address(&url);
        for blocked in self.list_blocked_repos().await? {
            if repo_address(&blocked.url) == address {
                sqlx::query!("DELETE FROM blocked_repos WHERE id = ?", blocked.id)
                    .execute(&self.db)
                    .await?;
            }
        }
        self.audit(user_id, "repo.unblock", Some(&url), None).await;
        Ok(())
    }

    pub async fn bootstrap_official_repo(&self, url: &str, maintainer_key_b64: &str) -> Result<()> {
        let address = repo_address(url);
        if self
            .list_repos()
            .await?
            .iter()
            .any(|repo| repo.trusted_level == "official" && repo_address(&repo.url) == address)
        {
            return Ok(());
        }

        let fp = fingerprint_from_b64(maintainer_key_b64).map_err(ServiceError::Validation)?;

        match self.add_repo(url, Some(&fp), None).await? {
            RepoAddResult::Added { id, .. } => {
                sqlx::query!(
                    "UPDATE repo_trust SET trusted_level = 'official' WHERE id = ?",
                    id
                )
                .execute(&self.db)
                .await?;
                tracing::info!("Bootstrapped official repo: {url}");
            }
            RepoAddResult::ConfirmationRequired { fingerprint, .. } => {
                tracing::warn!(
                    "Official repo bootstrap skipped: key mismatch (expected {fp}, fetched {fingerprint})"
                );
            }
            RepoAddResult::KeyChanged {
                new_fingerprint, ..
            } => {
                tracing::warn!(
                    "Official repo bootstrap skipped: key changed since last trust \
                     (expected {fp}, fetched {new_fingerprint})"
                );
            }
        }

        Ok(())
    }

    async fn check_repo_blocked(&self, url: &str) -> Result<()> {
        let address = repo_address(url);
        let blocked = self
            .list_blocked_repos()
            .await?
            .into_iter()
            .find(|blocked| repo_address(&blocked.url) == address);
        if let Some(blocked) = blocked {
            return Err(ServiceError::Forbidden(format!(
                "Repository is blocked: {}",
                blocked.reason
            )));
        }
        Ok(())
    }

    async fn fetch_and_verify_index(&self, repo_url: &str) -> Result<(RepoIndex, String, String)> {
        let base = repo_url.trim_end_matches('/');
        let index_url = format!("{base}/index.json");
        let sig_url = format!("{base}/index.json.sig");

        let index_bytes = self
            .proxy_client
            .safe_get(&index_url, None)
            .await
            .map_err(|e| ServiceError::Internal(format!("Failed to fetch index.json: {e}")))?
            .bytes_limited(MAX_INDEX_BYTES)
            .await
            .map_err(|e| ServiceError::Internal(format!("Failed to read index.json: {e}")))?
            .to_vec();

        let claimed_key = serde_json::from_slice::<serde_json::Value>(&index_bytes)
            .ok()
            .and_then(|v| v.get("maintainer_key")?.as_str().map(str::to_string))
            .ok_or_else(|| {
                ServiceError::Validation("index.json has no maintainer_key".to_string())
            })?;

        let sig_raw = self
            .proxy_client
            .safe_get(&sig_url, None)
            .await
            .map_err(|e| ServiceError::Internal(format!("Failed to fetch index.json.sig: {e}")))?
            .bytes_limited(512)
            .await
            .map_err(|e| ServiceError::Internal(format!("Failed to read index.json.sig: {e}")))?;
        let sig_b64 = std::str::from_utf8(&sig_raw)
            .map_err(|_| ServiceError::Validation("index.json.sig is not valid UTF-8".to_string()))?
            .trim()
            .to_string();

        signing::verify_artifact(&index_bytes, &claimed_key, &sig_b64)
            .map_err(|e| ServiceError::Validation(format!("Index signature invalid: {e}")))?;
        let index_text = String::from_utf8(index_bytes)
            .map_err(|_| ServiceError::Validation("index.json is not UTF-8".to_string()))?;
        let index: RepoIndex = serde_json::from_str(&index_text)
            .map_err(|e| ServiceError::Validation(format!("Invalid index.json: {e}")))?;

        Ok((index, index_text, sig_b64))
    }

    async fn install_or_update_from_repo(
        &self,
        repo_id: i64,
        extension_id: &str,
        existing_source_id: Option<i64>,
        by: Installer,
    ) -> Result<i64> {
        let repo = self.get_repo(repo_id).await?;
        self.check_repo_blocked(&repo.url).await?;

        let (repo, index) = self.signed_index(repo.id).await?;
        let entry = index
            .extensions
            .iter()
            .find(|e| e.id == extension_id)
            .ok_or_else(|| {
                ServiceError::NotFound(format!(
                    "Extension '{extension_id}' not found in repository"
                ))
            })?
            .clone();

        crate::install_gating::check_min_kani_version(
            entry.min_kani_version.as_deref(),
            env!("CARGO_PKG_VERSION"),
        )
        .map_err(ServiceError::Validation)?;

        let artifact_url = resolve_url(&repo.url, &entry.url);
        // The repo is the trust anchor; its artifacts must live on its own host.
        // A cross-host artifact URL is an SSRF/redirection vector (and would slip
        // an IP-literal past the DNS-only resolver), so refuse it before dialling.
        if url_authority(&artifact_url) != url_authority(&repo.url) {
            return Err(ServiceError::Validation(format!(
                "Extension artifact host does not match the repository host: {artifact_url}"
            )));
        }
        let artifact_bytes = self
            .proxy_client
            .safe_get(&artifact_url, None)
            .await
            .map_err(|e| ServiceError::Internal(format!("Failed to download extension: {e}")))?
            .bytes_limited(MAX_ARTIFACT_BYTES)
            .await
            .map_err(|e| ServiceError::Internal(format!("Failed to read extension: {e}")))?
            .to_vec();

        signing::verify_sha256(&artifact_bytes, &entry.sha256)
            .map_err(|e| ServiceError::Validation(format!("Integrity check failed: {e}")))?;
        signing::verify_artifact(&artifact_bytes, &entry.author_key, &entry.signature)
            .map_err(|e| ServiceError::Validation(format!("Signature verification failed: {e}")))?;

        let format = match entry.format.as_str() {
            "yaml" => ArtifactFormat::Yaml,
            "wasm" => ArtifactFormat::Wasm,
            fmt => {
                return Err(ServiceError::Validation(format!(
                    "Unknown extension format: {fmt}"
                )));
            }
        };
        self.install_artifact(
            format,
            artifact_bytes,
            InstallRequest {
                existing_id: existing_source_id,
                expected_id: Some(extension_id),
                updating: Some(&entry.name),
                repo_url: Some(repo.url),
                author_key: Some(entry.author_key),
                by,
            },
        )
        .await
    }

    /// Install a compiled WASM extension from raw bytes: the manual counterpart to
    /// [`Self::install_yaml_source`], finding or creating the source row by the
    /// artifact's own id. Runs the same pipeline as a repository install.
    pub async fn install_wasm_source(&self, bytes: &[u8], by: impl Into<Installer>) -> Result<i64> {
        let request = InstallRequest {
            by: by.into(),
            ..Default::default()
        };
        self.install_artifact(ArtifactFormat::Wasm, bytes.to_vec(), request)
            .await
    }

    /// Replace the artifact of an existing source with compiled WASM bytes. The
    /// artifact must declare the source's own id, exactly as a repository update must.
    pub async fn update_wasm_source(
        &self,
        source_id: i64,
        bytes: &[u8],
        by: impl Into<Installer>,
    ) -> Result<i64> {
        let request = InstallRequest {
            existing_id: Some(source_id),
            by: by.into(),
            ..Default::default()
        };
        self.install_artifact(ArtifactFormat::Wasm, bytes.to_vec(), request)
            .await
    }

    /// Install an interpreted-YAML extension from raw YAML bytes: the manual counterpart to
    /// [`Self::install_wasm_source`]. Runs the same pipeline as a repository install.
    pub async fn install_yaml_source(&self, bytes: &[u8], by: impl Into<Installer>) -> Result<i64> {
        let request = InstallRequest {
            by: by.into(),
            ..Default::default()
        };
        self.install_artifact(ArtifactFormat::Yaml, bytes.to_vec(), request)
            .await
    }

    async fn install_artifact(
        &self,
        format: ArtifactFormat,
        bytes: Vec<u8>,
        request: InstallRequest<'_>,
    ) -> Result<i64> {
        let host = self.source_host();
        let prepared = host.prepare(format, bytes.clone(), Origin::Install).await?;
        let name = prepared.metadata.id.clone();
        let version = prepared.metadata.version.clone();
        let _guard = self.lock_source(&name).await;
        self.check_artifact_identity(&name, request.expected_id, request.existing_id)
            .await?;
        let author = request
            .author_key
            .as_deref()
            .map(fingerprint_from_b64)
            .transpose()
            .map_err(ServiceError::Validation)?
            .unwrap_or_else(|| UNSIGNED.to_string());
        let replaces = self.check_author(&name, &author, &request).await?;
        if let (Some(source_id), Some(source_name)) = (request.existing_id, request.updating) {
            let _ = self.refresh_tx.send(AppEvent::SourceUpdating {
                source_id,
                source_name: source_name.to_string(),
            });
        }

        let storage = self.settings.read().await.wasm_storage_path.clone();
        let storage = storage
            .to_str()
            .ok_or_else(|| ServiceError::Internal("Failed to convert storage path".to_string()))?;
        let previous = kani_core::file_storage::snapshot_artifacts(storage, &name)
            .await
            .map_err(ServiceError::Core)?;
        let changed = !previous.holds(&bytes);
        let staged =
            kani_core::file_storage::stage_install(storage, &name, format, &version, &bytes)
                .await
                .map_err(ServiceError::Core)?;
        let written = async {
            staged.commit_files().await.map_err(ServiceError::Core)?;
            let id = host
                .record(&prepared.metadata, request.existing_id, None)
                .await?;
            sqlx::query!(
                "UPDATE sources SET origin_repo = ?, author_key = ? WHERE id = ?",
                request.repo_url,
                request.author_key,
                id
            )
            .execute(&self.db)
            .await?;
            Ok(id)
        }
        .await;
        let id = match written {
            Ok(id) => id,
            Err(e) => {
                restore_after_failed_install(storage, &name, previous).await;
                if let Err(cleanup) = staged.abandon().await {
                    tracing::warn!("{name}: staged install cleanup failed: {cleanup}");
                }
                return Err(e);
            }
        };
        staged.finish().await.map_err(ServiceError::Core)?;
        if changed {
            crate::cache::invalidate_extension_cache(self.ext_cache.as_ref(), &name, id).await;
        }
        self.go_live(id, prepared).await?;
        self.invalidate_library();

        let action = if replaces {
            "source.update"
        } else {
            "source.install"
        };
        self.audit(
            request.by.user_id,
            action,
            Some(&name),
            Some(serde_json::json!({
                "repo": request.repo_url,
                "version": version,
                "author": author,
            })),
        )
        .await;
        let _ = self.refresh_tx.send(AppEvent::SourceInstalled {
            source_id: id,
            source_name: name,
            from_repo: request.repo_url,
        });
        Ok(id)
    }

    async fn check_author(
        &self,
        name: &str,
        author: &str,
        request: &InstallRequest<'_>,
    ) -> Result<bool> {
        let Some(installed) = sqlx::query!(
            "SELECT origin_repo, author_key FROM sources WHERE name = ? AND deleted_at IS NULL",
            name
        )
        .fetch_optional(&self.db)
        .await?
        else {
            return Ok(false);
        };
        let changed = match (&installed.author_key, &installed.origin_repo) {
            (Some(key), _) => request.author_key.as_ref() != Some(key),
            (None, Some(origin)) => {
                request.repo_url.as_deref().map(repo_address) != Some(repo_address(origin))
            }
            (None, None) => request.author_key.is_some(),
        };
        if changed && request.by.confirm_author.as_deref() != Some(author) {
            return Err(ServiceError::AuthorChanged {
                source_name: name.to_string(),
                current: installed
                    .author_key
                    .and_then(|key| fingerprint_from_b64(&key).ok()),
                offered: author.to_string(),
            });
        }
        Ok(true)
    }

    /// Refuses an artifact whose own id differs from the repository entry it was installed
    /// from, or from the source it is updating. Files and rows are keyed by the artifact's
    /// id, so a mismatch would overwrite a different source.
    async fn check_artifact_identity(
        &self,
        artifact_id: &str,
        expected_id: Option<&str>,
        existing_id: Option<i64>,
    ) -> Result<()> {
        if let Some(expected) = expected_id
            && artifact_id != expected
        {
            return Err(ServiceError::Validation(format!(
                "Artifact declares id '{artifact_id}' but the repository lists it as '{expected}'"
            )));
        }
        if let Some(id) = existing_id {
            let name: Option<String> = sqlx::query_scalar("SELECT name FROM sources WHERE id = ?")
                .bind(id)
                .fetch_optional(&self.db_read)
                .await?;
            if name.as_deref() != Some(artifact_id) {
                return Err(ServiceError::Validation(format!(
                    "Artifact declares id '{artifact_id}' but is updating source {id} ({})",
                    name.as_deref().unwrap_or("missing")
                )));
            }
        }
        Ok(())
    }
}

fn verify_index(
    text: &str,
    sig_b64: &str,
    pinned_key: &str,
) -> std::result::Result<RepoIndex, String> {
    signing::verify_artifact(text.as_bytes(), pinned_key, sig_b64)
        .map_err(|e| format!("Index signature invalid for the pinned key: {e}"))?;
    let index: RepoIndex =
        serde_json::from_str(text).map_err(|e| format!("Invalid index.json: {e}"))?;
    if index.maintainer_key != pinned_key {
        return Err("Index names a different maintainer key than the one pinned".to_string());
    }
    Ok(index)
}

fn verified_index(repo: &RepoRow) -> Result<RepoIndex> {
    let (Some(text), Some(sig)) = (repo.index_cache.as_deref(), repo.index_sig.as_deref()) else {
        return Err(ServiceError::Validation(
            "Repository index not yet fetched with its signature — refresh the repository"
                .to_string(),
        ));
    };
    verify_index(text, sig, &repo.maintainer_key).map_err(|e| {
        ServiceError::Validation(format!(
            "The cached repository index no longer verifies against the pinned key ({e}); \
             refresh the repository"
        ))
    })
}

/// The `host[:port]` authority of an absolute URL, used to keep an extension
/// artifact on the same host as the repository that vouches for it.
fn url_authority(u: &str) -> Option<&str> {
    let rest = u.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    Some(authority.rsplit('@').next().unwrap_or(authority))
}

fn repo_address(url: &str) -> String {
    let url = url.trim();
    let Ok(mut parsed) = url::Url::parse(url) else {
        return url.trim_end_matches('/').to_string();
    };
    parsed.set_fragment(None);
    if let Some(host) = parsed.host_str().and_then(|host| host.strip_suffix('.')) {
        let host = host.to_string();
        let _ = parsed.set_host(Some(&host));
    }
    parsed.as_str().trim_end_matches('/').to_string()
}

fn resolve_url(base: &str, artifact_url: &str) -> String {
    if artifact_url.starts_with("http://") || artifact_url.starts_with("https://") {
        artifact_url.to_string()
    } else {
        format!(
            "{}/{}",
            base.trim_end_matches('/'),
            artifact_url.trim_start_matches('/')
        )
    }
}

fn is_newer_version(candidate: &str, installed: &str) -> bool {
    match (
        semver::Version::parse(candidate.trim_start_matches('v')),
        semver::Version::parse(installed.trim_start_matches('v')),
    ) {
        (Ok(c), Ok(i)) => c > i,
        _ => candidate != installed,
    }
}

fn fingerprint_from_b64(b64: &str) -> std::result::Result<String, String> {
    use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
    let bytes = B64
        .decode(b64)
        .map_err(|e| format!("Invalid base64 public key: {e}"))?;
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "Public key must be 32 bytes".to_string())?;
    Ok(signing::key_fingerprint(&arr))
}

async fn restore_after_failed_install(
    storage_path: &str,
    extension_id: &str,
    previous: kani_core::file_storage::ArtifactSnapshot,
) {
    if let Err(e) =
        kani_core::file_storage::restore_artifacts(storage_path, extension_id, previous).await
    {
        tracing::error!(
            "Install of '{extension_id}' failed and its previous artifacts could not be restored: {e}"
        );
    }
}
