use crate::common;
use common::test_service;

use ed25519_dalek::SigningKey;
use kani_app::ServiceError;
use kani_app::events::AppEvent;
use kani_app::service::AppService;
use kani_app::service::repos::{Installer, RepoAddResult, RepoExtensionEntry, RepoIndex};
use kani_app::source::signing::{
    key_fingerprint, pubkey_b64, sha256_hex, sign_artifact, signature_b64,
};
use kani_shared_test::origin::{Response, TestOrigin};

const EXT: &str = "tracked";

fn yaml(version: &str) -> String {
    format!(
        "id: {EXT}\nname: Unrelated Title\nversion: \"{version}\"\nbase_url: \"https://example.com\"\n"
    )
}

fn key() -> SigningKey {
    let bytes: [u8; 32] = rand::random();
    SigningKey::from_bytes(&bytes)
}

fn fingerprint(key: &SigningKey) -> String {
    key_fingerprint(&key.verifying_key().to_bytes())
}

struct Repo {
    origin: TestOrigin,
    maintainer: SigningKey,
    author: SigningKey,
    name: &'static str,
}

impl Repo {
    async fn start(name: &'static str, version: &str) -> Self {
        let repo = Self {
            origin: TestOrigin::start().await,
            maintainer: key(),
            author: key(),
            name,
        };
        repo.publish(Some(version));
        repo
    }

    fn publish(&self, version: Option<&str>) {
        let extensions = version.map(|version| {
            let artifact = yaml(version);
            self.origin
                .set("/ext.yaml", Response::ok(artifact.as_bytes()));
            RepoExtensionEntry {
                id: EXT.into(),
                name: "Unrelated Title".into(),
                version: version.into(),
                format: "yaml".into(),
                sha256: sha256_hex(artifact.as_bytes()),
                signature: signature_b64(&sign_artifact(artifact.as_bytes(), &self.author)),
                author_key: pubkey_b64(&self.author),
                min_kani_version: None,
                url: "/ext.yaml".into(),
                description: None,
                language: None,
                nsfw: false,
            }
        });
        let index = serde_json::to_vec(&RepoIndex {
            name: self.name.into(),
            maintainer_key: pubkey_b64(&self.maintainer),
            extensions: extensions.into_iter().collect(),
        })
        .unwrap();
        let signature = signature_b64(&sign_artifact(&index, &self.maintainer));
        self.origin.set("/index.json", Response::ok(index));
        self.origin
            .set("/index.json.sig", Response::ok(signature.into_bytes()));
    }

    async fn add_to(&self, svc: &AppService) -> i64 {
        let confirmed = fingerprint(&self.maintainer);
        match svc
            .add_repo(&self.origin.base(), Some(&confirmed), None)
            .await
            .unwrap()
        {
            RepoAddResult::Added { id, .. } => id,
            other => panic!("not added: {other:?}"),
        }
    }
}

fn confirming(author: &str) -> Installer {
    Installer {
        user_id: None,
        confirm_author: Some(author.into()),
    }
}

#[track_caller]
fn assert_author_changed<T: std::fmt::Debug>(
    result: Result<T, ServiceError>,
    from: Option<&str>,
    to: &str,
) {
    match result {
        Err(ServiceError::AuthorChanged {
            source_name,
            current,
            offered,
        }) => {
            assert_eq!(source_name, EXT);
            assert_eq!(current.as_deref(), from);
            assert_eq!(offered, to);
        }
        other => panic!("expected AuthorChanged, got {other:?}"),
    }
}

async fn forget_origin(svc: &AppService, columns: &str) {
    sqlx::query(&format!("UPDATE sources SET {columns}"))
        .execute(&svc.db)
        .await
        .unwrap();
}

