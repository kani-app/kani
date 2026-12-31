#![allow(clippy::unwrap_used)]

use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use ed25519_dalek::SigningKey;
use kani_cli::{
    commands::publish::{RepoIndex, load_index},
    signing,
};

fn gen_signing_key() -> SigningKey {
    let mut seed = [0u8; 32];
    use std::io::Read as _;
    std::fs::File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut seed)
        .unwrap();
    SigningKey::from_bytes(&seed)
}

fn write_key_file(
    dir: &Path,
    name: &str,
    key: &SigningKey,
) -> (std::path::PathBuf, std::path::PathBuf) {
    let pub_path = dir.join(format!("{name}.pub"));
    let key_path = dir.join(format!("{name}.key"));
    std::fs::write(&pub_path, signing::pubkey_b64(key)).unwrap();
    std::fs::write(&key_path, B64.encode(key.to_bytes())).unwrap();
    (pub_path, key_path)
}

const MINIMAL_YAML: &str = r#"
id: test-source
name: Test Source
base_url: https://example.com
version: "1.0.0"
"#;

#[test]
fn publish_yaml_creates_artifact_and_signature() {
    let tmp = tempfile::tempdir().unwrap();
    let author = gen_signing_key();
    let (_, author_key_path) = write_key_file(tmp.path(), "author", &author);

    let yaml_path = tmp.path().join("test-source.yaml");
    std::fs::write(&yaml_path, MINIMAL_YAML).unwrap();

    let repo_dir = tmp.path().join("repo");
    std::fs::create_dir_all(&repo_dir).unwrap();

    kani_cli::commands::publish::run(
        &yaml_path,
        &author_key_path,
        &repo_dir,
        None,
        None,
        &Default::default(),
        false,
    )
    .unwrap();

    let artifact_path = repo_dir.join("extensions/test-source/1.0.0/extension.yaml");
    assert!(artifact_path.exists(), "artifact file should exist");

    let sig_path = repo_dir.join("extensions/test-source/1.0.0/extension.yaml.sig");
    assert!(sig_path.exists(), "signature file should exist");

    let artifact_bytes = std::fs::read(&artifact_path).unwrap();
    let sig_b64 = std::fs::read_to_string(&sig_path).unwrap();
    let sig_b64 = sig_b64.trim();
    let author_pub = signing::pubkey_b64(&author);

    signing::verify_artifact(&artifact_bytes, &author_pub, sig_b64).unwrap();
}

#[test]
fn publish_upserts_index_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let author = gen_signing_key();
    let (_, author_key_path) = write_key_file(tmp.path(), "author", &author);

    let yaml_path = tmp.path().join("test-source.yaml");
    std::fs::write(&yaml_path, MINIMAL_YAML).unwrap();

    let repo_dir = tmp.path().join("repo");
    std::fs::create_dir_all(&repo_dir).unwrap();

    kani_cli::commands::publish::run(
        &yaml_path,
        &author_key_path,
        &repo_dir,
        None,
        None,
        &Default::default(),
        false,
    )
    .unwrap();

    let (index, _) = load_index(&repo_dir).unwrap();
    assert_eq!(index.extensions.len(), 1);
    assert_eq!(index.extensions[0].id, "test-source");
    assert_eq!(index.extensions[0].version, "1.0.0");
    assert_eq!(index.extensions[0].format, "yaml");
}

#[test]
fn publish_with_repo_sign_key_creates_index_sig() {
    let tmp = tempfile::tempdir().unwrap();
    let author = gen_signing_key();
    let maintainer = gen_signing_key();
    let (maintainer_pub_path, maintainer_key_path) =
        write_key_file(tmp.path(), "maintainer", &maintainer);
    let (_, author_key_path) = write_key_file(tmp.path(), "author", &author);

    let yaml_path = tmp.path().join("test-source.yaml");
    std::fs::write(&yaml_path, MINIMAL_YAML).unwrap();

    let repo_dir = tmp.path().join("repo");
    std::fs::create_dir_all(&repo_dir).unwrap();

    let index = RepoIndex {
        name: "Test Repo".to_string(),
        maintainer_key: signing::pubkey_b64(&maintainer),
        extensions: vec![],
    };
    std::fs::write(
        repo_dir.join("index.json"),
        serde_json::to_string(&index).unwrap(),
    )
    .unwrap();

    kani_cli::commands::publish::run(
        &yaml_path,
        &author_key_path,
        &repo_dir,
        Some(&maintainer_key_path),
        None,
        &Default::default(),
        false,
    )
    .unwrap();

    let sig_path = repo_dir.join("index.json.sig");
    assert!(sig_path.exists(), "index.json.sig should exist");

    let (_, index_bytes) = load_index(&repo_dir).unwrap();
    let sig_b64 = std::fs::read_to_string(&sig_path).unwrap();
    let maintainer_pub = signing::pubkey_b64(&maintainer);
    signing::verify_artifact(&index_bytes, &maintainer_pub, sig_b64.trim()).unwrap();

    kani_cli::commands::repo::run_verify(&repo_dir, Some(&maintainer_pub_path)).unwrap();
}

