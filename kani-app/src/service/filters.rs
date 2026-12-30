use super::*;

impl AppService {
    pub async fn get_filter_tags(&self) -> Result<Vec<kani_shared::types::NamedItem>> {
        sqlx::query_as!(
            kani_shared::types::NamedItem,
            "SELECT t.id, t.name FROM tags t WHERE EXISTS (\
                 SELECT 1 FROM series_tags mt JOIN manga m ON m.id = mt.manga_id \
                 WHERE mt.tag_id = t.id AND m.deleted_at IS NULL\
             ) ORDER BY t.name"
        )
        .fetch_all(&self.db_read)
        .await
        .map_err(Into::into)
    }

    pub async fn get_filter_authors(&self) -> Result<Vec<kani_shared::types::NamedItem>> {
        sqlx::query_as!(
            kani_shared::types::NamedItem,
            "SELECT p.id, p.name FROM people p WHERE EXISTS (\
                 SELECT 1 FROM series_people mp JOIN manga m ON m.id = mp.manga_id \
                 WHERE mp.person_id = p.id AND mp.role = 'author' AND m.deleted_at IS NULL\
             ) ORDER BY p.name"
        )
        .fetch_all(&self.db_read)
        .await
        .map_err(Into::into)
    }

    pub async fn get_filter_artists(&self) -> Result<Vec<kani_shared::types::NamedItem>> {
        sqlx::query_as!(
            kani_shared::types::NamedItem,
            "SELECT p.id, p.name FROM people p WHERE EXISTS (\
                 SELECT 1 FROM series_people mp JOIN manga m ON m.id = mp.manga_id \
                 WHERE mp.person_id = p.id AND mp.role = 'artist' AND m.deleted_at IS NULL\
             ) ORDER BY p.name"
        )
        .fetch_all(&self.db_read)
        .await
        .map_err(Into::into)
    }
}
