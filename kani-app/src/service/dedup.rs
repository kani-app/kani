use crate::error::{Result, ServiceError};
use crate::ids::{MangaId, UserId};
use sqlx::{SqliteConnection, SqlitePool};

#[derive(Debug, Clone, serde::Serialize)]
pub struct SimilarMangaHit {
    pub id: MangaId,
    pub name: String,
    pub source_id: i64,
    pub source_name: String,
    pub similarity: f64,
    pub author_match: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct DuplicatePair {
    pub manga_a: MangaSummary,
    pub manga_b: MangaSummary,
    pub similarity: f64,
    pub author_match: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct MangaSummary {
    pub id: MangaId,
    pub name: String,
    pub source_id: i64,
    pub cover_url: Option<String>,
    pub local_cover_path: Option<String>,
}

/// Indexes this source's library by normalised title.
///
/// A backup entry's stored id stops addressing its row once the resolve job
/// rewrites `source_manga_id`, and a manga added by browsing never carried that
/// id at all, so the title is what is left to match on.
///
/// Built once per source rather than per entry: a miss is the common case on a
/// first import, and querying per entry makes that quadratic.
pub(crate) async fn source_title_index(
    db: &SqlitePool,
    source_id: i64,
) -> Result<std::collections::HashMap<String, Vec<i64>>> {
    let rows = sqlx::query!(
        "SELECT id, name FROM manga WHERE source_id = ? AND deleted_at IS NULL",
        source_id
    )
    .fetch_all(db)
    .await?;

    let mut index: std::collections::HashMap<String, Vec<i64>> = Default::default();
    for row in rows {
        let key = normalise_title(&row.name);
        if !key.is_empty() {
            index.entry(key).or_default().push(row.id);
        }
    }
    Ok(index)
}

pub fn normalise_title(title: &str) -> String {
    let lower = title.to_lowercase();
    let stripped = lower
        .strip_prefix("the ")
        .or_else(|| lower.strip_prefix("a "))
        .or_else(|| lower.strip_prefix("an "))
        .unwrap_or(&lower);

    let no_suffix = {
        let patterns = [", vol.", " vol.", ", volume ", " volume ", ", ch.", " ch."];
        let mut s = stripped.to_string();
        for p in patterns {
            if let Some(idx) = s.find(p) {
                s.truncate(idx);
                break;
            }
        }
        s
    };

    no_suffix
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) const DUPLICATE_THRESHOLD: f64 = 0.85;

const DIFFERENT_NUMBERS_CAP: f64 = 0.5;
const MAX_SEQUEL_NUMBER: u32 = 20;

fn is_year(token: &str) -> bool {
    token.len() == 4
        && token
            .parse::<u32>()
            .is_ok_and(|y| (1900..=2099).contains(&y))
}

fn is_number(token: &str) -> bool {
    !token.is_empty() && token.chars().all(|c| c.is_ascii_digit())
}

fn ends_in_sequel_number(tokens: &[&str]) -> bool {
    tokens
        .last()
        .is_some_and(|t| is_number(t) && t.parse::<u32>().is_ok_and(|n| n <= MAX_SEQUEL_NUMBER))
}

fn years<'a>(tokens: &[&'a str]) -> Vec<&'a str> {
    tokens.iter().copied().filter(|t| is_year(t)).collect()
}

fn undated<'a>(tokens: &[&'a str]) -> Vec<&'a str> {
    tokens.iter().copied().filter(|t| !is_year(t)).collect()
}

fn plain_numbers<'a>(tokens: &[&'a str]) -> Vec<&'a str> {
    tokens
        .iter()
        .copied()
        .filter(|t| is_number(t) && !is_year(t))
        .collect()
}

fn numbers_conflict(a: &[&str], b: &[&str]) -> bool {
    let (years_a, years_b) = (years(a), years(b));
    if !years_a.is_empty() && !years_b.is_empty() && years_a != years_b {
        return true;
    }
    let (numbers_a, numbers_b) = (plain_numbers(a), plain_numbers(b));
    match (numbers_a.is_empty(), numbers_b.is_empty()) {
        (false, false) => numbers_a != numbers_b,
        (true, false) => ends_in_sequel_number(&undated(b)),
        (false, true) => ends_in_sequel_number(&undated(a)),
        (true, true) => false,
    }
}

