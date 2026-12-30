use crate::common::{
    insert_chapter, insert_manga, insert_source, start_mock_page_server, test_service,
};
use kani_app::AppService;
use kani_app::events::AppEvent;
use kani_app::ids::UserId;
use kani_app::service::path_migration::spawn_path_migration;
use kani_core::downloader::MockPageListFetcher;
use std::path::{Path, PathBuf};

async fn library_with_files(svc: &AppService) -> PathBuf {
    let library = {
        let mut settings = svc.settings.write().await;
        settings.library_path = settings.library_path.join("library");
        settings.library_path.clone()
    };
    std::fs::create_dir_all(library.join("Series - 1")).unwrap();
    std::fs::write(library.join("Series - 1/One.cbz"), b"one").unwrap();
    std::fs::create_dir_all(library.join("covers")).unwrap();
    std::fs::write(library.join("covers/1.jpg"), b"cover").unwrap();
    library
}

async fn move_library(svc: &AppService, from: &Path, to: &Path) -> Result<(), String> {
    let mut events = svc.refresh_tx.subscribe();
    spawn_path_migration(
        svc.clone(),
        "library_path".into(),
        from.to_path_buf(),
        to.to_path_buf(),
        UserId(1),
    );
    loop {
        match events.recv().await.unwrap() {
            AppEvent::PathMigrationCompleted { .. } => return Ok(()),
            AppEvent::PathMigrationFailed { error, .. } => return Err(error),
            _ => {}
        }
    }
}

async fn reason(svc: &AppService, from: &Path, to: &Path) -> Option<String> {
    let estimate = svc
        .estimate_path_migration("library_path", from, to)
        .await
        .unwrap();
    assert_eq!(estimate.can_migrate, estimate.reason.is_none());
    estimate.reason
}

#[tokio::test]
async fn moving_the_library_takes_every_file_and_switches_to_the_new_folder() {
    let svc = test_service().await;
    let library = library_with_files(&svc).await;
    let target = library.with_file_name("moved");

    move_library(&svc, &library, &target).await.unwrap();

    assert_eq!(
        std::fs::read(target.join("Series - 1/One.cbz")).unwrap(),
        b"one"
    );
    assert_eq!(
        std::fs::read(target.join("covers/1.jpg")).unwrap(),
        b"cover"
    );
    assert!(!library.exists());
    assert_eq!(svc.settings.read().await.library_path, target);
}

#[tokio::test]
async fn a_move_is_refused_when_the_target_cannot_be_used_safely() {
    let mut svc = test_service().await;
    let library = library_with_files(&svc).await;
    let used = library.with_file_name("used");
    std::fs::create_dir_all(&used).unwrap();
    std::fs::write(used.join("mine.txt"), b"mine").unwrap();
    let vacant = library.with_file_name("vacant");
    std::fs::create_dir_all(&vacant).unwrap();

    let parent = library.parent().unwrap();
    for (target, expected) in [
        (used.as_path(), "already has files"),
        (parent, "contains the current one"),
        (library.join("inner").as_path(), "inside the current one"),
    ] {
        let reason = reason(&svc, &library, target).await.unwrap();
        assert!(reason.contains(expected), "{reason}");
        let failed = move_library(&svc, &library, target).await.unwrap_err();
        assert!(failed.contains(expected), "{failed}");
    }
    assert_eq!(std::fs::read(used.join("mine.txt")).unwrap(), b"mine");
    assert!(library.join("Series - 1/One.cbz").exists());
    assert_eq!(svc.settings.read().await.library_path, library);
    assert_eq!(reason(&svc, &library, &vacant).await, None);

    svc.library_dir_fixed = true;
    let fixed = reason(&svc, &library, &vacant).await.unwrap();
    assert!(fixed.contains("KANI_LIBRARY_DIR"), "{fixed}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_failed_move_leaves_both_folders_as_they_were() {
    use std::os::unix::fs::PermissionsExt;

    let svc = test_service().await;
    let library = library_with_files(&svc).await;
    let locked = library.join("Series - 1/Two.cbz");
    std::fs::write(&locked, b"two").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&locked).is_ok() {
        return;
    }
    let vacant = library.with_file_name("vacant");
    std::fs::create_dir_all(&vacant).unwrap();
    let absent = library.with_file_name("absent");

    for target in [&vacant, &absent] {
        let failed = move_library(&svc, &library, target).await.unwrap_err();
        assert_eq!(failed, "permission denied");
    }

    assert_eq!(std::fs::read_dir(&vacant).unwrap().count(), 0);
    assert!(!absent.exists());
    assert_eq!(
        std::fs::read(library.join("Series - 1/One.cbz")).unwrap(),
        b"one"
    );
    assert_eq!(svc.settings.read().await.library_path, library);
}

#[tokio::test]
async fn a_move_waits_for_a_running_download_and_takes_its_file_along() {
    let svc = test_service().await;
    let library = library_with_files(&svc).await;
    let port = start_mock_page_server().await;
    let source = insert_source(&svc.db, "src").await;
    let manga = insert_manga(&svc.db, source, "m1", "Busy").await;
    let chapter = insert_chapter(&svc.db, manga, "c1", 1.0).await;
    svc.register_mock_source(source, MockPageListFetcher::slow(1_500, 2, port));
    let mut events = svc.refresh_tx.subscribe();
    svc.download_chapter(chapter).await.unwrap();
    while !matches!(events.recv().await.unwrap(), AppEvent::JobStarted { .. }) {}
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    let target = library.with_file_name("moved");
    move_library(&svc, &library, &target).await.unwrap();

    let status: i64 = sqlx::query_scalar("SELECT download_status FROM chapters WHERE id = ?")
        .bind(chapter.0)
        .fetch_one(&svc.db)
        .await
        .unwrap();
    assert_eq!(status, 2);
    let stored = svc.chapter_cbz_path(chapter).await.unwrap().path;
    assert!(stored.starts_with(&target) && stored.exists(), "{stored:?}");
    assert!(!library.exists());
}

#[tokio::test]
async fn the_library_folder_cannot_be_changed_while_the_environment_sets_it() {
    use kani_shared::types::{AdvancedSettings, SettingsUpdate};

    let mut svc = test_service().await;
    svc.library_dir_fixed = true;
    let settings = svc.get_settings().await;
    assert!(settings.library_path_fixed);
    let mut advanced: AdvancedSettings =
        serde_json::from_value(serde_json::to_value(&settings).unwrap()).unwrap();
    advanced.http_request_logging = !settings.http_request_logging;
    svc.update_settings(SettingsUpdate::Advanced(advanced.clone()), UserId(1))
        .await
        .unwrap();

    advanced.library_path = "/somewhere/else".into();
    let refused = svc
        .update_settings(SettingsUpdate::Advanced(advanced), UserId(1))
        .await
        .unwrap_err()
        .to_string();
    assert!(refused.contains("KANI_LIBRARY_DIR"), "{refused}");

    let after = svc.get_settings().await;
    assert_eq!(after.library_path, settings.library_path);
    assert_ne!(after.http_request_logging, settings.http_request_logging);
}
