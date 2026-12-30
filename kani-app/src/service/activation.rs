use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use dashmap::DashMap;
use kani_core::file_storage::ArtifactFormat;
use kani_core::http::{SmartClient, SolverCapability};
use kani_core::scripting::{HookRegistry, HookScripts, PureFunctionRegistry};
use kani_core::wasm::WasmRuntime;
use kani_shared::ExtensionMetadata;
use sqlx::SqlitePool;

use super::{AppService, degradations};
use crate::cache::RequestCache;
use crate::error::{Result, ServiceError};
use crate::source::{SourceBackend, SourceRegistry, WasmSource, YamlSource, yaml_source};

const MAX_WASM_INSTANCES: usize = 25;
const REINSTALL: &str = "Reinstall the extension, or correct its file and reload it.";
const REINSTALL_OR_REMOVE: &str =
    "Reinstall the extension, or remove the source if it is no longer wanted.";

pub(super) type SourceLocks = DashMap<String, Arc<tokio::sync::Mutex<()>>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin {
    Install,
    Stored,
}

enum Program {
    Yaml(Arc<kani_yaml::ValidatedExtension>),
    Wasm {
        instance_pre: Box<kani_core::wasm::KaniExtensionPre<kani_core::wasm::HostState>>,
        functions: Option<Arc<PureFunctionRegistry>>,
        hooks: Option<Arc<HookRegistry>>,
    },
}

pub(super) struct Prepared {
    pub(super) metadata: ExtensionMetadata,
    pub(super) preferences: Option<Vec<kani_core::PreferenceSpec>>,
    program: Program,
}

pub(super) struct Refused {
    metadata: Option<Box<ExtensionMetadata>>,
    error: ServiceError,
}

impl From<ServiceError> for Refused {
    fn from(error: ServiceError) -> Self {
        Self {
            metadata: None,
            error,
        }
    }
}

impl From<Refused> for ServiceError {
    fn from(refused: Refused) -> Self {
        refused.error
    }
}

fn reason_of(error: &ServiceError) -> String {
    match error {
        ServiceError::Internal(reason) | ServiceError::Validation(reason) => reason.clone(),
        other => other.to_string(),
    }
}

fn host_of(url: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
}

fn stored_as_another(declared: &str, name: &str) -> String {
    format!("the artifact declares id '{declared}' but is stored as source '{name}'")
}

fn artifact_path(dir: &Path, name: &str, format: ArtifactFormat) -> PathBuf {
    dir.join(format!("{name}.{}", format.ext()))
}

fn stored_artifact(dir: &Path, name: &str) -> Option<(ArtifactFormat, PathBuf)> {
    [ArtifactFormat::Yaml, ArtifactFormat::Wasm]
        .into_iter()
        .map(|format| (format, artifact_path(dir, name, format)))
        .find(|(_, path)| path.exists())
}

#[derive(Clone, Copy)]
pub(super) struct SourceHost<'a> {
    pub(super) db: &'a SqlitePool,
    pub(super) smart_client: &'a SmartClient,
    pub(super) wasm_runtime: &'a Arc<WasmRuntime>,
    pub(super) ext_cache: &'a Arc<dyn kani_core::cache::CacheBackend>,
    pub(super) sources: &'a SourceRegistry,
    pub(super) cache: &'a RequestCache,
    pub(super) degradations: &'a degradations::DegradationRegistry,
}

