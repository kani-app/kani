use std::path::Path;

use crate::{
    commands::publish::{
        Destination, SignedArtifact, add_to_repository, artifact_format, installable, load_index,
    },
    error::CliError,
    signing,
};

pub fn run_init(repo_dir: &Path, name: &str, maintainer_key_path: &Path) -> Result<(), CliError> {
    std::fs::create_dir_all(repo_dir)?;
    std::fs::create_dir_all(repo_dir.join("extensions"))?;

    let (key_bytes, key_b64) = signing::load_verifying_key(maintainer_key_path)?;
    let fp = signing::key_fingerprint(&key_bytes);

    let index = crate::commands::publish::RepoIndex {
        name: name.to_string(),
        maintainer_key: key_b64,
        extensions: vec![],
    };

    let index_json = serde_json::to_string_pretty(&index)
        .map_err(|e| CliError::Other(format!("Failed to serialise index.json: {e}")))?;
    std::fs::write(repo_dir.join("index.json"), index_json.as_bytes())?;

    println!("Initialised repository '{name}'");
    println!("  Directory:   {}", repo_dir.display());
    println!("  Fingerprint: {fp}");
    println!();
    println!("Sign index.json by running: kani-cli publish --repo-sign-key <maintainer.key> ...");

    Ok(())
}

pub(crate) fn run_show_fingerprint(key_path: &Path) -> Result<(), CliError> {
    let (key_bytes, _) = signing::load_verifying_key(key_path)?;
    let fp = signing::key_fingerprint(&key_bytes);
    println!("{fp}");
    Ok(())
}

pub fn run_verify(repo_dir: &Path, repo_key_path: Option<&Path>) -> Result<(), CliError> {
    let (index, index_bytes) = load_index(repo_dir)?;

    let maintainer_pub_b64 = if let Some(key_path) = repo_key_path {
        let (_, b64) = signing::load_verifying_key(key_path)?;
        b64
    } else {
        index.maintainer_key.clone()
    };

    let sig_path = repo_dir.join("index.json.sig");
    if !sig_path.exists() {
        return Err(CliError::Other(
            "index.json.sig not found — run publish with --repo-sign-key to sign the index"
                .to_string(),
        ));
    }
    let sig_b64 = std::fs::read_to_string(&sig_path)
        .map_err(|e| CliError::Other(format!("Failed to read index.json.sig: {e}")))?;
    let sig_b64 = sig_b64.trim();

    signing::verify_artifact(&index_bytes, &maintainer_pub_b64, sig_b64)
        .map_err(|e| CliError::Other(format!("index.json signature invalid: {e}")))?;

    println!("index.json: OK (maintainer signature valid)");

    let mut failures = 0usize;

    for entry in &index.extensions {
        let artifact_path = if entry.url.starts_with("http://") || entry.url.starts_with("https://")
        {
            return Err(CliError::Other(format!(
                "Extension '{}' has an absolute URL '{}'; repo verify only works on local repositories",
                entry.id, entry.url
            )));
        } else {
            repo_dir.join(&entry.url)
        };

        match std::fs::read(&artifact_path) {
            Ok(bytes) => {
                let mut ok = true;

                if let Err(e) = signing::verify_sha256(&bytes, &entry.sha256) {
                    eprintln!("FAIL {}@{}: {e}", entry.id, entry.version);
                    ok = false;
                } else if let Err(e) =
                    signing::verify_artifact(&bytes, &entry.author_key, &entry.signature)
                {
                    eprintln!(
                        "FAIL {}@{}: author signature invalid: {e}",
                        entry.id, entry.version
                    );
                    ok = false;
                }

                if ok {
                    println!("{}@{}: OK", entry.id, entry.version);
                } else {
                    failures += 1;
                }
            }
            Err(e) => {
                eprintln!(
                    "FAIL {}@{}: cannot read '{}': {e}",
                    entry.id,
                    entry.version,
                    artifact_path.display()
                );
                failures += 1;
            }
        }
    }

    if failures > 0 {
        return Err(CliError::Other(format!(
            "{failures} extension(s) failed verification"
        )));
    }

    println!(
        "\nAll {} extension(s) verified successfully.",
        index.extensions.len()
    );
    Ok(())
}

pub fn run_list(repo_dir: &Path) -> Result<(), CliError> {
    let (index, _) = load_index(repo_dir)?;
    if index.extensions.is_empty() {
        println!("Repository '{}' has no extensions.", index.name);
        return Ok(());
    }
    println!("Repository: {}", index.name);
    println!("\n{:<32} {:<12} {:<8}", "ID", "VERSION", "FORMAT");
    println!("{}", "-".repeat(54));
    for entry in &index.extensions {
        println!("{:<32} {:<12} {:<8}", entry.id, entry.version, entry.format);
    }
    println!("\n{} extension(s).", index.extensions.len());
    Ok(())
}

pub fn run_add(
    artifact_path: &Path,
    author_key_path: &Path,
    repo_dir: &Path,
    min_kani_version: Option<&str>,
    repo_sign_key: Option<&Path>,
    force: bool,
) -> Result<(), CliError> {
    let format = artifact_format(artifact_path)?;
    let bytes = std::fs::read(artifact_path)?;

    let mut sig_path = artifact_path.as_os_str().to_owned();
    sig_path.push(".sig");
    let signature = std::fs::read_to_string(&sig_path).map_err(|e| {
        CliError::Other(format!(
            "Failed to read signature file '{}': {e}",
            Path::new(&sig_path).display()
        ))
    })?;
    let signature = signature.trim().to_string();

    let (_, author_key) = signing::load_verifying_key(author_key_path)?;
    signing::verify_artifact(&bytes, &author_key, &signature)
        .map_err(|e| CliError::Other(format!("Artifact signature invalid: {e}")))?;

    let identity = installable(artifact_path, min_kani_version)?;
    let id = identity.id.clone();
    let path = add_to_repository(
        identity,
        SignedArtifact {
            format,
            bytes,
            signature,
            author_key,
        },
        &Destination {
            repo_dir,
            repo_sign_key,
            force,
        },
    )?;
    println!("Added {id} to {}", path.display());
    Ok(())
}