fn score_titles(a: &str, b: &str, metric: fn(&str, &str) -> f64) -> f64 {
    let (a, b) = (normalise_title(a), normalise_title(b));
    let a_tokens: Vec<&str> = a.split_whitespace().collect();
    let b_tokens: Vec<&str> = b.split_whitespace().collect();
    let (a_text, b_text) = (undated(&a_tokens).join(" "), undated(&b_tokens).join(" "));
    if a_text.is_empty() || b_text.is_empty() {
        return 0.0;
    }
    let score = metric(&a_text, &b_text);
    if numbers_conflict(&a_tokens, &b_tokens) {
        score.min(DIFFERENT_NUMBERS_CAP)
    } else {
        score
    }
}

pub(crate) fn duplicate_title_score(a: &str, b: &str) -> f64 {
    score_titles(a, b, strsim::jaro_winkler)
}

pub fn title_similarity(a: &str, b: &str) -> f64 {
    score_titles(a, b, strsim::normalized_levenshtein)
}

/// Returns manga in the library that are similar to `title`/`authors`.
/// `exclude_manga_id` skips the manga itself (pass when checking existing manga for
/// the duplicates scan; pass `None` when checking at import time).
pub async fn find_similar_manga(
    pool: &SqlitePool,
    title: &str,
    authors: &[String],
    exclude_manga_id: Option<MangaId>,
) -> Result<Vec<SimilarMangaHit>> {
    let total: i64 = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM manga WHERE id NOT IN (SELECT id FROM orphaned_manga) AND deleted_at IS NULL"
    )
    .fetch_one(pool)
    .await?;

    if total > 5_000 {
        tracing::warn!("Library has {total} manga — skipping duplicate check (threshold: 5000)");
        return Ok(vec![]);
    }

    let norm = normalise_title(title);
    let first_word = norm.split_whitespace().next().unwrap_or(&norm).to_string();

    struct CandidateRow {
        id: MangaId,
        name: String,
        source_id: i64,
        source_name: String,
    }

    let candidates = if let Some(excl) = exclude_manga_id {
        sqlx::query_as!(
            CandidateRow,
            "SELECT m.id AS \"id!: MangaId\", m.name AS \"name!: String\", m.source_id AS \"source_id!: i64\", \
                    s.name AS source_name FROM series m JOIN sources s ON s.id = m.source_id \
             WHERE m.id NOT IN (SELECT id FROM orphaned_manga) AND m.deleted_at IS NULL AND m.id != ? AND m.name LIKE '%' || ? || '%'",
            excl,
            first_word
        )
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query_as!(
            CandidateRow,
            "SELECT m.id AS \"id!: MangaId\", m.name AS \"name!: String\", m.source_id AS \"source_id!: i64\", \
                    s.name AS source_name FROM series m JOIN sources s ON s.id = m.source_id \
             WHERE m.id NOT IN (SELECT id FROM orphaned_manga) AND m.deleted_at IS NULL AND m.name LIKE '%' || ? || '%'",
            first_word
        )
        .fetch_all(pool)
        .await?
    };

    let mut hits = Vec::new();

    for c in candidates {
        let sim = duplicate_title_score(title, &c.name);
        if sim >= DUPLICATE_THRESHOLD {
            let author_match = if !authors.is_empty() {
                let db_authors: Vec<String> = sqlx::query_scalar!(
                    "SELECT p.name FROM series_people mp \
                     JOIN people p ON mp.person_id = p.id \
                     WHERE mp.manga_id = ?",
                    c.id
                )
                .fetch_all(pool)
                .await
                .unwrap_or_default();

                authors.iter().any(|a| {
                    db_authors.iter().any(|db_a| {
                        strsim::jaro_winkler(&a.to_lowercase(), &db_a.to_lowercase()) >= 0.80
                    })
                })
            } else {
                false
            };

            hits.push(SimilarMangaHit {
                id: c.id,
                name: c.name,
                source_id: c.source_id,
                source_name: c.source_name,
                similarity: sim,
                author_match,
            });
        }
    }

    hits.sort_by(|a, b| {
        b.similarity
            .partial_cmp(&a.similarity)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(hits)
}

/// Called after every successful manga insert. Finds similar manga and persists
/// the pairs to `duplicate_pairs`. Existing rows (including dismissed ones) are
/// left untouched via `INSERT OR IGNORE`.
pub async fn record_duplicates_for_manga(pool: &SqlitePool, new_manga_id: MangaId) -> Result<()> {
    struct TitleRow {
        name: String,
    }
    let row = sqlx::query_as!(
        TitleRow,
        "SELECT name AS \"name!: String\" FROM series WHERE id = ?",
        new_manga_id
    )
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else { return Ok(()) };

    let authors: Vec<String> = sqlx::query_scalar!(
        "SELECT p.name FROM series_people mp \
         JOIN people p ON mp.person_id = p.id WHERE mp.manga_id = ?",
        new_manga_id
    )
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    let hits = find_similar_manga(pool, &row.name, &authors, Some(new_manga_id)).await?;

    for hit in hits {
        let (a, b) = if new_manga_id.0 < hit.id.0 {
            (new_manga_id, hit.id)
        } else {
            (hit.id, new_manga_id)
        };
        let author_match = hit.author_match;
        let sim = hit.similarity;
        sqlx::query!(
            "INSERT OR IGNORE INTO duplicate_pairs \
             (manga_a_id, manga_b_id, similarity, author_match) VALUES (?, ?, ?, ?)",
            a,
            b,
            sim,
            author_match
        )
        .execute(pool)
        .await?;
    }

    Ok(())
}

/// Read persisted (non-dismissed) duplicate pairs from the DB, joining manga details.
pub(crate) async fn list_duplicate_pairs(pool: &SqlitePool) -> Result<Vec<DuplicatePair>> {
    struct PairRow {
        manga_a_id: MangaId,
        name_a: String,
        source_id_a: i64,
        cover_url_a: Option<String>,
        local_cover_path_a: Option<String>,
        manga_b_id: MangaId,
        name_b: String,
        source_id_b: i64,
        cover_url_b: Option<String>,
        local_cover_path_b: Option<String>,
        similarity: f64,
        author_match: bool,
    }

    let rows: Vec<PairRow> = sqlx::query_as!(
        PairRow,
        r#"SELECT
            dp.manga_a_id,
            ma.name AS "name_a!: String",
            ma.source_id AS source_id_a,
            ma.cover_url AS cover_url_a,
            ma.local_cover_path AS local_cover_path_a,
            dp.manga_b_id,
            mb.name AS "name_b!: String",
            mb.source_id AS source_id_b,
            mb.cover_url AS cover_url_b,
            mb.local_cover_path AS local_cover_path_b,
            dp.similarity AS "similarity: f64",
            dp.author_match AS "author_match: bool"
           FROM duplicate_pairs dp
           JOIN series ma ON ma.id = dp.manga_a_id
           JOIN series mb ON mb.id = dp.manga_b_id
           WHERE dp.dismissed = FALSE
             AND ma.id NOT IN (SELECT id FROM orphaned_manga)
             AND mb.id NOT IN (SELECT id FROM orphaned_manga)
             AND ma.deleted_at IS NULL
             AND mb.deleted_at IS NULL
           ORDER BY dp.similarity DESC"#
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| DuplicatePair {
            manga_a: MangaSummary {
                id: r.manga_a_id,
                name: r.name_a,
                source_id: r.source_id_a,
                cover_url: r.cover_url_a,
                local_cover_path: r.local_cover_path_a,
            },
            manga_b: MangaSummary {
                id: r.manga_b_id,
                name: r.name_b,
                source_id: r.source_id_b,
                cover_url: r.cover_url_b,
                local_cover_path: r.local_cover_path_b,
            },
            similarity: r.similarity,
            author_match: r.author_match,
        })
        .collect())
}