#[test]
fn repo_verify_detects_tampered_artifact() {
    let tmp = tempfile::tempdir().unwrap();
    let author = gen_signing_key();
    let maintainer = gen_signing_key();
    let (maintainer_pub_path, maintainer_key_path) =
        write_key_file(tmp.path(), "maintainer", &maintainer);
    let (_, author_key_path) = write_key_file(tmp.path(), "author", &author);

    let yaml_path = tmp.path().join("test-source.yaml");
    std::fs::write(&yaml_path, MINIMAL_YAML).unwrap();

    let repo_dir = tmp.path().join("repo");
    std::fs::create_dir_all(&repo_dir).unwrap();

    let index = RepoIndex {
        name: "Test Repo".to_string(),
        maintainer_key: signing::pubkey_b64(&maintainer),
        extensions: vec![],
    };
    std::fs::write(
        repo_dir.join("index.json"),
        serde_json::to_string(&index).unwrap(),
    )
    .unwrap();

    kani_cli::commands::publish::run(
        &yaml_path,
        &author_key_path,
        &repo_dir,
        Some(&maintainer_key_path),
        None,
        &Default::default(),
        false,
    )
    .unwrap();

    let artifact_path = repo_dir.join("extensions/test-source/1.0.0/extension.yaml");
    let mut artifact_bytes = std::fs::read(&artifact_path).unwrap();
    artifact_bytes[0] ^= 0x01;
    std::fs::write(&artifact_path, &artifact_bytes).unwrap();

    let result = kani_cli::commands::repo::run_verify(&repo_dir, Some(&maintainer_pub_path));
    assert!(result.is_err(), "verify should fail on tampered artifact");
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("failed verification") || err.contains("mismatch") || err.contains("invalid"),
        "unexpected error: {err}"
    );
}

#[test]
fn keygen_creates_pub_and_key_files() {
    let tmp = tempfile::tempdir().unwrap();
    kani_cli::commands::keygen::run(&tmp.path().to_path_buf(), "author").unwrap();

    let pub_path = tmp.path().join("author.pub");
    let key_path = tmp.path().join("author.key");
    assert!(pub_path.exists());
    assert!(key_path.exists());

    let (_, _) = signing::load_verifying_key(&pub_path).unwrap();
    let _ = signing::load_signing_key(&key_path).unwrap();
}

#[cfg(unix)]
#[test]
fn keygen_writes_the_private_key_unreadable_to_other_accounts() {
    use std::os::unix::fs::PermissionsExt as _;

    let tmp = tempfile::tempdir().unwrap();
    kani_cli::commands::keygen::run(&tmp.path().to_path_buf(), "author").unwrap();

    let mode = std::fs::metadata(tmp.path().join("author.key"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "private key is readable beyond its owner");
}

#[test]
fn keygen_produces_a_different_key_each_time() {
    let tmp = tempfile::tempdir().unwrap();
    kani_cli::commands::keygen::run(&tmp.path().to_path_buf(), "one").unwrap();
    kani_cli::commands::keygen::run(&tmp.path().to_path_buf(), "two").unwrap();

    let one = signing::load_signing_key(&tmp.path().join("one.key")).unwrap();
    let two = signing::load_signing_key(&tmp.path().join("two.key")).unwrap();
    assert_ne!(one.to_bytes(), two.to_bytes());
}

#[test]
fn keygen_never_replaces_an_existing_key() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    kani_cli::commands::keygen::run(&dir, "author").unwrap();
    let before = std::fs::read(dir.join("author.key")).unwrap();

    let err = kani_cli::commands::keygen::run(&dir, "author").unwrap_err();
    assert!(err.to_string().contains("already exists"), "{err}");
    assert_eq!(std::fs::read(dir.join("author.key")).unwrap(), before);

    std::fs::remove_file(dir.join("author.key")).unwrap();
    let err = kani_cli::commands::keygen::run(&dir, "author").unwrap_err();
    assert!(err.to_string().contains("author.pub"), "{err}");
}

