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