#[tokio::test]
async fn another_author_replaces_a_source_only_once_confirmed() {
    let svc = test_service().await;
    let (first, second) = (
        Repo::start("First", "1.0.0").await,
        Repo::start("Second", "2.0.0").await,
    );
    let (first_id, second_id) = (first.add_to(&svc).await, second.add_to(&svc).await);
    let id = svc
        .install_source_from_repo(first_id, EXT, None)
        .await
        .unwrap();
    assert_eq!(
        svc.get_source(id).await.unwrap().origin.as_deref(),
        Some("First")
    );
    let (ours, theirs) = (fingerprint(&first.author), fingerprint(&second.author));
    let mut events = svc.refresh_tx.subscribe();
    let mut announced = || {
        let mut count = 0;
        while let Ok(event) = events.try_recv() {
            count += usize::from(matches!(event, AppEvent::SourceUpdating { .. }));
        }
        count
    };

    for confirm in [None, Some(ours.as_str())] {
        let by = Installer {
            user_id: None,
            confirm_author: confirm.map(str::to_string),
        };
        assert_author_changed(
            svc.install_source_from_repo(second_id, EXT, by.clone())
                .await,
            Some(&ours),
            &theirs,
        );
        assert_author_changed(
            svc.update_source_from_repo(second_id, EXT, id, by).await,
            Some(&ours),
            &theirs,
        );
    }
    let storage = svc.settings.read().await.wasm_storage_path.clone();
    let on_disk = || std::fs::read_to_string(storage.join(format!("{EXT}.yaml"))).unwrap();
    assert_eq!(on_disk(), yaml("1.0.0"), "a refused install writes nothing");
    assert_eq!(svc.get_source(id).await.unwrap().version, "1.0.0");

    assert_eq!(announced(), 0, "a refused update is not announced");

    svc.update_source_from_repo(second_id, EXT, id, confirming(&theirs))
        .await
        .unwrap();
    assert_eq!(announced(), 1);
    let source = svc.get_source(id).await.unwrap();
    assert_eq!(source.version, "2.0.0");
    assert_eq!(source.origin.as_deref(), Some("Second"));
    assert_eq!(source.author_key, Some(pubkey_b64(&second.author)));
    assert_eq!(on_disk(), yaml("2.0.0"));
}

#[tokio::test]
async fn an_unsigned_file_replaces_a_signed_source_only_once_confirmed() {
    let svc = test_service().await;
    let repo = Repo::start("First", "1.0.0").await;
    let repo_id = repo.add_to(&svc).await;
    let id = svc
        .install_source_from_repo(repo_id, EXT, None)
        .await
        .unwrap();

    assert_author_changed(
        svc.install_yaml_source(yaml("1.5.0").as_bytes(), None)
            .await,
        Some(&fingerprint(&repo.author)),
        "unsigned",
    );
    svc.install_yaml_source(yaml("1.5.0").as_bytes(), confirming("unsigned"))
        .await
        .unwrap();

    let source = svc.get_source(id).await.unwrap();
    assert_eq!(source.version, "1.5.0");
    assert_eq!((source.origin, source.author_key), (None, None));
    svc.install_yaml_source(yaml("1.6.0").as_bytes(), None)
        .await
        .expect("editing your own file again needs no confirmation");
}

#[tokio::test]
async fn the_same_author_may_move_to_another_repository() {
    let svc = test_service().await;
    let first = Repo::start("First", "1.0.0").await;
    let mut second = Repo::start("Second", "2.0.0").await;
    second.author = first.author.clone();
    second.publish(Some("2.0.0"));
    let (first_id, second_id) = (first.add_to(&svc).await, second.add_to(&svc).await);
    svc.install_source_from_repo(first_id, EXT, None)
        .await
        .unwrap();

    let id = svc
        .install_source_from_repo(second_id, EXT, None)
        .await
        .unwrap();

    assert_eq!(
        svc.get_source(id).await.unwrap().origin.as_deref(),
        Some("Second")
    );
}

#[tokio::test]
async fn a_deleted_source_no_longer_belongs_to_its_author() {
    let svc = test_service().await;
    let user = common::insert_user(&svc.db, "admin").await;
    let repo = Repo::start("First", "1.0.0").await;
    let repo_id = repo.add_to(&svc).await;
    let id = svc
        .install_source_from_repo(repo_id, EXT, None)
        .await
        .unwrap();
    svc.delete_source(id, user).await.unwrap();

    svc.install_yaml_source(yaml("3.0.0").as_bytes(), None)
        .await
        .unwrap();

    assert_eq!(svc.get_source(id).await.unwrap().author_key, None);
}