/// Mark a pair as dismissed. Canonical ordering is enforced so callers can pass
/// the IDs in either order.
pub(crate) async fn dismiss_duplicate_pair(
    pool: &SqlitePool,
    manga_id_x: MangaId,
    manga_id_y: MangaId,
) -> Result<()> {
    let (a, b) = if manga_id_x.0 < manga_id_y.0 {
        (manga_id_x, manga_id_y)
    } else {
        (manga_id_y, manga_id_x)
    };
    sqlx::query!(
        "UPDATE duplicate_pairs SET dismissed = TRUE \
         WHERE manga_a_id = ? AND manga_b_id = ?",
        a,
        b
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Full-library rescan: computes all pairs O(n²) and persists new ones.
/// Existing rows (including dismissed ones) are left untouched via INSERT OR IGNORE.
/// Returns the number of new pairs recorded.
pub async fn scan_and_persist_duplicates(pool: &SqlitePool) -> Result<u32> {
    let total: i64 = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM manga WHERE id NOT IN (SELECT id FROM orphaned_manga) AND deleted_at IS NULL"
    )
    .fetch_one(pool)
    .await?;

    if total > 5_000 {
        tracing::warn!("Library has {total} manga — duplicate scan skipped (threshold: 5000)");
        return Ok(0);
    }

    struct Row {
        id: i64,
        name: String,
    }

    let all = sqlx::query_as!(
        Row,
        "SELECT id AS \"id!: i64\", name AS \"name!: String\" FROM series WHERE id NOT IN (SELECT id FROM orphaned_manga) AND deleted_at IS NULL"
    )
    .fetch_all(pool)
    .await?;

    let mut new_pairs: u32 = 0;
    let mut seen: std::collections::HashSet<(i64, i64)> = Default::default();

    for a in &all {
        let norm_a = normalise_title(&a.name);
        let first_word = norm_a
            .split_whitespace()
            .next()
            .unwrap_or(&norm_a)
            .to_string();

        for b in &all {
            if b.id <= a.id {
                continue;
            }
            if !b.name.to_lowercase().contains(&first_word) {
                continue;
            }
            let key = (a.id, b.id);
            if seen.contains(&key) {
                continue;
            }
            let sim = duplicate_title_score(&a.name, &b.name);
            if sim < DUPLICATE_THRESHOLD {
                continue;
            }
            seen.insert(key);

            let authors_a: Vec<String> = sqlx::query_scalar!(
                "SELECT p.name FROM series_people mp \
                 JOIN people p ON mp.person_id = p.id WHERE mp.manga_id = ?",
                a.id
            )
            .fetch_all(pool)
            .await
            .unwrap_or_default();

            let authors_b: Vec<String> = sqlx::query_scalar!(
                "SELECT p.name FROM series_people mp \
                 JOIN people p ON mp.person_id = p.id WHERE mp.manga_id = ?",
                b.id
            )
            .fetch_all(pool)
            .await
            .unwrap_or_default();

            let author_match = authors_a.iter().any(|aa| {
                authors_b
                    .iter()
                    .any(|ab| strsim::jaro_winkler(&aa.to_lowercase(), &ab.to_lowercase()) >= 0.80)
            });

            let affected = sqlx::query!(
                "INSERT OR IGNORE INTO duplicate_pairs \
                 (manga_a_id, manga_b_id, similarity, author_match) VALUES (?, ?, ?, ?)",
                a.id,
                b.id,
                sim,
                author_match
            )
            .execute(pool)
            .await?
            .rows_affected();

            if affected == 1 {
                new_pairs += 1;
            }
        }
    }

    Ok(new_pairs)
}

/// Merge two manga: `keep_id` takes over what it lacks from `discard_id`, which moves to the trash.
pub(crate) async fn merge_manga(pool: &SqlitePool, keep_id: i64, discard_id: i64) -> Result<()> {
    if keep_id == discard_id {
        return Err(ServiceError::Validation(
            "keep_id and discard_id must be different".into(),
        ));
    }

    let mut tx = pool.begin().await?;
    let present = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM manga WHERE id IN (?, ?) AND deleted_at IS NULL",
        keep_id,
        discard_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if present != 2 {
        return Err(ServiceError::NotFound("One or both manga not found".into()));
    }

    carry_over_chapters(&mut tx, keep_id, discard_id).await?;
    carry_over_personal(&mut tx, keep_id, discard_id).await?;
    carry_over_edits(&mut tx, keep_id, discard_id).await?;
    carry_over_settings(&mut tx, keep_id, discard_id).await?;
    super::library::removal::move_to_trash(&mut tx, discard_id).await?;

    tx.commit().await?;
    Ok(())
}

async fn carry_over_chapters(tx: &mut SqliteConnection, keep: i64, from: i64) -> Result<()> {
    let pairs: Vec<(i64, i64)> = sqlx::query!(
        r#"SELECT from_id AS "from_id!: i64", keep_id AS "keep_id!: i64" FROM (
               SELECT d.id AS from_id, k.id AS keep_id, ROW_NUMBER() OVER (
                   PARTITION BY d.id
                   ORDER BY k.is_orphaned, k.scanlator IS d.scanlator DESC,
                            k.language = d.language DESC, k.download_status = 2 DESC, k.id
               ) AS choice
               FROM chapters d
               JOIN chapters k ON k.manga_id = ?1 AND k.chapter_number = d.chapter_number
               WHERE d.manga_id = ?2
           ) WHERE choice = 1"#,
        keep,
        from
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|m| (m.from_id, m.keep_id))
    .collect();
    carry_over_reading(tx, &pairs).await
}