#[test]
fn keygen_pub_matches_private_key() {
    let tmp = tempfile::tempdir().unwrap();
    kani_cli::commands::keygen::run(&tmp.path().to_path_buf(), "test").unwrap();

    let signing_key = signing::load_signing_key(&tmp.path().join("test.key")).unwrap();
    let (verifying_bytes, verifying_b64) =
        signing::load_verifying_key(&tmp.path().join("test.pub")).unwrap();

    assert_eq!(signing_key.verifying_key().to_bytes(), verifying_bytes);
    assert_eq!(signing::pubkey_b64(&signing_key), verifying_b64);
}

#[test]
fn show_fingerprint_prints_sha256_prefix() {
    let tmp = tempfile::tempdir().unwrap();
    kani_cli::commands::keygen::run(&tmp.path().to_path_buf(), "test").unwrap();

    let (key_bytes, _) = signing::load_verifying_key(&tmp.path().join("test.pub")).unwrap();
    let fp = signing::key_fingerprint(&key_bytes);
    assert!(
        fp.starts_with("SHA256:"),
        "fingerprint should start with SHA256:"
    );
}

#[test]
fn repo_list_shows_extensions() {
    let tmp = tempfile::tempdir().unwrap();
    let author = gen_signing_key();
    let (_, author_key_path) = write_key_file(tmp.path(), "author", &author);

    let yaml_path = tmp.path().join("test-source.yaml");
    std::fs::write(&yaml_path, MINIMAL_YAML).unwrap();

    let repo_dir = tmp.path().join("repo");
    std::fs::create_dir_all(&repo_dir).unwrap();

    kani_cli::commands::publish::run(
        &yaml_path,
        &author_key_path,
        &repo_dir,
        None,
        None,
        &Default::default(),
        false,
    )
    .unwrap();

    kani_cli::commands::repo::run_list(&repo_dir).unwrap();

    let (index, _) = load_index(&repo_dir).unwrap();
    assert_eq!(index.extensions.len(), 1);
    assert_eq!(index.extensions[0].id, "test-source");
}

#[test]
fn repo_list_empty_repo() {
    let tmp = tempfile::tempdir().unwrap();
    kani_cli::commands::keygen::run(&tmp.path().to_path_buf(), "m").unwrap();

    let repo_dir = tmp.path().join("repo");
    kani_cli::commands::repo::run_init(&repo_dir, "Empty Repo", &tmp.path().join("m.pub")).unwrap();

    kani_cli::commands::repo::run_list(&repo_dir).unwrap();
}

#[test]
fn repo_add_copies_artifact_and_updates_index() {
    let tmp = tempfile::tempdir().unwrap();
    let author = gen_signing_key();
    let (author_pub_path, author_key_path) = write_key_file(tmp.path(), "author", &author);

    let yaml_path = tmp.path().join("test-source.yaml");
    std::fs::write(&yaml_path, MINIMAL_YAML).unwrap();

    let staging_dir = tmp.path().join("staging");
    std::fs::create_dir_all(&staging_dir).unwrap();

    kani_cli::commands::publish::run(
        &yaml_path,
        &author_key_path,
        &staging_dir,
        None,
        None,
        &Default::default(),
        false,
    )
    .unwrap();

    let staged_artifact = staging_dir.join("extensions/test-source/1.0.0/extension.yaml");

    let repo_dir = tmp.path().join("repo");
    kani_cli::commands::repo::run_init(&repo_dir, "Curated Repo", &author_pub_path).unwrap();

    kani_cli::commands::repo::run_add(
        &staged_artifact,
        &author_pub_path,
        &repo_dir,
        None,
        None,
        false,
    )
    .unwrap();

    let artifact_dest = repo_dir.join("extensions/test-source/1.0.0/extension.yaml");
    assert!(artifact_dest.exists(), "artifact should be copied to repo");

    let sig_dest = repo_dir.join("extensions/test-source/1.0.0/extension.yaml.sig");
    assert!(sig_dest.exists(), "sig should be copied to repo");

    let (index, _) = load_index(&repo_dir).unwrap();
    assert_eq!(index.extensions.len(), 1);
    assert_eq!(index.extensions[0].id, "test-source");
}