#[tokio::test]
async fn a_source_installed_before_authors_were_recorded_learns_its_author() {
    for forgotten in ["author_key = NULL", "author_key = NULL, origin_repo = NULL"] {
        let svc = test_service().await;
        let (first, second) = (
            Repo::start("First", "1.0.0").await,
            Repo::start("Second", "2.0.0").await,
        );
        let (first_id, second_id) = (first.add_to(&svc).await, second.add_to(&svc).await);
        let id = svc
            .install_source_from_repo(first_id, EXT, None)
            .await
            .unwrap();
        forget_origin(&svc, forgotten).await;

        assert!(svc.refresh_all_repos().await.unwrap().is_empty());

        assert_eq!(
            svc.get_source(id).await.unwrap().author_key,
            Some(pubkey_b64(&first.author)),
            "{forgotten}"
        );
        assert_author_changed(
            svc.install_source_from_repo(second_id, EXT, None).await,
            Some(&fingerprint(&first.author)),
            &fingerprint(&second.author),
        );
    }
}

#[tokio::test]
async fn a_known_repository_protects_a_source_whose_author_is_unknown() {
    let svc = test_service().await;
    let (first, second) = (
        Repo::start("First", "1.0.0").await,
        Repo::start("Second", "2.0.0").await,
    );
    let (first_id, second_id) = (first.add_to(&svc).await, second.add_to(&svc).await);
    svc.install_source_from_repo(first_id, EXT, None)
        .await
        .unwrap();
    forget_origin(&svc, "author_key = NULL").await;

    assert_author_changed(
        svc.install_source_from_repo(second_id, EXT, None).await,
        None,
        &fingerprint(&second.author),
    );
    svc.install_source_from_repo(first_id, EXT, None)
        .await
        .expect("its own repository may still update it");
}

#[tokio::test]
async fn a_repository_check_reports_updates_until_they_are_installed() {
    let svc = test_service().await;
    let repo = Repo::start("First", "1.0.0").await;
    let repo_id = repo.add_to(&svc).await;
    let id = svc
        .install_source_from_repo(repo_id, EXT, None)
        .await
        .unwrap();
    let available = async || {
        let source = svc.get_source(id).await.unwrap();
        (source.available_version, source.available_repo_id)
    };
    assert_eq!(available().await, (None, None));

    repo.publish(Some("1.1.0"));
    let mut events = svc.refresh_tx.subscribe();
    svc.refresh_all_repos().await.unwrap();
    svc.refresh_all_repos().await.unwrap();

    assert_eq!(available().await, (Some("1.1.0".into()), Some(repo_id)));
    assert_eq!(
        svc.get_source(id).await.unwrap().version,
        "1.0.0",
        "a check never installs"
    );
    let mut announced = 0;
    while let Ok(event) = events.try_recv() {
        announced += usize::from(matches!(event, AppEvent::UpdateAvailable { .. }));
    }
    assert_eq!(announced, 1, "one update is announced once");

    svc.update_source_from_repo(repo_id, EXT, id, None)
        .await
        .unwrap();
    assert_eq!(available().await, (None, None));
}

#[tokio::test]
async fn an_update_is_no_longer_offered_once_it_is_withdrawn_or_its_repository_removed() {
    for by_removal in [false, true] {
        let svc = test_service().await;
        let repo = Repo::start("First", "1.0.0").await;
        let repo_id = repo.add_to(&svc).await;
        let id = svc
            .install_source_from_repo(repo_id, EXT, None)
            .await
            .unwrap();
        repo.publish(Some("1.1.0"));
        svc.refresh_all_repos().await.unwrap();
        assert!(
            svc.get_source(id)
                .await
                .unwrap()
                .available_version
                .is_some()
        );

        if by_removal {
            svc.remove_repo(repo_id, None).await.unwrap();
        } else {
            repo.publish(None);
            svc.refresh_all_repos().await.unwrap();
        }

        let source = svc.get_source(id).await.unwrap();
        assert_eq!(source.available_version, None, "removal: {by_removal}");
        assert_eq!(source.author_key, Some(pubkey_b64(&repo.author)));
    }
}

#[tokio::test]
async fn another_repository_does_not_offer_updates_to_a_source_it_did_not_provide() {
    let svc = test_service().await;
    let (first, second) = (
        Repo::start("First", "1.0.0").await,
        Repo::start("Second", "2.0.0").await,
    );
    let first_id = first.add_to(&svc).await;
    let id = svc
        .install_source_from_repo(first_id, EXT, None)
        .await
        .unwrap();
    second.add_to(&svc).await;

    svc.refresh_all_repos().await.unwrap();

    assert_eq!(svc.get_source(id).await.unwrap().available_version, None);
}

