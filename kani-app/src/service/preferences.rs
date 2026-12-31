use kani_core::PreferenceSpec;
use kani_core::wasm::kani::extension::types::PrefKind;

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PreferenceValue {
    pub key: String,
    pub value: String,
    pub saved: bool,
}

pub fn belongs_to_login(declared: &[PreferenceSpec], key: &str) -> bool {
    let has_secret = declared.iter().any(|spec| spec.secret);
    declared
        .iter()
        .find(|spec| spec.key == key)
        .is_none_or(|spec| spec.secret || (has_secret && matches!(spec.kind, PrefKind::Text)))
}

impl AppService {
    pub async fn preference_values(&self, source_id: i64) -> Result<Vec<PreferenceValue>> {
        let stored = self.get_all_preferences(source_id).await?;
        let declared = self.declared_preferences(source_id).await;
        Ok(stored
            .into_iter()
            .map(|(key, value)| {
                let shown = declared.iter().any(|spec| spec.key == key && !spec.secret);
                PreferenceValue {
                    saved: !value.is_empty(),
                    value: if shown { value } else { String::new() },
                    key,
                }
            })
            .collect())
    }

    pub async fn preference_belongs_to_login(&self, source_id: i64, key: &str) -> bool {
        belongs_to_login(&self.declared_preferences(source_id).await, key)
    }

    async fn declared_preferences(&self, source_id: i64) -> Vec<PreferenceSpec> {
        self.get_source_pref_schema(source_id)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(source_id, error = %e, "source preferences could not be listed");
                Vec::new()
            })
    }

    /// Returns all preferences for a source as (key, value) pairs.
    pub async fn get_all_preferences(&self, source_id: i64) -> Result<Vec<(String, String)>> {
        let rows = sqlx::query!(
            "SELECT key, value FROM source_preferences WHERE source_id=?",
            source_id
        )
        .fetch_all(&self.db_read)
        .await?
        .into_iter()
        .map(|r| (r.key, r.value))
        .collect();
        Ok(rows)
    }

    pub async fn get_preference(&self, source_id: i64, key: &str) -> Result<Option<String>> {
        sqlx::query_scalar!(
            "SELECT value FROM source_preferences WHERE source_id = ? AND key = ?",
            source_id,
            key
        )
        .fetch_optional(&self.db_read)
        .await
        .map_err(Into::into)
    }

    pub async fn set_preference(&self, source_id: i64, key: &str, value: &str) -> Result<()> {
        sqlx::query!("INSERT INTO source_preferences (source_id, key, value) VALUES (?, ?, ?) ON CONFLICT (source_id, key) DO UPDATE SET value = excluded.value", source_id, key, value)
            .execute(&self.db).await?;
        let reloaded = self.reload_preferences(source_id).await;
        self.cache.invalidate_source(source_id);
        reloaded
    }

    pub(crate) async fn reload_preferences(&self, source_id: i64) -> Result<()> {
        let Some(backend) = self.sources.get_backend(source_id) else {
            return Ok(());
        };
        let declared = self.declared_preferences(source_id).await;
        let prefs = Self::effective_preferences(&self.db, source_id, &declared).await?;
        backend.update_preferences(prefs);
        Ok(())
    }

    pub(super) async fn effective_preferences(
        db: &SqlitePool,
        source_id: i64,
        declared: &[kani_core::PreferenceSpec],
    ) -> Result<HashMap<String, String>> {
        let raw = sqlx::query!(
            "SELECT key, value FROM source_preferences WHERE source_id = ?",
            source_id
        )
        .fetch_all(db)
        .await?;

        let mut map = HashMap::new();
        for row in raw {
            map.insert(row.key, row.value);
        }

        Ok(kani_yaml::effective_preferences(
            declared
                .iter()
                .map(|p| (p.key.as_str(), p.default.as_str())),
            map,
        ))
    }

    pub async fn append_pref_list_item(
        &self,
        source_id: i64,
        key: &str,
        item: String,
    ) -> Result<()> {
        if item.trim().is_empty() {
            return Err(ServiceError::Validation("Item cannot be empty".into()));
        }
        let row = self.get_preference(source_id, key).await?;
        let mut list: Vec<String> = row
            .as_deref()
            .and_then(|v| serde_json::from_str(v).ok())
            .unwrap_or_default();
        if !list.contains(&item) {
            list.push(item);
        }
        self.set_preference(
            source_id,
            key,
            &serde_json::to_string(&list).map_err(|e| ServiceError::Internal(e.to_string()))?,
        )
        .await
    }

    pub async fn remove_pref_list_item(&self, source_id: i64, key: &str, item: &str) -> Result<()> {
        let row = self.get_preference(source_id, key).await?;
        let mut list: Vec<String> = row
            .as_deref()
            .and_then(|v| serde_json::from_str(v).ok())
            .unwrap_or_default();
        list.retain(|x| x != item);
        self.set_preference(
            source_id,
            key,
            &serde_json::to_string(&list).map_err(|e| ServiceError::Internal(e.to_string()))?,
        )
        .await
    }

    pub async fn get_source_pref_schema(
        &self,
        source_id: i64,
    ) -> Result<Vec<kani_core::PreferenceSpec>> {
        if let Some(cached) = self.cache.get_preference_schema(source_id) {
            return Ok(cached);
        }
        let backend = self.sources.get_backend(source_id);
        let raw = if let Some(backend) = backend {
            backend
                .get_preferences()
                .await
                .map_err(ServiceError::Core)?
        } else {
            let name = sqlx::query_scalar!("SELECT name FROM sources WHERE id=?", source_id)
                .fetch_optional(&self.db_read)
                .await?
                .ok_or_else(|| ServiceError::NotFound(format!("Source {source_id} not found")))?;
            let dir = self.settings.read().await.wasm_storage_path.clone();
            self.source_host()
                .prepare_stored(&dir, &name)
                .await?
                .preferences
                .unwrap_or_default()
        };
        self.cache.insert_preference_schema(source_id, raw.clone());
        Ok(raw)
    }

    pub async fn toggle_pref_select_item(
        &self,
        source_id: i64,
        key: &str,
        item: String,
        selected: bool,
    ) -> Result<()> {
        let row = self.get_preference(source_id, key).await?;
        let mut list: Vec<String> = row
            .as_deref()
            .and_then(|v| serde_json::from_str(v).ok())
            .unwrap_or_default();
        if selected {
            if !list.contains(&item) {
                list.push(item);
            }
        } else {
            list.retain(|x| x != &item);
        }
        self.set_preference(
            source_id,
            key,
            &serde_json::to_string(&list).map_err(|e| ServiceError::Internal(e.to_string()))?,
        )
        .await
    }
}