async fn carry_over_reading(tx: &mut SqliteConnection, pairs: &[(i64, i64)]) -> Result<()> {
    let pairs = serde_json::to_string(pairs)
        .map_err(|e| ServiceError::Internal(format!("Could not list chapters: {e}")))?;

    sqlx::query!(
        "INSERT INTO user_chapter_tracking (user_id, chapter_id, is_read, last_page_read, last_read_at) \
         SELECT t.user_id, p.value ->> 1, MAX(t.is_read), MAX(t.last_page_read), MAX(t.last_read_at) \
         FROM json_each(?) p JOIN user_chapter_tracking t ON t.chapter_id = p.value ->> 0 \
         WHERE TRUE GROUP BY t.user_id, p.value ->> 1 \
         ON CONFLICT(user_id, chapter_id) DO UPDATE SET \
           is_read = MAX(is_read, excluded.is_read), \
           last_page_read = MAX(last_page_read, excluded.last_page_read), \
           last_read_at = COALESCE(MAX(last_read_at, excluded.last_read_at), last_read_at, excluded.last_read_at)",
        pairs
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT OR IGNORE INTO user_chapter_notes (user_id, chapter_id, note, updated_at) \
         SELECT t.user_id, p.value ->> 1, t.note, t.updated_at \
         FROM json_each(?) p JOIN user_chapter_notes t ON t.chapter_id = p.value ->> 0",
        pairs
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT OR IGNORE INTO user_page_bookmarks (user_id, chapter_id, page_index, created_at) \
         SELECT t.user_id, p.value ->> 1, t.page_index, t.created_at \
         FROM json_each(?) p JOIN user_page_bookmarks t ON t.chapter_id = p.value ->> 0",
        pairs
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

pub(super) async fn move_reading(tx: &mut SqliteConnection, pairs: &[(i64, i64)]) -> Result<()> {
    carry_over_reading(tx, pairs).await?;
    for (from, to) in pairs {
        sqlx::query!(
            "DELETE FROM user_chapter_tracking WHERE chapter_id = ?",
            from
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!("DELETE FROM user_page_bookmarks WHERE chapter_id = ?", from)
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            "DELETE FROM user_chapter_notes WHERE chapter_id = ? AND EXISTS ( \
               SELECT 1 FROM user_chapter_notes n WHERE n.chapter_id = ? \
                 AND n.user_id = user_chapter_notes.user_id AND n.note = user_chapter_notes.note)",
            from,
            to
        )
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

async fn carry_over_personal(tx: &mut SqliteConnection, keep: i64, from: i64) -> Result<()> {
    sqlx::query!(
        "INSERT INTO user_manga_tracking \
           (user_id, manga_id, status, score, tracking_enabled, last_seen_at, reading_direction, \
            notify_new_chapters, followed, reader_prefs) \
         SELECT user_id, ?1, status, score, tracking_enabled, last_seen_at, reading_direction, \
                notify_new_chapters, followed, reader_prefs \
         FROM user_manga_tracking WHERE manga_id = ?2 \
         ON CONFLICT(user_id, manga_id) DO UPDATE SET \
           status = COALESCE(status, excluded.status), \
           score = COALESCE(score, excluded.score), \
           tracking_enabled = COALESCE(tracking_enabled, excluded.tracking_enabled), \
           notify_new_chapters = MIN(notify_new_chapters, excluded.notify_new_chapters), \
           followed = COALESCE(followed, excluded.followed), \
           reader_prefs = COALESCE(reader_prefs, excluded.reader_prefs)",
        keep,
        from
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT OR IGNORE INTO user_manga_notes (user_id, manga_id, note) \
         SELECT user_id, ?, note FROM user_manga_notes WHERE manga_id = ?",
        keep,
        from
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT OR IGNORE INTO tracker_manga_mappings (user_id, tracker_id, manga_id, tracker_manga_id) \
         SELECT user_id, tracker_id, ?, tracker_manga_id FROM tracker_manga_mappings WHERE manga_id = ?",
        keep,
        from
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn carry_over_edits(tx: &mut SqliteConnection, keep: i64, from: i64) -> Result<()> {
    sqlx::query!(
        "INSERT INTO manga_local_authors (manga_id, name, role) \
         SELECT k.id, a.name, a.role FROM manga k, manga d \
         JOIN manga_local_authors a ON a.manga_id = d.id \
         WHERE k.id = ? AND d.id = ? \
           AND CASE a.role WHEN 'author' THEN d.authors_overridden AND NOT k.authors_overridden \
                           ELSE d.artists_overridden AND NOT k.artists_overridden END",
        keep,
        from
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO manga_local_tags (manga_id, name) \
         SELECT k.id, t.name FROM manga k, manga d JOIN manga_local_tags t ON t.manga_id = d.id \
         WHERE k.id = ? AND d.id = ? AND d.tags_overridden AND NOT k.tags_overridden",
        keep,
        from
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE manga SET \
           local_name = COALESCE(manga.local_name, d.local_name), \
           local_description = COALESCE(manga.local_description, d.local_description), \
           local_status = COALESCE(manga.local_status, d.local_status), \
           authors_overridden = MAX(manga.authors_overridden, d.authors_overridden), \
           artists_overridden = MAX(manga.artists_overridden, d.artists_overridden), \
           tags_overridden = MAX(manga.tags_overridden, d.tags_overridden) \
         FROM (SELECT * FROM manga WHERE id = ?2) AS d WHERE manga.id = ?1",
        keep,
        from
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn carry_over_settings(tx: &mut SqliteConnection, keep: i64, from: i64) -> Result<()> {
    sqlx::query!(
        "INSERT OR IGNORE INTO manga_categories (manga_id, category_id) \
         SELECT ?, category_id FROM manga_categories WHERE manga_id = ?",
        keep,
        from
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO download_rules (manga_id, rule_type, value, priority) \
         SELECT ?1, rule_type, value, priority FROM download_rules \
         WHERE manga_id = ?2 AND NOT EXISTS (SELECT 1 FROM download_rules WHERE manga_id = ?1)",
        keep,
        from
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE manga SET scanlator_mode = (SELECT scanlator_mode FROM manga WHERE id = ?2) \
         WHERE id = ?1 AND EXISTS (SELECT 1 FROM scanlator_preferences WHERE manga_id = ?2) \
           AND NOT EXISTS (SELECT 1 FROM scanlator_preferences WHERE manga_id = ?1)",
        keep,
        from
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO scanlator_preferences (manga_id, scanlator, priority, blocked) \
         SELECT ?1, scanlator, priority, blocked FROM scanlator_preferences \
         WHERE manga_id = ?2 AND NOT EXISTS (SELECT 1 FROM scanlator_preferences WHERE manga_id = ?1)",
        keep,
        from
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT OR IGNORE INTO webhook_manga_overrides (webhook_id, manga_id, enabled) \
         SELECT webhook_id, ?, enabled FROM webhook_manga_overrides WHERE manga_id = ?",
        keep,
        from
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT OR IGNORE INTO manga_external_ids (manga_id, provider, external_id) \
         SELECT ?, provider, external_id FROM manga_external_ids WHERE manga_id = ?",
        keep,
        from
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

impl super::AppService {
    pub async fn list_duplicates(&self) -> Result<Vec<DuplicatePair>> {
        list_duplicate_pairs(&self.db).await
    }

    pub async fn merge_duplicate(
        &self,
        keep_id: i64,
        discard_id: i64,
        user_id: UserId,
    ) -> Result<()> {
        merge_manga(&self.db, keep_id, discard_id).await?;
        self.carry_over_cover(MangaId(keep_id), MangaId(discard_id))
            .await
            .unwrap_or_else(|e| {
                tracing::warn!("Could not take over the cover of manga {discard_id}: {e}");
            });
        self.update_manga_fts(MangaId(keep_id)).await?;
        self.invalidate_library();
        self.audit(
            Some(user_id),
            "manga.merge_duplicate",
            None,
            Some(serde_json::json!({ "keep": keep_id, "discard": discard_id })),
        )
        .await;
        Ok(())
    }

    pub async fn scan_duplicates(&self, user_id: UserId) -> Result<u32> {
        let new_pairs = scan_and_persist_duplicates(&self.db).await?;
        self.audit(
            Some(user_id),
            "library.duplicates_scan",
            None,
            Some(serde_json::json!({ "new_pairs": new_pairs })),
        )
        .await;
        Ok(new_pairs)
    }

    pub async fn dismiss_duplicate(&self, a: MangaId, b: MangaId) -> Result<()> {
        dismiss_duplicate_pair(&self.db, a, b).await
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::normalise_title;

    #[test]
    fn a_numbered_sequel_is_not_flagged_as_a_duplicate() {
        use super::{DUPLICATE_THRESHOLD, duplicate_title_score};
        for (a, b) in [
            ("Solo Leveling", "Solo Leveling 2"),
            ("Kaiju No. 8", "Kaiju No. 9"),
            ("Hellsing (1997)", "Hellsing (2006)"),
        ] {
            let score = duplicate_title_score(a, b);
            assert!(score < DUPLICATE_THRESHOLD, "{a:?} vs {b:?} scored {score}");
        }
    }

    #[test]
    fn a_shortened_title_is_still_a_possible_duplicate() {
        use super::{DUPLICATE_THRESHOLD, duplicate_title_score};
        for (a, b) in [
            ("Omniscient Reader's Viewpoint", "Omniscient Reader"),
            ("Kaiju No. 8", "Kaiju No 8"),
            ("The Promised Neverland (2019)", "The Promised Neverland"),
            ("Mob Psycho 100", "Mob Psycho 100 (2012)"),
        ] {
            let score = duplicate_title_score(a, b);
            assert!(
                score >= DUPLICATE_THRESHOLD,
                "{a:?} vs {b:?} scored {score}"
            );
        }
    }

    #[test]
    fn strips_leading_the() {
        assert_eq!(normalise_title("The Title"), normalise_title("Title"));
    }

    #[test]
    fn strips_leading_a() {
        assert_eq!(normalise_title("A Story"), normalise_title("Story"));
    }

    #[test]
    fn strips_leading_an() {
        assert_eq!(
            normalise_title("An Adventure"),
            normalise_title("Adventure")
        );
    }

    #[test]
    fn lowercases_output() {
        assert_eq!(normalise_title("My Manga"), normalise_title("my manga"));
    }

    #[test]
    fn strips_punctuation() {
        assert_eq!(normalise_title("My: Manga!"), normalise_title("My Manga"));
    }

    #[test]
    fn strips_vol_suffix() {
        assert_eq!(
            normalise_title("My Manga, Vol. 3"),
            normalise_title("My Manga")
        );
    }

    #[test]
    fn strips_volume_suffix() {
        assert_eq!(
            normalise_title("My Manga, Volume 1"),
            normalise_title("My Manga")
        );
    }

    #[test]
    fn strips_ch_suffix() {
        assert_eq!(
            normalise_title("My Manga Ch. 5"),
            normalise_title("My Manga")
        );
    }

    #[test]
    fn collapses_whitespace() {
        assert_eq!(normalise_title("foo  bar   baz"), "foo bar baz");
    }

    #[test]
    fn empty_input_returns_empty() {
        assert_eq!(normalise_title(""), "");
    }
}