#[test]
fn repo_add_rejects_tampered_artifact() {
    let tmp = tempfile::tempdir().unwrap();
    let author = gen_signing_key();
    let (author_pub_path, author_key_path) = write_key_file(tmp.path(), "author", &author);

    let yaml_path = tmp.path().join("test-source.yaml");
    std::fs::write(&yaml_path, MINIMAL_YAML).unwrap();

    let staging_dir = tmp.path().join("staging");
    std::fs::create_dir_all(&staging_dir).unwrap();
    kani_cli::commands::publish::run(
        &yaml_path,
        &author_key_path,
        &staging_dir,
        None,
        None,
        &Default::default(),
        false,
    )
    .unwrap();

    // Tamper in a way that leaves the YAML valid. Corrupting arbitrary bytes makes
    // parsing fail first, which passes this test even with signature verification
    // removed entirely — the signature has to be the only thing that can object.
    let artifact_path = staging_dir.join("extensions/test-source/1.0.0/extension.yaml");
    let text = std::fs::read_to_string(&artifact_path).unwrap();
    let tampered = text.replace("name: Test Source", "name: Evil Source");
    assert_ne!(
        tampered, text,
        "the tamper must actually change the artifact"
    );
    std::fs::write(&artifact_path, &tampered).unwrap();

    let repo_dir = tmp.path().join("repo");
    std::fs::create_dir_all(&repo_dir).unwrap();

    let result = kani_cli::commands::repo::run_add(
        &artifact_path,
        &author_pub_path,
        &repo_dir,
        None,
        None,
        false,
    );
    let error = result
        .expect_err("add must fail on a tampered artifact")
        .to_string();
    assert!(
        error.contains("signature"),
        "the signature must be what rejects it, got: {error}"
    );
}

#[test]
fn repo_init_creates_index_and_extensions_dir() {
    let tmp = tempfile::tempdir().unwrap();
    kani_cli::commands::keygen::run(&tmp.path().to_path_buf(), "maintainer").unwrap();

    let repo_dir = tmp.path().join("my-repo");
    kani_cli::commands::repo::run_init(
        &repo_dir,
        "My Test Repo",
        &tmp.path().join("maintainer.pub"),
    )
    .unwrap();

    assert!(repo_dir.join("index.json").exists());
    assert!(repo_dir.join("extensions").is_dir());

    let raw = std::fs::read(repo_dir.join("index.json")).unwrap();
    let index: RepoIndex = serde_json::from_slice(&raw).unwrap();
    assert_eq!(index.name, "My Test Repo");
    assert!(index.extensions.is_empty());
}

struct Shop {
    dir: tempfile::TempDir,
    author: std::path::PathBuf,
    author_pub: std::path::PathBuf,
    maintainer: std::path::PathBuf,
}

impl Shop {
    fn open() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (author_pub, author) = write_key_file(dir.path(), "author", &gen_signing_key());
        let (maintainer_pub, maintainer) =
            write_key_file(dir.path(), "maintainer", &gen_signing_key());
        kani_cli::commands::repo::run_init(&dir.path().join("repo"), "Shop", &maintainer_pub)
            .unwrap();
        Self {
            dir,
            author,
            author_pub,
            maintainer,
        }
    }

    fn repo(&self) -> std::path::PathBuf {
        self.dir.path().join("repo")
    }

    fn file(&self, text: &str) -> std::path::PathBuf {
        let path = self.dir.path().join("source.yaml");
        std::fs::write(&path, text).unwrap();
        path
    }

    fn publish(&self, file: &Path, minimum: Option<&str>, force: bool) -> Result<(), String> {
        self.publish_stated(file, minimum, force, &Default::default())
    }

    fn publish_stated(
        &self,
        file: &Path,
        minimum: Option<&str>,
        force: bool,
        stated: &kani_cli::commands::publish::WasmMetadata,
    ) -> Result<(), String> {
        kani_cli::commands::publish::run(
            file,
            &self.author,
            &self.repo(),
            Some(&self.maintainer),
            minimum,
            stated,
            force,
        )
        .map_err(|e| e.to_string())
    }

    fn entry(&self) -> kani_cli::commands::publish::RepoEntry {
        load_index(&self.repo()).unwrap().0.extensions.remove(0)
    }

    fn verify(&self) {
        kani_cli::commands::repo::run_verify(&self.repo(), None).unwrap();
    }
}

fn error_of(result: Result<(), String>, part: &str) {
    let error = result.unwrap_err();
    assert!(error.contains(part), "{error}");
}