#[tokio::test]
async fn one_unreachable_repository_does_not_stop_the_others() {
    let svc = test_service().await;
    let (broken, working) = (
        Repo::start("Broken", "1.0.0").await,
        Repo::start("Working", "1.0.0").await,
    );
    broken.add_to(&svc).await;
    let working_id = working.add_to(&svc).await;
    let id = svc
        .install_source_from_repo(working_id, EXT, None)
        .await
        .unwrap();
    broken.origin.set("/index.json", Response::status(404));
    working.publish(Some("1.1.0"));

    let failures = svc.refresh_all_repos().await.unwrap();

    assert_eq!(failures.len(), 1);
    assert!(failures[0].starts_with("Broken: "), "{failures:?}");
    let source = svc.get_source(id).await.unwrap();
    assert_eq!(source.available_version.as_deref(), Some("1.1.0"));
}

#[tokio::test]
async fn two_repositories_offering_a_source_settle_on_the_newest_update() {
    let svc = test_service().await;
    let id = svc
        .install_yaml_source(yaml("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    let (newer, older) = (
        Repo::start("Newer", "3.0.0").await,
        Repo::start("Older", "2.0.0").await,
    );
    let newer_id = newer.add_to(&svc).await;
    older.add_to(&svc).await;
    let mut events = svc.refresh_tx.subscribe();

    svc.refresh_all_repos().await.unwrap();
    svc.refresh_all_repos().await.unwrap();

    let source = svc.get_source(id).await.unwrap();
    assert_eq!(source.available_version.as_deref(), Some("3.0.0"));
    assert_eq!(source.available_repo_id, Some(newer_id));
    while let Ok(event) = events.try_recv() {
        assert!(
            !matches!(event, AppEvent::UpdateAvailable { .. }),
            "announced again: {event:?}"
        );
    }
}

#[tokio::test]
async fn an_edited_file_is_not_credited_to_a_repositorys_author() {
    let svc = test_service().await;
    let repo = Repo::start("First", "1.0.0").await;
    let id = svc
        .install_yaml_source(yaml("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    let edited = format!("{}# mine\n", yaml("1.0.0"));
    svc.install_yaml_source(edited.as_bytes(), None)
        .await
        .unwrap();

    repo.add_to(&svc).await;

    let source = svc.get_source(id).await.unwrap();
    assert_eq!((source.origin, source.author_key), (None, None));
}

#[tokio::test]
async fn the_daily_check_finds_extension_updates_and_names_a_repository_it_could_not_reach() {
    let svc = test_service().await;
    let (repo, broken) = (
        Repo::start("First", "1.0.0").await,
        Repo::start("Broken", "1.0.0").await,
    );
    let repo_id = repo.add_to(&svc).await;
    broken.add_to(&svc).await;
    let id = svc
        .install_source_from_repo(repo_id, EXT, None)
        .await
        .unwrap();
    repo.publish(Some("1.1.0"));
    let releases = repo.origin.url("/releases");
    let set_enabled = async |enabled: bool| {
        svc.settings.write().await.update_check_enabled = enabled;
    };

    set_enabled(false).await;
    svc.run_update_check_at(&releases).await.unwrap();
    assert_eq!(svc.get_source(id).await.unwrap().available_version, None);

    set_enabled(true).await;
    svc.run_update_check_at(&releases).await.unwrap();
    let source = svc.get_source(id).await.unwrap();
    assert_eq!(source.available_version.as_deref(), Some("1.1.0"));

    broken.origin.set("/index.json", Response::status(404));
    let error = svc.run_update_check_at(&releases).await.unwrap_err();
    assert!(error.to_string().contains("Broken: "), "{error}");
}

#[tokio::test]
async fn a_slow_release_check_does_not_delay_extension_updates() {
    let svc = test_service().await;
    let repo = Repo::start("First", "1.0.0").await;
    let repo_id = repo.add_to(&svc).await;
    let id = svc
        .install_source_from_repo(repo_id, EXT, None)
        .await
        .unwrap();
    repo.publish(Some("1.1.0"));
    repo.origin.set(
        "/releases",
        Response::json("{}").delay(std::time::Duration::from_secs(20)),
    );
    let releases = repo.origin.url("/releases");
    let mut events = svc.refresh_tx.subscribe();

    let announced = async {
        while !matches!(
            events.recv().await.unwrap(),
            AppEvent::UpdateAvailable { .. }
        ) {}
    };
    tokio::select! {
        _ = svc.run_update_check_at(&releases) => panic!("the release check should still be waiting"),
        _ = announced => {}
        _ = tokio::time::sleep(std::time::Duration::from_secs(10)) => {
            panic!("extension updates waited for the release check")
        }
    }

    let source = svc.get_source(id).await.unwrap();
    assert_eq!(source.available_version.as_deref(), Some("1.1.0"));
}

#[tokio::test]
async fn a_new_maintainer_key_replaces_the_old_one_only_once_confirmed() {
    let svc = test_service().await;
    let mut repo = Repo::start("Rotating", "1.0.0").await;
    let id = repo.add_to(&svc).await;
    let url = repo.origin.base();
    let old = repo.maintainer.clone();
    repo.maintainer = key();
    repo.publish(Some("2.0.0"));
    let new = fingerprint(&repo.maintainer);

    for wrong in [None, Some("not-the-key"), Some(fingerprint(&old).as_str())] {
        match svc.add_repo(&url, wrong, None).await.unwrap() {
            RepoAddResult::KeyChanged {
                old_fingerprint,
                new_fingerprint,
                ..
            } => {
                assert_eq!(old_fingerprint, fingerprint(&old), "{wrong:?}");
                assert_eq!(new_fingerprint, new, "{wrong:?}");
            }
            other => panic!("{wrong:?} was accepted: {other:?}"),
        }
        let stored = svc.get_repo(id).await.unwrap().maintainer_key;
        assert_eq!(stored, pubkey_b64(&old), "{wrong:?}");
    }

    assert_eq!(repo.add_to(&svc).await, id);

    let stored = svc.get_repo(id).await.unwrap().maintainer_key;
    assert_eq!(stored, pubkey_b64(&repo.maintainer));
    let offered = svc.list_repo_extensions(id).await.unwrap();
    assert_eq!(offered[0].version, "2.0.0");
    svc.refresh_repo(id, None).await.unwrap();
    let logged: String =
        sqlx::query_scalar("SELECT details FROM audit_log WHERE action = 'repo.key_change'")
            .fetch_one(&svc.db)
            .await
            .unwrap();
    assert!(logged.contains(&fingerprint(&old)), "{logged}");
    assert!(logged.contains(&new), "{logged}");
}

#[tokio::test]
async fn restoring_a_backup_leaves_a_repository_usable() {
    let svc = test_service().await;
    let repo = Repo::start("Restored", "1.0.0").await;
    let id = repo.add_to(&svc).await;
    let restore = async |zip: &[u8]| {
        let options = kani_app::RestoreOptions {
            import_repos: true,
            ..Default::default()
        };
        svc.restore_backup(kani_app::ids::UserId(1), zip, options, None)
            .await
            .unwrap();
    };
    let backup = svc
        .export_backup(kani_app::ids::UserId(1), false, None)
        .await
        .unwrap();
    repo.publish(Some("2.0.0"));
    svc.refresh_repo(id, None).await.unwrap();

    restore(&backup).await;

    let offered = svc.list_repo_extensions(id).await.unwrap();
    assert_eq!(offered[0].version, "2.0.0");

    sqlx::query("UPDATE repo_trust SET maintainer_key = ? WHERE id = ?")
        .bind(pubkey_b64(&key()))
        .bind(id)
        .execute(&svc.db)
        .await
        .unwrap();
    restore(&backup).await;

    let offered = svc.list_repo_extensions(id).await.unwrap();
    assert_eq!(offered[0].version, "2.0.0");
}

#[tokio::test]
async fn a_repository_replaces_a_source_added_by_hand_only_once_confirmed() {
    let svc = test_service().await;
    let id = svc
        .install_yaml_source(yaml("1.0.0").as_bytes(), None)
        .await
        .unwrap();
    let repo = Repo::start("First", "2.0.0").await;
    let repo_id = repo.add_to(&svc).await;
    let author = fingerprint(&repo.author);
    let version = async || svc.get_source(id).await.unwrap().version;

    assert_author_changed(
        svc.update_source_from_repo(repo_id, EXT, id, None).await,
        None,
        &author,
    );
    assert_eq!(version().await, "1.0.0");
    svc.install_yaml_source(yaml("1.1.0").as_bytes(), None)
        .await
        .expect("a source added by hand is repaired by hand");
    assert_eq!(version().await, "1.1.0");

    svc.update_source_from_repo(repo_id, EXT, id, confirming(&author))
        .await
        .unwrap();
    assert_eq!(version().await, "2.0.0");
}

fn other_spellings(address: &str) -> Vec<String> {
    let path = address.strip_prefix("http://").unwrap();
    vec![
        address.to_string(),
        format!("{address}/"),
        format!("{address}//"),
        format!(" {address} "),
        format!("{address}/#top"),
        format!("HTTP://{path}"),
    ]
}

#[tokio::test]
async fn a_blocked_repository_stays_blocked_under_every_spelling_of_its_address() {
    let repo = Repo::start("First", "1.0.0").await;
    let maintainer = fingerprint(&repo.maintainer);
    let spellings = other_spellings(&repo.origin.base());
    for blocked in &spellings {
        let svc = test_service().await;
        svc.block_repo(blocked, "for a test", None).await.unwrap();
        for added in &spellings {
            let refused = svc.add_repo(added, Some(&maintainer), None).await;
            assert!(
                matches!(&refused, Err(ServiceError::Forbidden(why)) if why.contains("for a test")),
                "{blocked:?} blocks {added:?}: {refused:?}"
            );
        }
        let id = svc.list_blocked_repos().await.unwrap()[0].id;
        svc.delete_blocked_repo(id, None).await.unwrap();
        repo.add_to(&svc).await;
    }
    for stored in &spellings {
        let svc = test_service().await;
        sqlx::query("INSERT INTO blocked_repos (url, reason) VALUES (?, 'from before')")
            .bind(stored)
            .execute(&svc.db)
            .await
            .unwrap();
        let refused = svc
            .add_repo(&repo.origin.base(), Some(&maintainer), None)
            .await;
        assert!(
            matches!(&refused, Err(ServiceError::Forbidden(why)) if why.contains("from before")),
            "{stored:?}: {refused:?}"
        );
    }
}

#[tokio::test]
async fn addresses_blocked_twice_before_are_released_together() {
    let svc = test_service().await;
    for url in ["https://repo.example/x", "https://REPO.example:443/x/"] {
        sqlx::query("INSERT INTO blocked_repos (url, reason) VALUES (?, 'old')")
            .bind(url)
            .execute(&svc.db)
            .await
            .unwrap();
    }
    svc.block_repo("https://other.example", "kept", None)
        .await
        .unwrap();
    let blocked = svc.list_blocked_repos().await.unwrap();
    let id = blocked
        .iter()
        .find(|b| b.url.ends_with("example/x"))
        .unwrap()
        .id;

    svc.delete_blocked_repo(id, None).await.unwrap();

    let left = svc.list_blocked_repos().await.unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].reason, "kept");
}

#[tokio::test]
async fn a_changed_key_is_noticed_under_every_spelling_of_the_address() {
    let mut repo = Repo::start("First", "1.0.0").await;
    let svc = test_service().await;
    let id = repo.add_to(&svc).await;
    svc.install_source_from_repo(id, EXT, None).await.unwrap();
    let old = fingerprint(&repo.maintainer);
    for spelling in other_spellings(&repo.origin.base()) {
        let again = svc.add_repo(&spelling, None, None).await.unwrap();
        assert!(
            matches!(again, RepoAddResult::Added { id: same, .. } if same == id),
            "{spelling:?}: {again:?}"
        );
    }
    repo.maintainer = key();
    repo.publish(Some("1.0.0"));
    for spelling in other_spellings(&repo.origin.base()) {
        let asked = svc.add_repo(&spelling, None, None).await.unwrap();
        assert!(
            matches!(&asked, RepoAddResult::KeyChanged { old_fingerprint, .. } if *old_fingerprint == old),
            "{spelling:?}: {asked:?}"
        );
    }
    assert_eq!(svc.list_repos().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_repository_stored_with_a_slash_still_updates_its_sources() {
    let repo = Repo::start("First", "1.0.0").await;
    let svc = test_service().await;
    let id = repo.add_to(&svc).await;
    let source = svc.install_source_from_repo(id, EXT, None).await.unwrap();
    forget_origin(&svc, "author_key = NULL, origin_repo = origin_repo || '/'").await;
    repo.publish(Some("2.0.0"));

    svc.refresh_repo(id, None).await.unwrap();

    let offered = svc.get_source(source).await.unwrap().available_version;
    assert_eq!(offered.as_deref(), Some("2.0.0"));
    forget_origin(&svc, "author_key = NULL, origin_repo = origin_repo || '/'").await;
    svc.update_source_from_repo(id, EXT, source, None)
        .await
        .unwrap();
}