impl SourceHost<'_> {
    pub(super) async fn prepare(
        &self,
        format: ArtifactFormat,
        bytes: Vec<u8>,
        origin: Origin,
    ) -> std::result::Result<Prepared, Refused> {
        match format {
            ArtifactFormat::Yaml => self.prepare_yaml(bytes, origin).await,
            ArtifactFormat::Wasm => self.prepare_wasm(bytes, origin).await,
        }
    }

    async fn prepare_yaml(
        &self,
        bytes: Vec<u8>,
        origin: Origin,
    ) -> std::result::Result<Prepared, Refused> {
        let text = String::from_utf8(bytes).map_err(|_| {
            ServiceError::Validation("YAML artifact is not valid UTF-8".to_string())
        })?;
        let ext = tokio::task::spawn_blocking(move || {
            stacker::grow(16 * 1024 * 1024, || {
                kani_yaml::parse_and_validate(&text, Path::new("extension.yaml"))
            })
        })
        .await
        .map_err(|e| ServiceError::Internal(format!("YAML validation task panicked: {e}")))?
        .map_err(|errs| {
            let problems: Vec<String> = errs.iter().map(ToString::to_string).collect();
            ServiceError::Validation(format!("Invalid YAML extension: {}", problems.join("; ")))
        })?;

        let metadata = yaml_source::metadata_of(&ext);
        self.check(&metadata, &yaml_source::yaml_hook_scripts(&ext), origin)
            .await?;
        Ok(Prepared {
            preferences: Some(yaml_source::preference_specs(&ext.preferences)),
            metadata,
            program: Program::Yaml(Arc::new(ext)),
        })
    }

    async fn prepare_wasm(
        &self,
        bytes: Vec<u8>,
        origin: Origin,
    ) -> std::result::Result<Prepared, Refused> {
        let runtime = Arc::clone(self.wasm_runtime);
        let component = tokio::task::spawn_blocking(move || runtime.compile_component(&bytes))
            .await
            .map_err(|e| ServiceError::Internal(format!("WASM compile task panicked: {e}")))?
            .map_err(|e| ServiceError::Validation(format!("Not a loadable WASM extension: {e}")))?;

        let mut instance =
            kani_core::sources::SourceInstance::new(self.smart_client.clone(), None, false);
        instance
            .load(
                self.wasm_runtime.engine(),
                &component,
                self.wasm_runtime.linker(),
            )
            .await
            .map_err(|e| ServiceError::Validation(format!("Not a loadable WASM extension: {e}")))?;
        let raw = instance.get_metadata().await.map_err(ServiceError::Core)?;
        let preferences = instance.get_preferences().await.ok();
        let metadata: ExtensionMetadata = serde_json::from_str(&raw)
            .map_err(|e| ServiceError::Validation(format!("Invalid extension metadata: {e}")))?;

        let scripts = HookScripts::from_metadata(&metadata);
        self.check(&metadata, &scripts, origin).await?;
        let uncompilable =
            |e: String| ServiceError::Validation(format!("scripts do not compile: {e}"));
        let functions = (!metadata.scripts.is_empty())
            .then(|| PureFunctionRegistry::compile(&metadata.scripts))
            .transpose()
            .map_err(uncompilable)?
            .map(Arc::new);
        let hooks = (!scripts.is_empty())
            .then(|| HookRegistry::compile(&scripts))
            .transpose()
            .map_err(uncompilable)?
            .map(Arc::new);
        let instance_pre = self
            .wasm_runtime
            .instantiate_pre(&component)
            .map_err(ServiceError::Core)?;
        Ok(Prepared {
            metadata,
            preferences,
            program: Program::Wasm {
                instance_pre: Box::new(instance_pre),
                functions,
                hooks,
            },
        })
    }

    async fn check(
        &self,
        metadata: &ExtensionMetadata,
        scripts: &HookScripts,
        origin: Origin,
    ) -> std::result::Result<(), Refused> {
        use crate::install_gating::{ArtifactFacts, check_artifact, check_loadable, solver_for};
        let facts = ArtifactFacts {
            id: &metadata.id,
            min_kani_version: metadata.min_kani_version.as_deref(),
            dsl_schema_version: metadata.dsl_schema_version,
            requires_capabilities: &metadata.requires_capabilities,
            scripts,
            icon: metadata.icon.as_deref(),
            base_url: &metadata.base_url,
        };
        let host_version = env!("CARGO_PKG_VERSION");
        let problems = match origin {
            Origin::Install => {
                let solver = solver_for(facts.requires_capabilities, self.smart_client).await;
                check_artifact(&facts, host_version, solver)
            }
            Origin::Stored if !kani_shared::types::is_valid_extension_id(facts.id) => {
                vec![format!("Extension id '{}' is not valid", facts.id)]
            }
            Origin::Stored => check_loadable(&facts, host_version, SolverCapability::Capture),
        };
        match problems.into_iter().next() {
            Some(problem) => Err(Refused {
                metadata: Some(Box::new(metadata.clone())),
                error: ServiceError::Validation(problem),
            }),
            None => Ok(()),
        }
    }

    pub(super) async fn prepare_stored(&self, dir: &Path, name: &str) -> Result<Prepared> {
        let Some((format, path)) = stored_artifact(dir, name) else {
            return Err(ServiceError::Validation(missing_file(name)));
        };
        let bytes = tokio::fs::read(&path).await.map_err(|e| {
            ServiceError::Internal(format!("Cannot read {name}.{}: {e}", format.ext()))
        })?;
        let prepared = self.prepare(format, bytes, Origin::Stored).await?;
        if prepared.metadata.id != name {
            return Err(ServiceError::Validation(stored_as_another(
                &prepared.metadata.id,
                name,
            )));
        }
        Ok(prepared)
    }

    pub(super) async fn record(
        &self,
        metadata: &ExtensionMetadata,
        existing_id: Option<i64>,
        load_error: Option<&str>,
    ) -> Result<i64> {
        let languages = serde_json::to_string(&metadata.languages)
            .map_err(|e| ServiceError::Internal(e.to_string()))?;
        let schema_version = i64::from(metadata.schema_version);
        let existing = sqlx::query!(
            "SELECT id, version FROM sources WHERE id = ? OR (? IS NULL AND name = ?)",
            existing_id,
            existing_id,
            metadata.id
        )
        .fetch_optional(self.db)
        .await?;

        let Some(existing) = existing else {
            let id = sqlx::query_scalar!(
                "INSERT INTO sources (name, version, base_url, enabled, unrestricted_http, \
                 schema_version, languages, description, icon, mihon_source_id, load_error) \
                 VALUES (?, ?, ?, 1, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
                metadata.id,
                metadata.version,
                metadata.base_url,
                metadata.unrestricted_http,
                schema_version,
                languages,
                metadata.description,
                metadata.icon,
                metadata.mihon_source_id,
                load_error
            )
            .fetch_one(self.db)
            .await?;
            return Ok(id);
        };

        sqlx::query!(
            "UPDATE sources SET name = ?, version = ?, base_url = ?, unrestricted_http = ?, \
             schema_version = ?, languages = ?, description = ?, icon = ?, mihon_source_id = ?, \
             enabled = CASE WHEN deleted_at IS NULL THEN enabled ELSE 1 END, \
             available_version = CASE WHEN version = ? THEN available_version END, \
             available_repo_id = CASE WHEN version = ? THEN available_repo_id END, \
             load_error = ?, deleted_at = NULL WHERE id = ?",
            metadata.id,
            metadata.version,
            metadata.base_url,
            metadata.unrestricted_http,
            schema_version,
            languages,
            metadata.description,
            metadata.icon,
            metadata.mihon_source_id,
            metadata.version,
            metadata.version,
            load_error,
            existing.id
        )
        .execute(self.db)
        .await?;
        if existing.version != metadata.version {
            crate::cache::invalidate_extension_cache(
                self.ext_cache.as_ref(),
                &metadata.id,
                existing.id,
            )
            .await;
        }
        Ok(existing.id)
    }

    pub(super) async fn go_live(&self, id: i64, prepared: Prepared) -> Result<()> {
        sqlx::query!("UPDATE sources SET load_error = NULL WHERE id = ?", id)
            .execute(self.db)
            .await?;
        self.degradations
            .clear(&degradations::ids::source_load(&prepared.metadata.id));
        let status = sqlx::query_scalar!(
            "SELECT status AS \"status!: String\" FROM source_status WHERE id = ?",
            id
        )
        .fetch_optional(self.db)
        .await?;
        if status.as_deref() != Some("on") {
            self.retire(id, "source-not-allowed").await;
            return Ok(());
        }

        let Prepared {
            metadata,
            preferences,
            program,
        } = prepared;
        let declared = preferences.as_deref().unwrap_or_default();
        let backend = self.build(id, &metadata, declared, program).await?;
        match host_of(&metadata.base_url) {
            Some(host) => self.smart_client.declare_source(
                id,
                &host,
                metadata.rate_limit.as_ref(),
                metadata.identify_client,
            ),
            None => self.smart_client.withdraw_source(id),
        }
        self.sources.hot_swap(id, backend).await;
        self.cache.invalidate_source(id);
        if let Some(preferences) = preferences {
            self.cache.insert_preference_schema(id, preferences);
        }
        Ok(())
    }

    async fn build(
        &self,
        id: i64,
        metadata: &ExtensionMetadata,
        declared: &[kani_core::PreferenceSpec],
        program: Program,
    ) -> Result<SourceBackend> {
        let preferences = AppService::effective_preferences(self.db, id, declared).await?;
        let client = super::local_network::client_for(self.db, id, self.smart_client).await;
        let browser_enabled =
            sqlx::query_scalar!("SELECT browser_enabled FROM sources WHERE id = ?", id)
                .fetch_one(self.db)
                .await?;
        let cache = Arc::clone(self.ext_cache);
        let namespace = format!("{}:", metadata.id);
        Ok(match program {
            Program::Yaml(ext) => SourceBackend::Yaml(Box::new(YamlSource::new(
                ext,
                client,
                cache,
                namespace,
                preferences,
                browser_enabled,
            ))),
            Program::Wasm {
                instance_pre,
                functions,
                hooks,
            } => SourceBackend::Wasm(Box::new(WasmSource::new(
                self.wasm_runtime.engine().clone(),
                *instance_pre,
                client,
                Some(metadata.base_url.clone()),
                metadata.unrestricted_http,
                browser_enabled,
                MAX_WASM_INSTANCES,
                preferences,
                cache,
                namespace,
                functions,
                hooks,
                kani_core::budget::SourceLimits::from_rate_limit(metadata.rate_limit.as_ref()),
            ))),
        })
    }

    pub(super) async fn retire(&self, id: i64, reason: &'static str) {
        self.smart_client.withdraw_source(id);
        self.sources.remove_and_shutdown(id, reason).await;
        self.cache.invalidate_source(id);
    }

    pub(super) async fn fail(&self, id: i64, name: &str, reason: String, remedy: &str) {
        if self.sources.contains_key(id) {
            return;
        }
        let failed = async {
            sqlx::query!(
                "UPDATE sources SET load_error = ? WHERE id = ? AND deleted_at IS NULL",
                reason,
                id
            )
            .execute(self.db)
            .await?;
            sqlx::query_scalar!(
                "SELECT status = 'failed' AS \"failed!: bool\" FROM source_status WHERE id = ?",
                id
            )
            .fetch_optional(self.db)
            .await
        }
        .await;
        match failed {
            Ok(Some(true)) => self.degradations.register(
                &degradations::ids::source_load(name),
                degradations::Severity::Error,
                format!("Source '{name}'"),
                reason,
                remedy,
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!("Could not record why '{name}' failed to load: {e}"),
        }
    }

    pub(super) async fn load_directory(
        &self,
        dir: &Path,
        completed_installs: &[String],
    ) -> (HashSet<String>, Result<()>) {
        let mut scan = Scan {
            dir,
            completed_installs,
            handled: HashSet::new(),
            names: HashSet::new(),
            wasm_hashes: HashSet::new(),
        };
        let result = async {
            sqlx::query!("UPDATE sources SET load_error = NULL WHERE load_error IS NOT NULL")
                .execute(self.db)
                .await?;
            let files = extension_files(dir).await;
            for (format, stem) in files.as_deref().unwrap_or_default() {
                if let Err(e) = self.load_file(&mut scan, *format, stem).await {
                    tracing::error!("Could not register {stem}.{}: {e}", format.ext());
                }
            }
            self.report_missing_files(&scan).await?;
            files.map(|_| ())
        }
        .await;
        (scan.wasm_hashes, result)
    }

    async fn load_file(
        &self,
        scan: &mut Scan<'_>,
        format: ArtifactFormat,
        stem: &str,
    ) -> Result<()> {
        let path = artifact_path(scan.dir, stem, format);
        let prepared = match tokio::fs::read(&path).await {
            Ok(bytes) => {
                if format == ArtifactFormat::Wasm {
                    scan.wasm_hashes
                        .insert(kani_core::wasm::cache::WasmModuleCache::sha256_hex(&bytes));
                }
                if scan.names.contains(stem) {
                    tracing::info!("YAML supersedes WASM for source '{stem}'");
                    return Ok(());
                }
                self.prepare(format, bytes, Origin::Stored).await
            }
            Err(e) => Err(ServiceError::Internal(format!(
                "Cannot read {stem}.{}: {e}",
                format.ext()
            ))
            .into()),
        };
        let declared = match &prepared {
            Ok(prepared) => Some(prepared.metadata.id.clone()),
            Err(refused) => refused.metadata.as_ref().map(|m| m.id.clone()),
        };
        if let Some(declared) = declared
            && declared != stem
            && (scan.names.contains(&declared) || stored_artifact(scan.dir, &declared).is_some())
        {
            return self.report_misnamed(scan, stem, &declared).await;
        }
        let prepared = match prepared {
            Ok(prepared) => prepared,
            Err(refused) => return self.register_refused(scan, stem, refused).await,
        };

        let name = prepared.metadata.id.clone();
        if scan.names.contains(&name) || !self.may_load(scan, &name).await? {
            return Ok(());
        }
        if name != stem {
            self.adopt_legacy_row(scan.dir, stem, &prepared.metadata)
                .await?;
            tokio::fs::rename(&path, artifact_path(scan.dir, &name, format))
                .await
                .map_err(|e| ServiceError::Core(kani_core::Error::Io(e)))?;
        }

        let id = self.record(&prepared.metadata, None, None).await?;
        scan.handled.insert(id);
        scan.names.insert(name);
        self.go_live(id, prepared).await
    }

    async fn report_misnamed(&self, scan: &mut Scan<'_>, stem: &str, declared: &str) -> Result<()> {
        let reason = stored_as_another(declared, stem);
        tracing::warn!("Ignoring the extension file '{stem}': {reason}");
        if let Some(id) = self.live_row(stem).await? {
            scan.handled.insert(id);
            self.fail(id, stem, reason, REINSTALL).await;
        }
        Ok(())
    }

    async fn register_refused(
        &self,
        scan: &mut Scan<'_>,
        stem: &str,
        refused: Refused,
    ) -> Result<()> {
        let reason = reason_of(&refused.error);
        let name = refused
            .metadata
            .as_ref()
            .map_or_else(|| stem.to_string(), |m| m.id.clone());
        tracing::warn!("Extension '{name}' cannot be loaded: {reason}");
        if scan.names.contains(&name) || !self.may_load(scan, &name).await? {
            return Ok(());
        }
        let id = match &refused.metadata {
            Some(metadata) => self.record(metadata, None, Some(&reason)).await?,
            None => {
                sqlx::query_scalar!(
                    "INSERT INTO sources (name, version, base_url, enabled, load_error) \
                     VALUES (?, '0.0.0', '', 1, ?) \
                     ON CONFLICT(name) DO UPDATE SET load_error = excluded.load_error \
                     RETURNING id AS \"id!\"",
                    name,
                    reason
                )
                .fetch_one(self.db)
                .await?
            }
        };
        scan.handled.insert(id);
        self.fail(id, &name, reason, REINSTALL).await;
        scan.names.insert(name);
        Ok(())
    }

    async fn live_row(&self, name: &str) -> Result<Option<i64>> {
        Ok(sqlx::query_scalar!(
            "SELECT id FROM sources WHERE name = ? AND deleted_at IS NULL",
            name
        )
        .fetch_optional(self.db)
        .await?)
    }

    async fn may_load(&self, scan: &Scan<'_>, name: &str) -> Result<bool> {
        let deleted = sqlx::query_scalar!(
            "SELECT id FROM sources WHERE name = ? AND deleted_at IS NOT NULL",
            name
        )
        .fetch_optional(self.db)
        .await?;
        if deleted.is_none() || scan.completed_installs.iter().any(|done| done == name) {
            return Ok(true);
        }
        tracing::warn!(
            "Ignoring a file for the deleted source '{name}'. Install the source again to use it"
        );
        Ok(false)
    }

    async fn adopt_legacy_row(
        &self,
        dir: &Path,
        stem: &str,
        metadata: &ExtensionMetadata,
    ) -> Result<()> {
        if self.live_row(&metadata.id).await?.is_some() {
            return Ok(());
        }
        for former in [stem, metadata.name.as_str()] {
            let has_own_file = former != stem && stored_artifact(dir, former).is_some();
            if has_own_file {
                continue;
            }
            if let Some(id) = self.live_row(former).await? {
                sqlx::query!("UPDATE sources SET name = ? WHERE id = ?", metadata.id, id)
                    .execute(self.db)
                    .await?;
                tracing::info!("Migrated source '{former}' to '{}'", metadata.id);
                return Ok(());
            }
        }
        Ok(())
    }

    async fn report_missing_files(&self, scan: &Scan<'_>) -> Result<()> {
        let expected = sqlx::query!(
            "SELECT s.id, s.name FROM sources s JOIN source_status st ON st.id = s.id \
             WHERE st.status IN ('on', 'failed')"
        )
        .fetch_all(self.db)
        .await?;
        for source in expected {
            if !scan.handled.contains(&source.id) {
                let reason = missing_file(&source.name);
                self.fail(source.id, &source.name, reason, REINSTALL_OR_REMOVE)
                    .await;
            }
        }
        Ok(())
    }
}

