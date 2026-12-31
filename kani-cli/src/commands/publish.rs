use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::check::{self, Identity};
use crate::{error::CliError, signing};

#[derive(Debug, Serialize, Deserialize, Default)]
/// Signed repository index written as `index.json`.
pub struct RepoIndex {
    pub name: String,
    pub maintainer_key: String,
    #[serde(default)]
    pub extensions: Vec<RepoEntry>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
/// One installable extension artifact and its integrity/signature metadata.
pub struct RepoEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub format: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nsfw: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_kani_version: Option<String>,
    pub sha256: String,
    pub signature: String,
    pub author_key: String,
    pub url: String,
}

/// What the caller says a `.wasm` artifact is, checked against what it reports about itself.
#[derive(Debug, Default, Clone)]
pub struct WasmMetadata {
    pub id: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub nsfw: bool,
}

impl WasmMetadata {
    fn check(&self, identity: &Identity) -> Result<(), CliError> {
        let stated = [
            ("--ext-id", &self.id, &identity.id),
            ("--ext-name", &self.name, &identity.name),
            ("--ext-version", &self.version, &identity.version),
        ];
        for (flag, stated, own) in stated {
            if let Some(stated) = stated
                && stated != own
            {
                return Err(CliError::Other(format!(
                    "{flag} is '{stated}', but the extension itself says '{own}'"
                )));
            }
        }
        Ok(())
    }
}

pub(crate) struct SignedArtifact {
    pub format: String,
    pub bytes: Vec<u8>,
    pub signature: String,
    pub author_key: String,
}

pub(crate) struct Destination<'a> {
    pub repo_dir: &'a Path,
    pub repo_sign_key: Option<&'a Path>,
    pub force: bool,
}

pub(crate) fn artifact_format(file: &Path) -> Result<String, CliError> {
    let format = file
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if format != "yaml" && format != "wasm" {
        return Err(CliError::Other(
            "extension file must be a .yaml or .wasm file".to_string(),
        ));
    }
    Ok(format)
}

/// The identity of an extension Kani would install, with the minimum version it needs.
pub(crate) fn installable(file: &Path, minimum: Option<&str>) -> Result<Identity, CliError> {
    let found = check::inspect(file)?;
    if !found.problems.is_empty() {
        return Err(CliError::Other(format!(
            "Kani would refuse {}: {}",
            file.display(),
            found.problems.join("; ")
        )));
    }
    let mut identity = found
        .identity
        .ok_or_else(|| CliError::Other(format!("{} does not say what it is", file.display())))?;
    if semver::Version::parse(identity.version.trim_start_matches('v')).is_err() {
        return Err(CliError::Other(format!(
            "version '{}' is not valid semver; update detection compares these",
            identity.version
        )));
    }
    if let Some(minimum) = minimum {
        match &identity.min_kani_version {
            Some(own) if own != minimum => {
                return Err(CliError::Other(format!(
                    "--min-kani-version is {minimum}, but the extension itself says {own}"
                )));
            }
            _ => identity.min_kani_version = Some(minimum.to_string()),
        }
    }
    Ok(identity)
}