#[test]
fn a_published_source_carries_the_minimum_version_from_its_own_file() {
    let shop = Shop::open();
    shop.publish(&shop.file(MINIMAL_YAML), None, false).unwrap();
    assert_eq!(shop.entry().min_kani_version, None);

    let needs = format!("{MINIMAL_YAML}min_kani_version: \"1.1.0\"\n");
    let needs = shop.file(&needs.replace("1.0.0", "1.0.1"));
    error_of(
        shop.publish(&needs, Some("1.0.0"), false),
        "the extension itself says 1.1.0",
    );
    shop.publish(&needs, None, false).unwrap();
    assert_eq!(shop.entry().min_kani_version.as_deref(), Some("1.1.0"));
}

#[test]
fn a_published_version_is_replaced_only_when_forced() {
    let shop = Shop::open();
    shop.publish(&shop.file(MINIMAL_YAML), None, false).unwrap();
    shop.publish(&shop.file(MINIMAL_YAML), None, false).unwrap();
    let first = shop.entry().sha256;

    let changed = shop.file(&MINIMAL_YAML.replace("Test Source", "Better Source"));
    error_of(
        shop.publish(&changed, None, false),
        "already published with different contents",
    );
    assert_eq!(shop.entry().sha256, first);
    shop.verify();

    shop.publish(&changed, None, true).unwrap();
    assert_eq!(shop.entry().name, "Better Source");
    shop.verify();

    let next = shop.file(&MINIMAL_YAML.replace("1.0.0", "1.1.0"));
    shop.publish(&next, None, false).unwrap();
    error_of(
        shop.publish(&shop.file(MINIMAL_YAML), None, false),
        "already published with different contents",
    );
}

#[test]
fn a_signed_index_is_never_left_with_an_old_signature() {
    let shop = Shop::open();
    shop.publish(&shop.file(MINIMAL_YAML), None, false).unwrap();

    let next = shop.file(&MINIMAL_YAML.replace("1.0.0", "1.1.0"));
    let unsigned = kani_cli::commands::publish::run(
        &next,
        &shop.author,
        &shop.repo(),
        None,
        None,
        &Default::default(),
        false,
    );
    error_of(unsigned.map_err(|e| e.to_string()), "--repo-sign-key");
    assert_eq!(shop.entry().version, "1.0.0");
    shop.verify();
}

#[test]
fn what_kani_would_refuse_is_not_published() {
    let shop = Shop::open();
    let refused = [
        (
            format!("{MINIMAL_YAML}min_kani_version: \"99.0.0\"\n"),
            "99.0.0",
        ),
        (
            format!("{MINIMAL_YAML}requires_capabilities: [teleport]\n"),
            "unsupported capability 'teleport'",
        ),
    ];
    for (text, reason) in refused {
        let file = shop.file(&text);
        error_of(shop.publish(&file, None, false), reason);

        let bytes = std::fs::read(&file).unwrap();
        let key = signing::load_signing_key(&shop.author).unwrap();
        let signature = signing::signature_b64(&signing::sign_artifact(&bytes, &key));
        std::fs::write(shop.dir.path().join("source.yaml.sig"), signature).unwrap();
        let added = kani_cli::commands::repo::run_add(
            &file,
            &shop.author_pub,
            &shop.repo(),
            None,
            Some(&shop.maintainer),
            false,
        );
        error_of(added.map_err(|e| e.to_string()), reason);
    }
    assert!(load_index(&shop.repo()).unwrap().0.extensions.is_empty());
}

#[test]
fn a_compiled_extension_is_published_as_what_it_says_it_is() {
    let shop = Shop::open();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../wasm_sources/fixture.wasm");
    let stated = |id: &str| kani_cli::commands::publish::WasmMetadata {
        id: Some(id.to_string()),
        ..Default::default()
    };
    error_of(
        shop.publish_stated(&fixture, None, false, &stated("fixtrue")),
        "--ext-id is 'fixtrue', but the extension itself says 'fixture'",
    );
    shop.publish_stated(&fixture, None, false, &stated("fixture"))
        .unwrap();

    let entry = shop.entry();
    assert_eq!(
        (
            entry.id.as_str(),
            entry.name.as_str(),
            entry.version.as_str()
        ),
        ("fixture", "Fixture Source", "0.1.0")
    );
    assert_eq!(entry.language.as_deref(), Some("en"));
    shop.verify();

    let broken = shop.dir.path().join("broken.wasm");
    std::fs::write(&broken, b"\0asm\x01\0\0\0").unwrap();
    error_of(shop.publish(&broken, None, false), "Kani would refuse");
}
