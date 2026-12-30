#![allow(clippy::unwrap_used, dead_code)]
//! Re-exports shared fixtures from the kani-shared-test crate.

pub use kani_shared_test::*;

/// Starts a local HTTP/1.1 server that responds to every GET with a small fake JPEG.
/// Returns the bound port. The server runs until the test process exits.
pub async fn start_mock_page_server() -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const FAKE_BYTES: &[u8] = b"\xff\xd8\xff\xe0FAKE_IMAGE_DATA";

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();

    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let _ = stream.read(&mut buf).await;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    FAKE_BYTES.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
                let _ = stream.write_all(FAKE_BYTES).await;
                let _ = stream.shutdown().await;
            });
        }
    });

    port
}

/// Pins a repository at `url` whose cached index is `index`, signed by a fresh maintainer key
/// that replaces any `maintainer_key` the index names, as a successful add would store it.
pub async fn seed_signed_repo(
    db: &sqlx::SqlitePool,
    url: &str,
    mut index: serde_json::Value,
) -> i64 {
    use kani_app::source::signing::{pubkey_b64, sign_artifact, signature_b64};
    let key = ed25519_dalek::SigningKey::from_bytes(&rand::random::<[u8; 32]>());
    let pk = pubkey_b64(&key);
    index["maintainer_key"] = serde_json::Value::String(pk.clone());
    let name = index["name"].as_str().unwrap_or("Test Repo").to_string();
    let text = index.to_string();
    let sig = signature_b64(&sign_artifact(text.as_bytes(), &key));
    sqlx::query_scalar(
        "INSERT INTO repo_trust (url, name, maintainer_key, index_cache, index_sig) \
         VALUES (?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(url)
    .bind(name)
    .bind(pk)
    .bind(text)
    .bind(sig)
    .fetch_one(db)
    .await
    .unwrap()
}

#[derive(Debug, PartialEq)]
pub struct SourceGoneView {
    pub library_badge: bool,
    pub manga_record: bool,
    pub in_orphaned_list: bool,
    pub skipped_by_refresh_all: bool,
    pub skipped_by_scan_all: bool,
}

impl SourceGoneView {
    pub const GONE: Self = Self {
        library_badge: true,
        manga_record: true,
        in_orphaned_list: true,
        skipped_by_refresh_all: true,
        skipped_by_scan_all: true,
    };
    pub const LIVE: Self = Self {
        library_badge: false,
        manga_record: false,
        in_orphaned_list: false,
        skipped_by_refresh_all: false,
        skipped_by_scan_all: false,
    };

    pub async fn of_only_manga(
        svc: &kani_app::service::AppService,
        manga: kani_app::ids::MangaId,
    ) -> Self {
        use kani_app::events::{AppEvent, RefreshProgressEvent};

        let (rows, _, _) = svc
            .get_library_filtered(kani_app::ids::UserId(1), &Default::default())
            .await
            .unwrap();
        assert_eq!(rows.len(), 1, "the fixture library holds one manga");
        let record = svc.get_manga_by_id(manga).await.unwrap().is_orphaned;
        let paged = svc.get_library(1, 0).await.unwrap();
        assert_eq!(paged[0].is_orphaned, record, "both readers agree");
        let orphaned = svc.list_orphaned_manga().await.unwrap();

        let mut events = svc.refresh_tx.subscribe();
        svc.start_refresh_all().await.unwrap();
        let refreshed = loop {
            if let AppEvent::Refresh(RefreshProgressEvent::Started { manga_ids, .. }) =
                events.recv().await.unwrap()
            {
                break manga_ids;
            }
        };
        if let Some(task) = svc.refresh_task.lock().await.take() {
            task.abort();
        }

        let scan = svc.scan_all_manga(None).await.unwrap();
        let queued: String = sqlx::query_scalar("SELECT description FROM jobs WHERE id = ?")
            .bind(scan.to_string())
            .fetch_one(&svc.db)
            .await
            .unwrap();
        let _ = svc.job_manager.cancel(scan).await;

        Self {
            library_badge: rows[0].is_orphaned,
            manga_record: record,
            in_orphaned_list: orphaned.iter().any(|m| m.id == manga.0),
            skipped_by_refresh_all: !refreshed.contains(&manga),
            skipped_by_scan_all: match queued.as_str() {
                "Scan (0 series)" => true,
                "Scan (1 series)" => false,
                other => panic!("unexpected scan description: {other}"),
            },
        }
    }
}

pub fn fixture_wasm() -> Vec<u8> {
    std::fs::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("wasm_sources")
            .join("fixture.wasm"),
    )
    .expect("wasm_sources/fixture.wasm: cargo run -p kani-cli -- build kani-fixture-source")
}

pub async fn start_in(data_dir: &std::path::Path) -> kani_app::service::AppService {
    let svc = kani_app::service::AppService::new(data_dir).await.unwrap();
    let wasm = data_dir.join("wasm");
    let library = data_dir.join("library");
    std::fs::create_dir_all(&wasm).unwrap();
    std::fs::create_dir_all(&library).unwrap();
    let (wasm, library) = (wasm.to_string_lossy(), library.to_string_lossy());
    let unchanged =
        svc.settings.read().await.wasm_storage_path == std::path::Path::new(wasm.as_ref());
    sqlx::query("UPDATE settings SET wasm_storage_path = ?, library_path = ?")
        .bind(wasm.as_ref())
        .bind(library.as_ref())
        .execute(&svc.db)
        .await
        .unwrap();
    if unchanged {
        return svc;
    }
    drop(svc);
    kani_app::service::AppService::new(data_dir).await.unwrap()
}

pub async fn wait_for_job(svc: &kani_app::service::AppService, id: uuid::Uuid) {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(15);
    while svc.job_manager.status(id).await.unwrap().status != "completed" {
        assert!(tokio::time::Instant::now() < deadline, "job {id} never ran");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

pub async fn run_scheduled_scan(svc: &kani_app::service::AppService) {
    let job = svc.scan_due_series().await.unwrap();
    wait_for_job(svc, job).await;
}

pub async fn service_with_user() -> kani_app::service::AppService {
    let svc = test_service().await;
    insert_user(&svc.db, "owner").await;
    svc
}