/// Copies a signed artifact into the repository and lists it in a re-signed index.
pub(crate) fn add_to_repository(
    identity: Identity,
    artifact: SignedArtifact,
    to: &Destination<'_>,
) -> Result<PathBuf, CliError> {
    let index_path = to.repo_dir.join("index.json");
    let index_signature = to.repo_dir.join("index.json.sig");
    if index_signature.exists() && to.repo_sign_key.is_none() {
        return Err(CliError::Other(
            "index.json is signed, and its signature would no longer match; pass --repo-sign-key"
                .to_string(),
        ));
    }
    let maintainer = to
        .repo_sign_key
        .map(signing::load_signing_key)
        .transpose()?;
    let mut index: RepoIndex = if index_path.exists() {
        serde_json::from_slice(&std::fs::read(&index_path)?)
            .map_err(|e| CliError::Other(format!("Failed to parse index.json: {e}")))?
    } else {
        RepoIndex::default()
    };

    let filename = format!("extension.{}", artifact.format);
    let url = format!("extensions/{}/{}/{filename}", identity.id, identity.version);
    let artifact_path = to.repo_dir.join(&url);
    let sha256 = signing::sha256_hex(&artifact.bytes);
    let listed = index.extensions.iter().position(|e| e.id == identity.id);
    let replaces = listed.is_some_and(|i| {
        let entry = &index.extensions[i];
        entry.version == identity.version && entry.sha256 != sha256
    }) || std::fs::read(&artifact_path).is_ok_and(|old| old != artifact.bytes);
    if replaces && !to.force {
        return Err(CliError::Other(format!(
            "{} {} is already published with different contents. Raise its version, or pass \
             --force to replace it.",
            identity.id, identity.version
        )));
    }

    if let Some(dir) = artifact_path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&artifact_path, &artifact.bytes)?;
    std::fs::write(
        artifact_path.with_file_name(format!("{filename}.sig")),
        artifact.signature.as_bytes(),
    )?;

    let entry = RepoEntry {
        id: identity.id,
        name: identity.name,
        version: identity.version,
        format: artifact.format,
        description: identity.description,
        language: identity.language,
        nsfw: identity.nsfw,
        min_kani_version: identity.min_kani_version,
        sha256,
        signature: artifact.signature,
        author_key: artifact.author_key,
        url,
    };
    match listed {
        Some(i) => index.extensions[i] = entry,
        None => index.extensions.push(entry),
    }

    let index_json = serde_json::to_string_pretty(&index)
        .map_err(|e| CliError::Other(format!("Failed to serialise index.json: {e}")))?;
    std::fs::write(&index_path, index_json.as_bytes())?;
    if let Some(key) = maintainer {
        let signature = signing::sign_artifact(index_json.as_bytes(), &key);
        std::fs::write(index_signature, signing::signature_b64(&signature))?;
        println!("Signed index.json with maintainer key");
    }
    Ok(artifact_path)
}

pub fn run(
    file: &Path,
    sign_key_path: &Path,
    repo_dir: &Path,
    repo_sign_key: Option<&Path>,
    min_kani_version: Option<&str>,
    wasm_meta: &WasmMetadata,
    force: bool,
) -> Result<(), CliError> {
    let format = artifact_format(file)?;
    let mut identity = installable(file, min_kani_version)?;
    if format == "wasm" {
        wasm_meta.check(&identity)?;
        identity.description = wasm_meta.description.clone().or(identity.description);
        identity.language = wasm_meta.language.clone().or(identity.language);
        identity.nsfw |= wasm_meta.nsfw;
    }

    let author_key = signing::load_signing_key(sign_key_path)?;
    let bytes = std::fs::read(file)?;
    let signature = signing::signature_b64(&signing::sign_artifact(&bytes, &author_key));
    let artifact = SignedArtifact {
        format,
        bytes,
        signature,
        author_key: signing::pubkey_b64(&author_key),
    };
    let id = identity.id.clone();
    let path = add_to_repository(
        identity,
        artifact,
        &Destination {
            repo_dir,
            repo_sign_key,
            force,
        },
    )?;
    println!("Published {id} to {}", path.display());
    Ok(())
}

pub fn load_index(repo_dir: &Path) -> Result<(RepoIndex, Vec<u8>), CliError> {
    let index_path = repo_dir.join("index.json");
    let raw = std::fs::read(&index_path).map_err(|_| {
        CliError::Other(format!("index.json not found in '{}'", repo_dir.display()))
    })?;
    let index: RepoIndex = serde_json::from_slice(&raw)
        .map_err(|e| CliError::Other(format!("Failed to parse index.json: {e}")))?;
    Ok((index, raw))
}