struct Scan<'a> {
    dir: &'a Path,
    completed_installs: &'a [String],
    handled: HashSet<i64>,
    names: HashSet<String>,
    wasm_hashes: HashSet<String>,
}

fn missing_file(name: &str) -> String {
    format!("No extension file at {name}.yaml or {name}.wasm, so this source cannot be used.")
}

async fn extension_files(dir: &Path) -> Result<Vec<(ArtifactFormat, String)>> {
    let io = |e| ServiceError::Core(kani_core::Error::Io(e));
    let mut entries = tokio::fs::read_dir(dir).await.map_err(io)?;
    let mut files = Vec::new();
    while let Some(entry) = entries.next_entry().await.map_err(io)? {
        let path = entry.path();
        let format = match path.extension().and_then(|e| e.to_str()) {
            Some("yaml") => ArtifactFormat::Yaml,
            Some("wasm") => ArtifactFormat::Wasm,
            _ => continue,
        };
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            files.push((format, stem.to_owned()));
        }
    }
    files.sort_by(|(fa, a), (fb, b)| {
        (*fa == ArtifactFormat::Wasm, a).cmp(&(*fb == ArtifactFormat::Wasm, b))
    });
    Ok(files)
}

impl AppService {
    pub(super) fn source_host(&self) -> SourceHost<'_> {
        SourceHost {
            db: &self.db,
            smart_client: &self.smart_client,
            wasm_runtime: &self.wasm_runtime,
            ext_cache: &self.ext_cache,
            sources: &self.sources,
            cache: &self.cache,
            degradations: &self.degradations,
        }
    }

    pub(super) async fn lock_source(&self, name: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let lock = self
            .install_locks
            .entry(name.to_string())
            .or_default()
            .clone();
        lock.lock_owned().await
    }

    pub(super) async fn prepare_installed(&self, id: i64, name: &str) -> Result<Prepared> {
        let dir = self.settings.read().await.wasm_storage_path.clone();
        let host = self.source_host();
        let prepared = host.prepare_stored(&dir, name).await;
        if let Err(e) = &prepared {
            host.fail(id, name, reason_of(e), REINSTALL).await;
        }
        prepared
    }

    pub(super) async fn relaunch(&self, id: i64, name: &str) -> Result<()> {
        let prepared = self.prepare_installed(id, name).await?;
        self.source_host()
            .record(&prepared.metadata, Some(id), None)
            .await?;
        self.go_live(id, prepared).await
    }

    pub(super) async fn go_live(&self, id: i64, prepared: Prepared) -> Result<()> {
        if let Some(host) = host_of(&prepared.metadata.base_url) {
            self.smart_client.reset_circuit(&host);
        }
        self.source_host().go_live(id, prepared).await?;
        self.job_manager.lift_block(id).await
    }

    #[cfg(any(test, feature = "test-util"))]
    pub async fn load_source_dir_for_test(&self, dir: &Path) -> Result<()> {
        self.source_host().load_directory(dir, &[]).await.1
    }
}
