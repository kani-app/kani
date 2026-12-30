//! Holds the machine-checkable rules in `docs/docs/developer/one-way.md`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn rust_sources(root: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(root).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn lines_containing(crate_name: &str, needles: &[&str]) -> BTreeMap<String, usize> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(crate_name)
        .join("src");
    let mut files = Vec::new();
    rust_sources(&root, &mut files);
    assert!(files.len() > 10, "found {} files", files.len());
    let mut counts = BTreeMap::new();
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        let count = source
            .lines()
            .filter(|line| needles.iter().any(|needle| line.contains(needle)))
            .count();
        if count > 0 {
            let name = file.strip_prefix(&root).unwrap().to_string_lossy();
            counts.insert(name.replace('\\', "/"), count);
        }
    }
    counts
}

#[test]
fn handlers_leave_sql_to_the_service() {
    let found = lines_containing("kani-web", &["sqlx::query", "sqlx::raw_sql"]);
    let allowed = BTreeMap::from([
        ("auth.rs", 28),
        ("rate_limit.rs", 6),
        ("rest/admin.rs", 5),
        ("rest/auth.rs", 3),
        ("rest/library.rs", 1),
        ("rest/mod.rs", 1),
        ("rest/sources.rs", 2),
    ]);
    let allowed: BTreeMap<String, usize> = allowed
        .into_iter()
        .map(|(file, count)| (file.to_owned(), count))
        .collect();
    assert_eq!(
        found, allowed,
        "new queries belong in kani-app; lower a count here when one moves there"
    );
}

#[test]
fn only_activation_makes_a_source_live() {
    let found = lines_containing("kani-app", &["sources.hot_swap("]);
    let files: Vec<&str> = found.keys().map(String::as_str).collect();
    assert_eq!(files, ["service/activation.rs"]);
}

#[test]
fn only_removal_takes_a_series_out_of_the_library() {
    let found = lines_containing("kani-app", &["DELETE FROM manga ", "DELETE FROM manga\""]);
    let files: Vec<&str> = found.keys().map(String::as_str).collect();
    assert_eq!(files, ["service/backup.rs", "service/library/removal.rs"]);
}

fn reads_details_of_the_source(query: &str) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
    let words: Vec<&str> = query
        .split(|c| !is_word(c))
        .filter(|w| !w.is_empty())
        .collect();
    if words
        .iter()
        .any(|w| w.contains("manga_tags") || w.contains("manga_people"))
    {
        return true;
    }
    words.windows(3).enumerate().any(|(at, w)| {
        if !matches!(w[0], "FROM" | "JOIN") || w[1] != "manga" {
            return false;
        }
        let bare = w[2].chars().all(char::is_uppercase);
        let selected = words[..at].rsplit(|w| *w == "SELECT").next();
        ["name", "description", "status"].iter().any(|field| {
            if bare {
                selected.is_some_and(|s| s.contains(field))
            } else {
                words.contains(&format!("{}.{field}", w[2]).as_str())
            }
        })
    })
}

#[test]
fn edits_to_a_series_are_read_from_the_series_view() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kani-app/src");
    let mut files = vec![];
    rust_sources(&root, &mut files);
    let mut found = BTreeMap::new();
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        let queries = source
            .split("sqlx::")
            .skip(1)
            .map(|q| q.split(".fetch").next().unwrap_or(q))
            .map(|q| q.split(".execute").next().unwrap_or(q))
            .filter(|q| reads_details_of_the_source(q))
            .count();
        if queries > 0 {
            let name = file.strip_prefix(&root).unwrap().display().to_string();
            found.insert(name, queries);
        }
    }
    let expected = [
        ("jobs/import_resolve.rs", 1),
        ("service/backup.rs", 1),
        ("service/backup_made.rs", 1),
        ("service/chapters.rs", 1),
        ("service/dedup.rs", 1),
        ("service/downloads.rs", 2),
        ("service/import/tachiyomi.rs", 2),
        ("service/integrity.rs", 2),
        ("service/library/crud.rs", 2),
        ("service/library/removal.rs", 2),
        ("service/library/scan.rs", 6),
        ("service/migration.rs", 4),
        ("service/replacement.rs", 1),
    ];
    let expected = expected.map(|(file, n)| (file.to_string(), n));
    assert_eq!(found, BTreeMap::from(expected));
}

#[test]
fn a_query_for_the_details_of_the_source_is_recognised() {
    for (query, expected) in [
        ("SELECT m.id, m.name FROM manga m", true),
        (
            "SELECT c.id FROM chapters c JOIN manga x ON x.id = c.manga_id ORDER BY x.name",
            true,
        ),
        ("SELECT id, name FROM manga WHERE id = ?", true),
        ("SELECT t.name FROM manga_tags mt JOIN tags t", true),
        (
            "SELECT s.name FROM manga m JOIN sources s ON s.id = m.source_id",
            false,
        ),
        ("SELECT m.id, m.name FROM series m", false),
        ("SELECT id FROM manga WHERE id = ?", false),
        (
            "SELECT name FROM sources WHERE id IN (SELECT source_id FROM manga WHERE id = ?)",
            false,
        ),
    ] {
        assert_eq!(reads_details_of_the_source(query), expected, "{query}");
    }
}
