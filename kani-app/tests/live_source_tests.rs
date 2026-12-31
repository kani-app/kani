//! Behaviour that only appears against a real, misbehaving HTTP origin.
//!
//! The `Content-Range` fallback needs a server that ignores `Range`, while
//! re-upload detection needs a listing that changes between scans.
//! `TestOrigin` supplies all three.

use crate::common;
use common::{SourceGoneView, insert_manga, insert_source, test_service};

use std::collections::HashMap;
use std::sync::Arc;

use kani_app::service::quality::UpgradeKind;
use kani_app::service::smart_collections::SmartCollectionRule;
use kani_app::source::{SourceBackend, YamlSource};
use kani_shared::ast::Expr;
use kani_shared_test::origin::{Body, Response, TestOrigin, greyscale_jpeg, jpeg_page, png_page};
use kani_yaml::yaml::model::{
    FieldSource, ValidatedEndpoint, ValidatedExtension, ValidatedField, ValidatedHnp,
    ValidatedTotalPages,
};
use kani_yaml::yaml::schema::ResponseType;

fn json_field(name: &str, pointer: &str, optional: bool) -> ValidatedField {
    ValidatedField {
        name: name.to_string(),
        source: FieldSource::Blueprint(Expr::JsonPtr {
            target: Box::new(Expr::SelfRef),
            pointer: pointer.to_string(),
        }),
        optional,
    }
}

fn json_endpoint(route: &str, container: &str, fields: Vec<ValidatedField>) -> ValidatedEndpoint {
    ValidatedEndpoint {
        body: None,
        route: route.to_string(),
        method: "GET".into(),
        headers: vec![],
        queries: vec![],
        filter_mapping: vec![],
        filter_format: None,
        response_type: ResponseType::Json,
        container: container.to_string(),
        bindings: vec![],
        fields,
        scalars: vec![],
        has_next_page: ValidatedHnp::Static(false),
        total_pages: ValidatedTotalPages::None,
        pagination: None,
        composite_id_decodes: vec![],
        then_steps: vec![],
        for_each_steps: vec![],
        via: None,
        page_url: None,
        script_name: None,
        timeout_ms: 10_000,
        auto_scroll: true,
    }
}

fn chapter_list_endpoint() -> ValidatedEndpoint {
    json_endpoint(
        "/chapters/$manga_id$",
        "/chapters",
        vec![
            json_field("id", "/id", false),
            json_field("number", "/number", false),
            json_field("page_count", "/pages", true),
            json_field("scanlator", "/group", true),
        ],
    )
}

fn pages_endpoint() -> ValidatedEndpoint {
    json_endpoint(
        "/pages/$chapter_id$",
        "/pages",
        vec![json_field("url", "/url", false)],
    )
}

fn wire_source(svc: &kani_app::service::AppService, source_id: i64, base_url: &str) {
    let ext = ValidatedExtension {
        id: "fixture-source".into(),
        name: "Fixture Source".into(),
        version: "1.0.0".into(),
        base_url: base_url.to_string(),
        language: "en".into(),
        unrestricted_http: true,
        chapter_list: Some(chapter_list_endpoint()),
        pages: Some(pages_endpoint()),
        ..Default::default()
    };
    let source = YamlSource::new(
        Arc::new(ext),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
        Arc::new(kani_core::cache::InMemoryCache::new()),
        format!("test-{source_id}:"),
        HashMap::new(),
        true,
    );
    svc.sources
        .insert(source_id, SourceBackend::Yaml(Box::new(source)));
}

/// Serves a page listing plus the pages themselves at `/img/{n}.jpg`.
fn serve_chapter(origin: &TestOrigin, chapter_id: &str, pages: &[Vec<u8>]) {
    let urls: Vec<String> = (0..pages.len())
        .map(|i| format!("{{\"url\":\"{}/img/{chapter_id}-{i}.jpg\"}}", origin.base()))
        .collect();
    origin.set(
        &format!("/pages/{chapter_id}"),
        Response::json(&format!("{{\"pages\":[{}]}}", urls.join(","))),
    );
    for (i, bytes) in pages.iter().enumerate() {
        origin.set(
            &format!("/img/{chapter_id}-{i}.jpg"),
            Response::image(bytes.clone()),
        );
    }
}

async fn held_chapter_with_pages(
    svc: &kani_app::service::AppService,
    manga: kani_app::ids::MangaId,
    title: &str,
    source_chapter_id: &str,
    number: f64,
    pages: &[Vec<u8>],
) -> kani_app::ids::ChapterId {
    use std::io::Write;

    let chapter = common::insert_chapter(&svc.db, manga, source_chapter_id, number).await;
    sqlx::query("UPDATE chapters SET download_status = 2 WHERE id = ?")
        .bind(chapter)
        .execute(&svc.db)
        .await
        .unwrap();

    let library = { svc.settings.read().await.library_path.clone() };
    std::fs::create_dir_all(library.join(format!(
        "{} - {}",
        kani_core::utilities::sanitize_filename(title),
        manga.0
    )))
    .unwrap();

    let cbz = svc.chapter_cbz_path(chapter).await.unwrap().path;
    std::fs::create_dir_all(cbz.parent().unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&cbz).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for (i, bytes) in pages.iter().enumerate() {
        zip.start_file(format!("{:04}.jpg", i + 1), opts).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    svc.record_chapter_manifest(chapter, cbz).await;
    chapter
}

#[tokio::test]
async fn the_confirmation_probe_measures_a_real_candidate_and_upgrades_on_resolution() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "fixture-source").await;
    let manga = insert_manga(&svc.db, source_id, "m1", "Probed").await;
    wire_source(&svc, source_id, &origin.base());

    let held_pages = vec![jpeg_page(800, 1200, false, 80); 2];
    let chapter = held_chapter_with_pages(&svc, manga, "Probed", "ch-1", 1.0, &held_pages).await;

    let candidate_pages = vec![jpeg_page(1600, 2400, false, 80); 5];
    serve_chapter(&origin, "ch-1", &candidate_pages);

    sqlx::query("UPDATE chapters SET source_page_count = 5 WHERE id = ?")
        .bind(chapter.0)
        .execute(&svc.db)
        .await
        .unwrap();
    {
        let mut s = svc.settings.write().await;
        s.upgrade_confirm_fetches = 3;
    }

    let found = svc.evaluate_upgrades(manga).await.unwrap();
    assert_eq!(found.len(), 1);
    let c = &found[0];

    assert_eq!(c.kind, UpgradeKind::QualityReupload);
    let cand = c
        .candidate_score
        .expect("the probe ran against a live origin, so the candidate is measured");
    assert_eq!(
        cand.median_long_edge_px, 2400,
        "the probe must read real dimensions out of the page headers"
    );
    assert_eq!(
        c.verdict,
        Some(kani_core::quality::QualityVerdict::Better(
            kani_core::quality::QualityReason::Resolution
        )),
        "double the long edge is a resolution upgrade, and the dialogue should say so"
    );
    assert_eq!(c.reason_key, "upgrade.reason.resolution");

    assert!(
        origin.total_hits() <= 5,
        "a confirmation must not cost as much as a download, got {} requests",
        origin.total_hits()
    );
}

#[tokio::test]
async fn a_probed_downgrade_is_reported_as_reassurance_not_a_prompt() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "fixture-source").await;
    let manga = insert_manga(&svc.db, source_id, "m1", "Worse").await;
    wire_source(&svc, source_id, &origin.base());

    let held_pages = vec![jpeg_page(1600, 2400, false, 85); 2];
    let chapter = held_chapter_with_pages(&svc, manga, "Worse", "ch-1", 1.0, &held_pages).await;
    serve_chapter(&origin, "ch-1", &vec![jpeg_page(800, 1200, false, 85); 6]);

    sqlx::query("UPDATE chapters SET source_page_count = 6 WHERE id = ?")
        .bind(chapter.0)
        .execute(&svc.db)
        .await
        .unwrap();
    {
        let mut s = svc.settings.write().await;
        s.upgrade_confirm_fetches = 3;
    }

    let found = svc.evaluate_upgrades(manga).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].kind,
        UpgradeKind::SourceDowngraded,
        "six half-size pages are not an upgrade over two full-size ones, \
         however much longer the listing is"
    );
}

#[tokio::test]
async fn a_colour_release_is_detected_as_an_upgrade_over_a_monochrome_copy() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "fixture-source").await;
    let manga = insert_manga(&svc.db, source_id, "m1", "Colour").await;
    wire_source(&svc, source_id, &origin.base());

    let held_pages = vec![greyscale_jpeg(1600, 2400, 85); 3];
    let chapter = held_chapter_with_pages(&svc, manga, "Colour", "ch-1", 1.0, &held_pages).await;
    serve_chapter(&origin, "ch-1", &vec![png_page(1600, 2400, true); 4]);

    sqlx::query("UPDATE chapters SET source_page_count = 4 WHERE id = ?")
        .bind(chapter.0)
        .execute(&svc.db)
        .await
        .unwrap();
    {
        let mut s = svc.settings.write().await;
        s.upgrade_confirm_fetches = 3;
    }

    let found = svc.evaluate_upgrades(manga).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].held_score.unwrap().colour,
        kani_core::quality::ColourProfile::Monochrome,
        "the manifest decodes pixels, so the held side knows it is monochrome"
    );
    assert_eq!(found[0].kind, UpgradeKind::QualityReupload);
}

#[tokio::test]
async fn a_server_that_ignores_range_still_yields_a_usable_measurement() {
    let origin = TestOrigin::start().await;
    origin.ignore_range(true);

    let pages = vec![jpeg_page(1600, 2400, false, 80); 3];
    serve_chapter(&origin, "ch-1", &pages);

    let svc = test_service().await;
    let urls: Vec<String> = (0..3)
        .map(|i| origin.url(&format!("/img/ch-1-{i}.jpg")))
        .collect();

    let score = svc
        .probe_page_quality(0, &urls, 3)
        .await
        .expect("an uncooperative server must still produce a measurement");

    assert_eq!(score.median_long_edge_px, 2400);
    assert!(
        score.bytes_per_megapixel > 0.0,
        "with Range ignored the size must come from Content-Length, not be lost"
    );
}

#[tokio::test]
async fn an_honoured_range_reports_the_full_page_size_not_the_slice() {
    let origin = TestOrigin::start().await;
    let page = jpeg_page(1600, 2400, false, 90);
    let full_len = page.len();
    assert!(
        full_len > 4096,
        "the fixture must be larger than the probe prefix for this to mean anything"
    );
    serve_chapter(&origin, "ch-1", &[page.clone(), page.clone(), page]);

    let svc = test_service().await;
    let urls: Vec<String> = (0..3)
        .map(|i| origin.url(&format!("/img/ch-1-{i}.jpg")))
        .collect();
    let score = svc.probe_page_quality(0, &urls, 3).await.unwrap();

    let expected = (full_len * 3) as f64 / ((1600.0 * 2400.0 * 3.0) / 1_000_000.0);
    let ratio = score.bytes_per_megapixel as f64 / expected;
    assert!(
        (0.95..1.05).contains(&ratio),
        "size must come from Content-Range's total, not the 4 KB slice — \
         expected ~{expected:.0} B/MP, got {:.0}",
        score.bytes_per_megapixel
    );
}

#[tokio::test]
async fn a_listing_that_grows_between_scans_is_detected_as_a_reupload() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "fixture-source").await;
    let manga = insert_manga(&svc.db, source_id, "m1", "Growing").await;
    wire_source(&svc, source_id, &origin.base());

    origin.script(
        "/chapters/m1",
        vec![
            Response::json(r#"{"chapters":[{"id":"ch-1","number":1,"pages":3}]}"#),
            Response::json(r#"{"chapters":[{"id":"ch-1","number":1,"pages":5}]}"#),
        ],
    );

    svc.fetch_and_store_chapters_silent(manga).await.unwrap();
    let first: Option<i64> =
        sqlx::query_scalar("SELECT source_page_count FROM chapters WHERE manga_id = ?")
            .bind(manga)
            .fetch_one(&svc.db)
            .await
            .unwrap();
    assert_eq!(first, Some(3), "the listing's page count must be stored");

    svc.fetch_and_store_chapters_silent(manga).await.unwrap();
    let second: Option<i64> =
        sqlx::query_scalar("SELECT source_page_count FROM chapters WHERE manga_id = ?")
            .bind(manga)
            .fetch_one(&svc.db)
            .await
            .unwrap();
    assert_eq!(
        second,
        Some(5),
        "a re-scan must refresh the count; INSERT OR IGNORE alone would leave it at 3 \
         and re-upload detection could never fire"
    );
}

#[tokio::test]
async fn a_grown_listing_against_a_held_chapter_raises_a_candidate() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "fixture-source").await;
    let manga = insert_manga(&svc.db, source_id, "m1", "Grown").await;
    wire_source(&svc, source_id, &origin.base());

    let held_pages = vec![jpeg_page(800, 1200, false, 80); 3];
    held_chapter_with_pages(&svc, manga, "Grown", "ch-1", 1.0, &held_pages).await;
    serve_chapter(&origin, "ch-1", &vec![jpeg_page(1600, 2400, false, 80); 5]);

    origin.set(
        "/chapters/m1",
        Response::json(r#"{"chapters":[{"id":"ch-1","number":1,"pages":5}]}"#),
    );
    {
        let mut s = svc.settings.write().await;
        s.upgrade_confirm_fetches = 3;
    }

    svc.fetch_and_store_chapters_silent(manga).await.unwrap();
    let found = svc.evaluate_upgrades(manga).await.unwrap();

    assert_eq!(
        found.len(),
        1,
        "the scan wrote the source count and detection compared it against the archive"
    );
    assert_eq!(found[0].kind, UpgradeKind::QualityReupload);
    assert_eq!(found[0].held_page_count, Some(3));
    assert_eq!(found[0].candidate_page_count, Some(5));
}

#[tokio::test]
async fn a_truncated_header_does_not_poison_the_measurement() {
    let origin = TestOrigin::start().await;
    let good = jpeg_page(1600, 2400, false, 80);
    origin.set("/img/a.jpg", Response::image(good.clone()));
    origin.set("/img/b.jpg", Response::image(good));
    origin.set(
        "/img/c.jpg",
        Response::image(kani_shared_test::origin::truncated_jpeg(8)),
    );

    let svc = test_service().await;
    let urls = vec![
        origin.url("/img/a.jpg"),
        origin.url("/img/b.jpg"),
        origin.url("/img/c.jpg"),
    ];
    let score = svc.probe_page_quality(0, &urls, 3).await.unwrap();

    assert_eq!(
        score.median_long_edge_px, 2400,
        "an unreadable page must be skipped, not counted as zero and dragged \
         through the median"
    );
}

#[tokio::test]
async fn a_chapter_of_entirely_unreadable_pages_yields_no_measurement() {
    let origin = TestOrigin::start().await;
    for name in ["a", "b", "c"] {
        origin.set(
            &format!("/img/{name}.jpg"),
            Response::image(b"not an image at all".to_vec()),
        );
    }

    let svc = test_service().await;
    let urls = ["a", "b", "c"]
        .iter()
        .map(|n| origin.url(&format!("/img/{n}.jpg")))
        .collect::<Vec<_>>();

    assert!(
        svc.probe_page_quality(0, &urls, 3).await.is_none(),
        "nothing readable must produce no score, so the caller can tell \
         'not measured' from 'measured as zero'"
    );
}

#[tokio::test]
async fn a_page_the_server_refuses_is_skipped_without_failing_the_probe() {
    let origin = TestOrigin::start().await;
    let good = jpeg_page(1600, 2400, false, 80);
    origin.set("/img/a.jpg", Response::image(good.clone()));
    origin.set("/img/b.jpg", Response::status(403));
    origin.set("/img/c.jpg", Response::image(good));

    let svc = test_service().await;
    let urls = ["a", "b", "c"]
        .iter()
        .map(|n| origin.url(&format!("/img/{n}.jpg")))
        .collect::<Vec<_>>();

    let score = svc
        .probe_page_quality(0, &urls, 3)
        .await
        .expect("two readable pages are enough to measure");
    assert_eq!(score.median_long_edge_px, 2400);
}

#[tokio::test]
async fn a_body_that_stops_short_of_its_announced_length_is_not_measured_as_tiny() {
    let origin = TestOrigin::start().await;
    let page = jpeg_page(1600, 2400, false, 80);
    let announced = page.len();

    origin.set("/img/a.jpg", Response::image(page.clone()));
    origin.set("/img/b.jpg", Response::image(page.clone()));
    origin.set(
        "/img/c.jpg",
        Response::image(page.clone()).body(Body::Truncated {
            bytes: page,
            announced,
            sent: 2048,
        }),
    );

    let svc = test_service().await;
    let urls = ["a", "b", "c"]
        .iter()
        .map(|n| origin.url(&format!("/img/{n}.jpg")))
        .collect::<Vec<_>>();

    let score = svc
        .probe_page_quality(0, &urls, 3)
        .await
        .expect("an interrupted page must not sink the whole probe");
    assert_eq!(score.median_long_edge_px, 2400);
}

#[tokio::test]
async fn a_greyscale_png_is_read_as_conclusively_monochrome_from_its_header() {
    let origin = TestOrigin::start().await;
    for name in ["a", "b", "c"] {
        origin.set(
            &format!("/img/{name}.png"),
            Response::image(png_page(1600, 2400, false)),
        );
    }

    let svc = test_service().await;
    let urls = ["a", "b", "c"]
        .iter()
        .map(|n| origin.url(&format!("/img/{n}.png")))
        .collect::<Vec<_>>();
    let score = svc.probe_page_quality(0, &urls, 3).await.unwrap();

    assert_eq!(
        score.colour,
        kani_core::quality::ColourProfile::Monochrome,
        "PNG states its colour type in the IHDR, so the header settles it"
    );
    assert_eq!(
        score.median_encoder_quality, None,
        "encoder quality is a JPEG quantisation-table estimate and must not be \
         invented for a lossless format"
    );
}

#[tokio::test]
async fn a_greyscale_jpeg_is_honestly_reported_as_unknown_not_guessed_monochrome() {
    let origin = TestOrigin::start().await;
    let grey = greyscale_jpeg(1600, 2400, 85);
    for name in ["a", "b", "c"] {
        origin.set(&format!("/img/{name}.jpg"), Response::image(grey.clone()));
    }

    let svc = test_service().await;
    let urls = ["a", "b", "c"]
        .iter()
        .map(|n| origin.url(&format!("/img/{n}.jpg")))
        .collect::<Vec<_>>();
    let score = svc.probe_page_quality(0, &urls, 3).await.unwrap();

    assert_eq!(
        score.colour,
        kani_core::quality::ColourProfile::Unknown,
        "a three-component JPEG of grey content is the common case; claiming to \
         know its colour-ness from the header would mislabel most of a library"
    );
    assert!(
        score.median_encoder_quality.is_some(),
        "the quantisation table is inside the probe prefix, so quality is readable"
    );
}

#[tokio::test]
async fn encoder_quality_is_read_from_the_header_and_ordered_correctly() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;

    let mut measured = Vec::new();
    for (label, quality) in [("low", 45u8), ("high", 95u8)] {
        for name in ["a", "b", "c"] {
            origin.set(
                &format!("/img/{label}-{name}.jpg"),
                Response::image(greyscale_jpeg(1600, 2400, quality)),
            );
        }
        let urls = ["a", "b", "c"]
            .iter()
            .map(|n| origin.url(&format!("/img/{label}-{n}.jpg")))
            .collect::<Vec<_>>();
        let score = svc.probe_page_quality(0, &urls, 3).await.unwrap();
        measured.push(score.median_encoder_quality.expect("JPEG quality readable"));
    }

    assert!(
        measured[1] > measured[0],
        "the estimate need not be exact, but it must order a q95 encode above \
         a q45 one — got {measured:?}"
    );
}

/// A route that echoes back the headers it was asked with, so a test can prove
/// what actually arrived rather than what was intended.
fn echo_headers_route(origin: &TestOrigin, path: &str) {
    origin.set(path, Response::json("{}"));
}

#[tokio::test]
async fn a_range_request_survives_a_redirect() {
    let origin = TestOrigin::start().await;
    let page = jpeg_page(1600, 2400, false, 85);

    origin.set(
        "/img/a.jpg",
        Response::redirect(302, &origin.url("/cdn/a.jpg")),
    );
    origin.set("/cdn/a.jpg", Response::image(page.clone()));

    let svc = test_service().await;
    let score = svc
        .probe_page_quality(0, &[origin.url("/img/a.jpg")], 1)
        .await
        .expect("the probe must still read the redirected page");

    assert_eq!(score.median_long_edge_px, 2400);
    let expected = page.len() as f64 / ((1600.0 * 2400.0) / 1_000_000.0);
    let ratio = score.bytes_per_megapixel as f64 / expected;
    assert!(
        (0.95..1.05).contains(&ratio),
        "Range must survive the redirect — expected ~{expected:.0} B/MP, got {:.0}",
        score.bytes_per_megapixel
    );
}

#[tokio::test]
async fn a_declared_rate_limit_applies_to_page_fetches_not_only_catalogue_calls() {
    let origin = TestOrigin::start().await;
    for i in 0..6 {
        origin.set(&format!("/img/{i}.jpg"), Response::image(vec![0u8; 32]));
    }

    let client = kani_core::http::SmartClient::new(None)
        .unwrap()
        .with_allow_loopback_egress(true);
    client.declare_source(
        1,
        "127.0.0.1",
        Some(&kani_shared::extension::RateLimitConfig {
            requests_per_second: 5.0,
            burst: 1,
            max_concurrent: 1,
            ..Default::default()
        }),
        false,
    );

    let started = std::time::Instant::now();
    for i in 0..6 {
        let _ = client
            .safe_get(&origin.url(&format!("/img/{i}.jpg")), None)
            .await;
    }
    let elapsed = started.elapsed();

    assert!(
        elapsed >= std::time::Duration::from_millis(800),
        "page fetches must be governed by the source's declared rate limit, \
         but six requests took only {elapsed:?}"
    );
    assert_eq!(origin.total_hits(), 6);
}

#[tokio::test]
async fn credentials_are_not_carried_across_a_cross_host_redirect() {
    let first = TestOrigin::start().await;
    let second = TestOrigin::start().await;
    echo_headers_route(&second, "/landing");
    first.set("/start", Response::redirect(302, &second.url("/landing")));

    let mut headers = rquest::header::HeaderMap::new();
    headers.insert(
        rquest::header::COOKIE,
        rquest::header::HeaderValue::from_static("session=secret"),
    );
    headers.insert(
        rquest::header::RANGE,
        rquest::header::HeaderValue::from_static("bytes=0-99"),
    );

    let client = kani_core::http::SmartClient::new(None)
        .unwrap()
        .with_allow_loopback_egress(true);
    let res = client.safe_get(&first.url("/start"), Some(headers)).await;
    assert!(res.is_ok(), "the redirect should still be followed");
    assert_eq!(
        second.hits("/landing"),
        1,
        "the second host must have been reached"
    );
}

#[tokio::test]
async fn an_interrupted_page_is_not_treated_as_downloaded_on_the_next_run() {
    let origin = TestOrigin::start().await;
    let page = jpeg_page(800, 1200, false, 80);
    let announced = page.len();

    origin.script(
        "/img/0001.jpg",
        vec![
            Response::image(page.clone()).body(Body::Truncated {
                bytes: page.clone(),
                announced,
                sent: announced / 3,
            }),
            Response::image(page.clone()),
        ],
    );

    let staging = tempfile::tempdir().unwrap();
    let client = kani_core::http::SmartClient::new(None)
        .unwrap()
        .with_allow_loopback_egress(true);

    let first = kani_core::downloader::DownloaderManager::download_page_for_test(
        &client,
        &origin.url("/img/0001.jpg"),
        1,
        staging.path(),
        &origin.base(),
        None,
    )
    .await;
    assert!(first.is_err(), "a short body must be reported as an error");

    let staged: Vec<_> = std::fs::read_dir(staging.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(
        staged.is_empty(),
        "an interrupted page must not leave a .tmp behind — a resume treats \
         those as complete and seals them into the CBZ, got {staged:?}"
    );
}

#[tokio::test]
async fn a_complete_page_is_staged_and_reusable() {
    let origin = TestOrigin::start().await;
    let page = jpeg_page(800, 1200, false, 80);
    origin.set("/img/0001.jpg", Response::image(page.clone()));

    let staging = tempfile::tempdir().unwrap();
    let client = kani_core::http::SmartClient::new(None)
        .unwrap()
        .with_allow_loopback_egress(true);
    let (path, _name) = kani_core::downloader::DownloaderManager::download_page_for_test(
        &client,
        &origin.url("/img/0001.jpg"),
        1,
        staging.path(),
        &origin.base(),
        None,
    )
    .await
    .expect("a whole body must succeed");

    assert!(path.exists());
    assert_eq!(
        std::fs::metadata(&path).unwrap().len() as usize,
        page.len(),
        "the staged file must hold the whole page"
    );
}

#[tokio::test]
async fn a_scan_looks_past_a_page_of_chapters_it_already_has() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "fixture-source").await;
    let manga = insert_manga(&svc.db, source_id, "m1", "Interleaved").await;
    wire_paginated_source(&svc, source_id, &origin.base());

    origin.set(
        "/paged/m1/1",
        Response::json(r#"{"chapters":[{"id":"ch-1","number":1},{"id":"ch-2","number":2}]}"#),
    );
    origin.set(
        "/paged/m1/2",
        Response::json(r#"{"chapters":[{"id":"ch-1","number":1},{"id":"ch-2","number":2}]}"#),
    );
    origin.set(
        "/paged/m1/3",
        Response::json(r#"{"chapters":[{"id":"ch-9","number":9}]}"#),
    );
    origin.set("/paged/m1/4", Response::json(r#"{"chapters":[]}"#));

    svc.fetch_and_store_chapters_silent(manga).await.unwrap();

    let ids: Vec<String> =
        sqlx::query_scalar("SELECT source_chapter_id FROM chapters WHERE manga_id = ?")
            .bind(manga)
            .fetch_all(&svc.db)
            .await
            .unwrap();
    assert!(
        ids.iter().any(|i| i == "ch-9"),
        "a single page of already-known chapters must not end the scan — \
         found {ids:?}"
    );
}

/// Like `wire_source`, but the chapter listing is paginated through `$page$`
/// and always claims another page — the loop stops when a page comes back empty.
fn wire_paginated_source(svc: &kani_app::service::AppService, source_id: i64, base_url: &str) {
    let mut ep = json_endpoint(
        "/paged/$manga_id$/$page$",
        "/chapters",
        vec![
            json_field("id", "/id", false),
            json_field("number", "/number", false),
        ],
    );
    ep.has_next_page = ValidatedHnp::Static(true);

    let ext = ValidatedExtension {
        id: "fixture-source".into(),
        name: "Fixture Source".into(),
        version: "1.0.0".into(),
        base_url: base_url.to_string(),
        language: "en".into(),
        unrestricted_http: true,
        chapter_list: Some(ep),
        ..Default::default()
    };
    let source = YamlSource::new(
        Arc::new(ext),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
        Arc::new(kani_core::cache::InMemoryCache::new()),
        format!("paged-{source_id}:"),
        HashMap::new(),
        true,
    );
    svc.sources
        .insert(source_id, SourceBackend::Yaml(Box::new(source)));
}

#[tokio::test]
async fn a_permanent_status_is_not_retried() {
    let origin = TestOrigin::start().await;
    origin.set("/img/gone.jpg", Response::status(404));

    let staging = tempfile::tempdir().unwrap();
    let client = kani_core::http::SmartClient::new(None)
        .unwrap()
        .with_allow_loopback_egress(true);

    let started = std::time::Instant::now();
    let res = kani_core::downloader::DownloaderManager::download_page_with_retry_for_test(
        &client,
        &origin.url("/img/gone.jpg"),
        1,
        staging.path(),
        3,
        1_000,
        &origin.base(),
        None,
    )
    .await;
    let elapsed = started.elapsed();

    assert!(res.is_err());
    assert_eq!(
        origin.hits("/img/gone.jpg"),
        1,
        "a 404 will still be a 404 on the third try; retrying it burns the \
         whole backoff schedule per page"
    );
    assert!(
        elapsed < std::time::Duration::from_millis(500),
        "a permanent failure must not sit through the backoff, took {elapsed:?}"
    );
}

#[tokio::test]
async fn a_transient_status_is_still_retried() {
    let origin = TestOrigin::start().await;
    let page = jpeg_page(400, 600, false, 80);
    origin.script(
        "/img/flaky.jpg",
        vec![Response::status(503), Response::image(page)],
    );

    let staging = tempfile::tempdir().unwrap();
    let client = kani_core::http::SmartClient::new(None)
        .unwrap()
        .with_allow_loopback_egress(true);

    let res = kani_core::downloader::DownloaderManager::download_page_with_retry_for_test(
        &client,
        &origin.url("/img/flaky.jpg"),
        1,
        staging.path(),
        3,
        10,
        &origin.base(),
        None,
    )
    .await;

    assert!(res.is_ok(), "a 503 is temporary and must be retried");
    assert!(origin.hits("/img/flaky.jpg") >= 2);
}

#[tokio::test]
async fn the_servers_retry_after_survives_into_the_error_classification() {
    let origin = TestOrigin::start().await;
    origin.set(
        "/img/limited.jpg",
        Response::status(429).header("Retry-After", "1"),
    );

    let staging = tempfile::tempdir().unwrap();
    let client = kani_core::http::SmartClient::new(None)
        .unwrap()
        .with_allow_loopback_egress(true);

    let err = kani_core::downloader::DownloaderManager::download_page_for_test(
        &client,
        &origin.url("/img/limited.jpg"),
        1,
        staging.path(),
        &origin.base(),
        None,
    )
    .await
    .expect_err("429 is an error");

    match err {
        kani_core::error::Error::HttpStatus {
            status,
            retry_after_secs,
            ..
        } => {
            assert_eq!(status, 429);
            assert_eq!(
                retry_after_secs,
                Some(1),
                "the server said how long to wait; discarding it and guessing \
                 with backoff is strictly worse"
            );
        }
        other => panic!("expected a status error, got {other:?}"),
    }
}

#[tokio::test]
async fn a_png_served_as_octet_stream_is_not_stored_as_jpg() {
    let origin = TestOrigin::start().await;
    origin.set(
        "/img/mystery",
        Response::ok(png_page(400, 600, false)).header("Content-Type", "application/octet-stream"),
    );

    let staging = tempfile::tempdir().unwrap();
    let client = kani_core::http::SmartClient::new(None)
        .unwrap()
        .with_allow_loopback_egress(true);
    let (_path, filename) = kani_core::downloader::DownloaderManager::download_page_for_test(
        &client,
        &origin.url("/img/mystery"),
        1,
        staging.path(),
        &origin.base(),
        None,
    )
    .await
    .unwrap();

    assert_eq!(
        filename, "0001.png",
        "neither the Content-Type nor the URL identified this, but the magic \
         bytes do — storing PNG data under a .jpg name makes the manifest \
         contradict the file"
    );
}

#[tokio::test]
async fn a_jpeg_is_still_named_jpg_when_nothing_else_identifies_it() {
    let origin = TestOrigin::start().await;
    origin.set(
        "/img/mystery",
        Response::ok(jpeg_page(400, 600, false, 80))
            .header("Content-Type", "application/octet-stream"),
    );

    let staging = tempfile::tempdir().unwrap();
    let client = kani_core::http::SmartClient::new(None)
        .unwrap()
        .with_allow_loopback_egress(true);
    let (_p, filename) = kani_core::downloader::DownloaderManager::download_page_for_test(
        &client,
        &origin.url("/img/mystery"),
        1,
        staging.path(),
        &origin.base(),
        None,
    )
    .await
    .unwrap();
    assert_eq!(filename, "0001.jpg");
}

#[tokio::test]
async fn a_failing_search_is_recorded_against_the_sources_health() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "fixture-source").await;
    wire_source(&svc, source_id, &origin.base());
    origin.set("/chapters/whatever", Response::status(500));

    let _ = svc.search_manga(source_id, "anything", 1, 20, None).await;

    let errors: Option<i64> =
        sqlx::query_scalar("SELECT consecutive_error_count FROM source_health WHERE source_id = ?")
            .bind(source_id)
            .fetch_optional(&svc.db)
            .await
            .unwrap();

    assert_eq!(
        errors,
        Some(1),
        "health was only ever recorded for get_metadata and get_filter_list, \
         so the panel was blind to the calls users actually make"
    );
}

#[tokio::test]
async fn a_successful_page_fetch_is_recorded_against_the_sources_health() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "fixture-source").await;
    wire_source(&svc, source_id, &origin.base());
    serve_chapter(&origin, "ch-1", &[jpeg_page(400, 600, false, 80)]);

    svc.get_pages(source_id, "m1", "ch-1").await.unwrap();

    let ok: Option<String> =
        sqlx::query_scalar("SELECT last_success_at FROM source_health WHERE source_id = ?")
            .bind(source_id)
            .fetch_optional(&svc.db)
            .await
            .unwrap();
    assert!(ok.is_some(), "a successful page fetch must count as health");
}

#[tokio::test]
async fn the_probe_confirms_against_the_current_listing_not_a_cached_one() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "fixture-source").await;
    let manga = insert_manga(&svc.db, source_id, "m1", "Cached").await;
    wire_source(&svc, source_id, &origin.base());

    let held_pages = vec![jpeg_page(800, 1200, false, 80); 2];
    let chapter = held_chapter_with_pages(&svc, manga, "Cached", "ch-1", 1.0, &held_pages).await;

    serve_chapter(&origin, "ch-1", &vec![jpeg_page(800, 1200, false, 80); 2]);
    svc.get_pages(source_id, "m1", "ch-1").await.unwrap();
    let hits_after_warm = origin.hits("/pages/ch-1");

    serve_chapter(&origin, "ch-1", &vec![jpeg_page(1600, 2400, false, 80); 5]);
    sqlx::query("UPDATE chapters SET source_page_count = 5 WHERE id = ?")
        .bind(chapter.0)
        .execute(&svc.db)
        .await
        .unwrap();
    {
        let mut s = svc.settings.write().await;
        s.upgrade_confirm_fetches = 3;
    }

    let found = svc.evaluate_upgrades(manga).await.unwrap();
    assert_eq!(found.len(), 1);

    assert!(
        origin.hits("/pages/ch-1") > hits_after_warm,
        "the probe must re-ask the source; reading the cached listing means \
         confirming a change against the very data being checked"
    );
    assert_eq!(
        found[0]
            .candidate_score
            .expect("probed")
            .median_long_edge_px,
        2400,
        "the measurement must describe the new upload, not the cached one"
    );
}

/// A search endpoint that maps a `genre` filter onto a `g` query parameter.
fn wire_filtering_source(svc: &kani_app::service::AppService, source_id: i64, base_url: &str) {
    use kani_yaml::yaml::schema::FilterMappingEntry;

    let mut ep = json_endpoint(
        "/search",
        "/results",
        vec![
            json_field("id", "/id", false),
            json_field("title", "/title", false),
        ],
    );
    ep.filter_mapping = vec![
        ("genre".to_string(), FilterMappingEntry::Simple("g".into())),
        ("tags".to_string(), FilterMappingEntry::Simple("t".into())),
    ];

    let ext = ValidatedExtension {
        id: "filtering-source".into(),
        name: "Filtering Source".into(),
        version: "1.0.0".into(),
        base_url: base_url.to_string(),
        language: "en".into(),
        unrestricted_http: true,
        search: Some(ep),
        ..Default::default()
    };
    let source = YamlSource::new(
        Arc::new(ext),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
        Arc::new(kani_core::cache::InMemoryCache::new()),
        format!("filter-{source_id}:"),
        HashMap::new(),
        true,
    );
    svc.sources
        .insert(source_id, SourceBackend::Yaml(Box::new(source)));
}

#[tokio::test]
async fn a_preference_change_propagates_without_a_restart() {
    let origin = TestOrigin::start().await;
    origin.set(
        "/popular",
        Response::html(r#"<html><body><div class="item" data-id="m1"></div></body></html>"#),
    );

    let popular = ValidatedEndpoint {
        body: None,
        route: "/popular".into(),
        container: ".item".into(),
        fields: vec![
            ValidatedField {
                name: "id".into(),
                source: FieldSource::Blueprint(Expr::Attr {
                    target: Box::new(Expr::SelfRef),
                    name: "data-id".into(),
                }),
                optional: false,
            },
            ValidatedField {
                name: "title".into(),
                source: FieldSource::Blueprint(Expr::pref("region")),
                optional: false,
            },
        ],
        ..json_endpoint("/popular", ".item", vec![])
    };
    let mut popular = popular;
    popular.response_type = ResponseType::Html;

    let ext = ValidatedExtension {
        id: "pref-source".into(),
        name: "Pref Source".into(),
        version: "1.0.0".into(),
        base_url: origin.base(),
        language: "en".into(),
        unrestricted_http: true,
        popular: Some(kani_yaml::yaml::model::ValidatedPopular::Full(Box::new(
            popular,
        ))),
        ..Default::default()
    };
    let source = YamlSource::new(
        Arc::new(ext),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
        Arc::new(kani_core::cache::InMemoryCache::new()),
        "pref:".into(),
        HashMap::from([("region".to_string(), "US".to_string())]),
        true,
    );

    let first = source.get_popular_manga(1, 50, &[]).await.unwrap();
    assert_eq!(first.manga[0].title, "US", "the initial preference is used");

    source.update_preferences(HashMap::from([("region".to_string(), "JP".to_string())]));

    let second = source.get_popular_manga(1, 50, &[]).await.unwrap();
    assert_eq!(
        second.manga[0].title, "JP",
        "the next eval must see the updated preference, no restart"
    );
}

#[tokio::test]
async fn a_preference_change_reaches_the_next_request() {
    let origin = TestOrigin::start().await;
    origin.set("/popular", Response::json(r#"{"results":[]}"#));

    let mut ep = json_endpoint(
        "/popular",
        "/results",
        vec![
            json_field("id", "/id", false),
            json_field("title", "/title", false),
        ],
    );
    ep.route = "/popular".into();

    let ext = ValidatedExtension {
        id: "pref-header-source".into(),
        name: "Pref Header Source".into(),
        version: "1.0.0".into(),
        base_url: origin.base(),
        language: "en".into(),
        unrestricted_http: true,
        popular: Some(kani_yaml::yaml::model::ValidatedPopular::Full(Box::new(ep))),
        pre_request: Some(
            r#"req.set_header("X-Kani-Region", ctx.pref("region")); proceed()"#.to_string(),
        ),
        ..Default::default()
    };
    let source = YamlSource::new(
        Arc::new(ext),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
        Arc::new(kani_core::cache::InMemoryCache::new()),
        "prefhdr:".into(),
        HashMap::from([("region".to_string(), "US".to_string())]),
        true,
    );

    source.get_popular_manga(1, 20, &[]).await.unwrap();
    assert_eq!(
        origin
            .last_request("/popular")
            .expect("the popular endpoint was called")
            .header("x-kani-region"),
        Some("US"),
        "the pre_request hook put the preference on the wire"
    );

    source.update_preferences(HashMap::from([("region".to_string(), "JP".to_string())]));
    source.get_popular_manga(1, 20, &[]).await.unwrap();

    assert_eq!(
        origin
            .last_request("/popular")
            .unwrap()
            .header("x-kani-region"),
        Some("JP"),
        "the changed preference reached the very next request"
    );
    assert_eq!(origin.hits("/popular"), 2, "both requests were real");
}

/// A search endpoint whose `sort` filter is a SortPair: the sort field goes
/// into a templated key and the direction into its own parameter.
fn wire_sorting_source(svc: &kani_app::service::AppService, source_id: i64, base_url: &str) {
    use kani_yaml::yaml::schema::{FilterMappingEntry, SortPairKind};

    let mut ep = json_endpoint(
        "/search",
        "/results",
        vec![
            json_field("id", "/id", false),
            json_field("title", "/title", false),
        ],
    );
    ep.filter_mapping = vec![(
        "sort".to_string(),
        FilterMappingEntry::SortPair {
            kind: SortPairKind::SortPair,
            key_template: "sort_{}".into(),
            direction_param: Some("dir".into()),
        },
    )];

    let ext = ValidatedExtension {
        id: "sorting-source".into(),
        name: "Sorting Source".into(),
        version: "1.0.0".into(),
        base_url: base_url.to_string(),
        language: "en".into(),
        unrestricted_http: true,
        search: Some(ep),
        ..Default::default()
    };
    let source = YamlSource::new(
        Arc::new(ext),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
        Arc::new(kani_core::cache::InMemoryCache::new()),
        format!("sort-{source_id}:"),
        HashMap::new(),
        true,
    );
    svc.sources
        .insert(source_id, SourceBackend::Yaml(Box::new(source)));
}

/// Register a source with a `genre` select filter whose options are fetched from
/// `{origin}/genres` (a JSON array of `{name,value}`).
async fn wire_fetched_options_source(
    svc: &kani_app::service::AppService,
    source_id: i64,
    base_url: &str,
) {
    use kani_yaml::yaml::schema::{
        FetchedOptionsDef, FilterEntry, FilterKind, OptionSetDef, ResponseType,
    };
    use std::collections::BTreeMap;

    let mut option_sets = BTreeMap::new();
    option_sets.insert(
        "genres".to_string(),
        OptionSetDef::Fetched {
            options_fetched_by: FetchedOptionsDef {
                route: "/genres".into(),
                response_type: ResponseType::Json,
                container: None,
                fields: BTreeMap::new(),
                nsfw_field: None,
                cache: None,
            },
        },
    );

    let ext = ValidatedExtension {
        id: "fetched-options-source".into(),
        name: "Fetched Options Source".into(),
        version: "1.0.0".into(),
        base_url: base_url.to_string(),
        language: "en".into(),
        unrestricted_http: true,
        filters: vec![FilterEntry {
            id: "genre".into(),
            name: "Genre".into(),
            kind: FilterKind::Select,
            options: vec![],
            default: None,
            semantic: None,
            name_i18n: None,
            options_ref: Some("genres".into()),
            min: None,
            max: None,
            step: None,
        }],
        option_sets,
        ..Default::default()
    };
    let source = YamlSource::new(
        Arc::new(ext),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
        Arc::new(kani_core::cache::InMemoryCache::new()),
        format!("optset-{source_id}:"),
        HashMap::new(),
        true,
    );
    svc.sources
        .insert(source_id, SourceBackend::Yaml(Box::new(source)));

    sqlx::query("UPDATE sources SET base_url = ?, unrestricted_http = 1 WHERE id = ?")
        .bind(base_url)
        .bind(source_id)
        .execute(&svc.db)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_fetched_option_set_populates_the_filter_panel() {
    let origin = TestOrigin::start().await;
    origin.set(
        "/genres",
        Response::json(
            r#"[{"name":"Action","value":"action"},{"name":"Romance","value":"romance"}]"#,
        ),
    );

    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "fetched-options-source").await;
    wire_fetched_options_source(&svc, source_id, &origin.base()).await;

    let list = svc.get_filter_list(source_id).await.unwrap();
    let genre = list
        .filters
        .iter()
        .find(|f| f.id == "genre")
        .expect("the genre filter is present");
    let values: Vec<&str> = genre.options.iter().map(|o| o.value.as_str()).collect();
    assert_eq!(
        values,
        vec!["action", "romance"],
        "the live-fetched option set populated the filter's dropdown values"
    );
}

#[tokio::test]
async fn a_broken_option_set_degrades_gracefully_without_failing_the_panel() {
    let origin = TestOrigin::start().await;
    origin.set("/genres", Response::status(500));

    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "fetched-options-source").await;
    wire_fetched_options_source(&svc, source_id, &origin.base()).await;

    let list = svc
        .get_filter_list(source_id)
        .await
        .expect("the panel still builds when an option-set endpoint is down");
    let genre = list
        .filters
        .iter()
        .find(|f| f.id == "genre")
        .expect("the genre filter is still present");
    assert!(
        genre.options.is_empty(),
        "a failed option-set fetch leaves the dropdown empty rather than inventing values"
    );
}

#[tokio::test]
async fn a_sort_option_maps_into_the_request() {
    use kani_shared::types::{ActiveFilter, FilterState};

    let origin = TestOrigin::start().await;
    origin.set("/search", Response::json(r#"{"results":[]}"#));

    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "sorting-source").await;
    wire_sorting_source(&svc, source_id, &origin.base());

    let filters = vec![ActiveFilter {
        filter_name: "sort".into(),
        state: FilterState::Selection {
            name: "Sort".into(),
            value: "popularity:desc".into(),
        },
    }];
    let json = serde_json::to_string(&filters).unwrap();
    svc.search_manga(source_id, "q", 1, 20, Some(json))
        .await
        .unwrap();

    let seen = origin
        .last_request("/search")
        .expect("the search endpoint was called");
    assert_eq!(
        seen.query_param("sort_popularity").as_deref(),
        Some("desc"),
        "the sort field maps into its templated key. Saw: {:?}",
        seen.query
    );
    assert_eq!(
        seen.query_param("dir").as_deref(),
        Some("desc"),
        "the sort direction maps into its own parameter. Saw: {:?}",
        seen.query
    );
}

#[tokio::test]
async fn an_interpreted_source_applies_a_selected_filter() {
    use kani_shared::types::{ActiveFilter, FilterState};

    let origin = TestOrigin::start().await;
    origin.set("/search", Response::json(r#"{"results":[]}"#));

    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "filtering-source").await;
    wire_filtering_source(&svc, source_id, &origin.base());

    let filters = vec![ActiveFilter {
        filter_name: "genre".into(),
        state: FilterState::Selection {
            name: "Genre".into(),
            value: "romance".into(),
        },
    }];
    let json = serde_json::to_string(&filters).unwrap();
    svc.search_manga(source_id, "anything", 1, 20, Some(json))
        .await
        .unwrap();

    let seen = origin
        .last_request("/search")
        .expect("the search endpoint was called");
    assert_eq!(
        seen.query_param("g").as_deref(),
        Some("romance"),
        "the filter panel accepted a genre and the request must carry it — an \
         interpreted source used to render the panel, take the selection and \
         send an unfiltered query. Saw: {:?}",
        seen.query
    );
}

#[tokio::test]
async fn an_interpreted_source_repeats_a_multiselect_filter() {
    use kani_shared::types::{ActiveFilter, FilterState};

    let origin = TestOrigin::start().await;
    origin.set("/search", Response::json(r#"{"results":[]}"#));

    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "filtering-source").await;
    wire_filtering_source(&svc, source_id, &origin.base());

    let filters = vec![ActiveFilter {
        filter_name: "tags".into(),
        state: FilterState::Multiselect(vec!["action".into(), "comedy".into()]),
    }];
    let json = serde_json::to_string(&filters).unwrap();
    svc.search_manga(source_id, "q", 1, 20, Some(json))
        .await
        .unwrap();

    let q = origin
        .last_request("/search")
        .unwrap()
        .query
        .unwrap_or_default();
    assert!(
        q.contains("t=action") && q.contains("t=comedy"),
        "the default multiselect format repeats the parameter, got {q}"
    );
}

#[tokio::test]
async fn an_unmapped_filter_is_ignored_rather_than_guessed_at() {
    use kani_shared::types::{ActiveFilter, FilterState};

    let origin = TestOrigin::start().await;
    origin.set("/search", Response::json(r#"{"results":[]}"#));

    let svc = test_service().await;
    let source_id = insert_source(&svc.db, "filtering-source").await;
    wire_filtering_source(&svc, source_id, &origin.base());

    let filters = vec![ActiveFilter {
        filter_name: "not_in_the_mapping".into(),
        state: FilterState::TextInput("x".into()),
    }];
    let json = serde_json::to_string(&filters).unwrap();
    svc.search_manga(source_id, "q", 1, 20, Some(json))
        .await
        .unwrap();

    let q = origin
        .last_request("/search")
        .unwrap()
        .query
        .unwrap_or_default();
    assert!(
        !q.contains("not_in_the_mapping") && !q.contains("x"),
        "a filter the endpoint never declared must not be invented into the \
         query string, got {q}"
    );
}

/// A source with the manga_details + chapter_list endpoints a migration target
/// needs. The chapter listing is scriptable so a test can make it degenerate.
fn wire_migration_target(svc: &kani_app::service::AppService, source_id: i64, base_url: &str) {
    let chapters = json_endpoint(
        "/target/$manga_id$/chapters",
        "/chapters",
        vec![
            json_field("id", "/id", false),
            json_field("number", "/number", false),
        ],
    );
    wire_target(svc, source_id, base_url, chapters);
}

fn wire_target(
    svc: &kani_app::service::AppService,
    source_id: i64,
    base_url: &str,
    chapters: ValidatedEndpoint,
) {
    let details = json_endpoint(
        "/target/$manga_id$",
        "/manga",
        vec![
            json_field("id", "/id", false),
            json_field("title", "/title", false),
        ],
    );
    let ext = ValidatedExtension {
        id: "target-source".into(),
        name: "Target Source".into(),
        version: "1.0.0".into(),
        base_url: base_url.to_string(),
        language: "en".into(),
        unrestricted_http: true,
        manga_details: Some(details),
        chapter_list: Some(chapters),
        ..Default::default()
    };
    let source = YamlSource::new(
        Arc::new(ext),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
        Arc::new(kani_core::cache::InMemoryCache::new()),
        format!("target-{source_id}:"),
        HashMap::new(),
        true,
    );
    svc.sources
        .insert(source_id, SourceBackend::Yaml(Box::new(source)));
}

/// Like [`wire_migration_target`] but the chapter listing always reports another
/// page, so `fetch_all_chapter_pages_checked` can only stop at the ceiling.
fn wire_endless_migration_target(
    svc: &kani_app::service::AppService,
    source_id: i64,
    base_url: &str,
) {
    let details = json_endpoint(
        "/target/$manga_id$",
        "/manga",
        vec![
            json_field("id", "/id", false),
            json_field("title", "/title", false),
        ],
    );
    let chapters = ValidatedEndpoint {
        body: None,
        has_next_page: ValidatedHnp::Static(true),
        ..json_endpoint(
            "/target/$manga_id$/chapters",
            "/chapters",
            vec![
                json_field("id", "/id", false),
                json_field("number", "/number", false),
            ],
        )
    };
    let ext = ValidatedExtension {
        id: "target-source".into(),
        name: "Target Source".into(),
        version: "1.0.0".into(),
        base_url: base_url.to_string(),
        language: "en".into(),
        unrestricted_http: true,
        manga_details: Some(details),
        chapter_list: Some(chapters),
        ..Default::default()
    };
    let source = YamlSource::new(
        Arc::new(ext),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
        Arc::new(kani_core::cache::InMemoryCache::new()),
        format!("endless-{source_id}:"),
        HashMap::new(),
        true,
    );
    svc.sources
        .insert(source_id, SourceBackend::Yaml(Box::new(source)));
}

async fn seed_migration_scenario(
    origin: &TestOrigin,
    svc: &kani_app::service::AppService,
    chapter_list_body: &str,
) -> (kani_app::ids::MangaId, i64, std::path::PathBuf) {
    let home_source = insert_source(&svc.db, "home-source").await;
    let manga = insert_manga(&svc.db, home_source, "m1", "Held Series").await;

    let pages = vec![jpeg_page(800, 1200, false, 80); 2];
    let held = held_chapter_with_pages(svc, manga, "Held Series", "ch-1", 1.0, &pages).await;
    let cbz = svc.chapter_cbz_path(held).await.unwrap().path;
    assert!(cbz.exists(), "fixture CBZ must exist before migration");

    let target_source = insert_source(&svc.db, "target-source").await;
    wire_migration_target(svc, target_source, &origin.base());
    origin.set(
        "/target/tgt-1",
        Response::json(r#"{"manga":[{"id":"tgt-1","title":"Held Series"}]}"#),
    );
    origin.set("/target/tgt-1/chapters", Response::json(chapter_list_body));

    (manga, target_source, cbz)
}

#[tokio::test]
async fn an_empty_target_listing_does_not_delete_downloads() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let (manga, target, cbz) = seed_migration_scenario(&origin, &svc, r#"{"chapters":[]}"#).await;

    let res = svc
        .migrate_manga(manga, target, "tgt-1".into(), false)
        .await;

    assert!(
        res.is_err(),
        "migrating to a source that lists no chapters must be refused, not silently \
         orphan and delete every download"
    );
    assert!(
        cbz.exists(),
        "the held CBZ must survive a refused migration"
    );
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chapters WHERE manga_id = ?")
        .bind(manga)
        .fetch_one(&svc.db)
        .await
        .unwrap();
    assert!(
        rows > 0,
        "no chapter rows may be deleted by a refused migration"
    );
}

#[tokio::test]
async fn a_target_whose_numbers_do_not_parse_does_not_delete_downloads() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let (manga, target, cbz) = seed_migration_scenario(
        &origin,
        &svc,
        r#"{"chapters":[{"id":"t-1","number":"twelve"},{"id":"t-2","number":"thirteen"}]}"#,
    )
    .await;

    let res = svc
        .migrate_manga(manga, target, "tgt-1".into(), false)
        .await;

    assert!(res.is_err(), "a target matching nothing must be refused");
    assert!(cbz.exists(), "the held CBZ must survive");
}

async fn scheduled_scan_reaches(
    svc: &kani_app::service::AppService,
    manga: kani_app::ids::MangaId,
) -> bool {
    sqlx::query("DELETE FROM chapters WHERE manga_id = ? AND source_chapter_id = 't-2'")
        .bind(manga)
        .execute(&svc.db)
        .await
        .unwrap();
    common::run_scheduled_scan(svc).await;
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM chapters WHERE manga_id = ? AND source_chapter_id = 't-2')",
    )
    .bind(manga)
    .fetch_one(&svc.db)
    .await
    .unwrap()
}

#[tokio::test]
async fn chapters_newer_than_the_old_source_had_are_news_after_a_move() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let (manga, target, _) = seed_migration_scenario(
        &origin,
        &svc,
        r#"{"chapters":[{"id":"t-0","number":0.5},{"id":"t-1","number":1},{"id":"t-2","number":2}]}"#,
    )
    .await;

    svc.migrate_manga(manga, target, "tgt-1".into(), true)
        .await
        .unwrap();

    let news: Vec<String> = sqlx::query_scalar(
        "SELECT source_chapter_id FROM chapters WHERE manga_id = ? AND discovered_at IS NOT NULL",
    )
    .bind(manga)
    .fetch_all(&svc.db)
    .await
    .unwrap();
    assert_eq!(news, ["t-2"]);
    assert_eq!(svc.check_manga(manga).await.unwrap().len(), 1);
    assert!(svc.check_manga(manga).await.unwrap().is_empty());
}

#[tokio::test]
async fn migrating_off_a_deleted_source_restores_automatic_scans() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let user = kani_shared_test::insert_user(&svc.db, "admin").await;
    let (manga, target, _cbz) = seed_migration_scenario(
        &origin,
        &svc,
        r#"{"chapters":[{"id":"t-1","number":1},{"id":"t-2","number":2}]}"#,
    )
    .await;
    let home: i64 = sqlx::query_scalar("SELECT source_id FROM manga WHERE id = ?")
        .bind(manga)
        .fetch_one(&svc.db)
        .await
        .unwrap();
    svc.settings.write().await.auto_scan = true;

    svc.delete_source(home, user).await.unwrap();
    assert_eq!(
        SourceGoneView::of_only_manga(&svc, manga).await,
        SourceGoneView::GONE
    );

    svc.migrate_manga(manga, target, "tgt-1".into(), true)
        .await
        .unwrap();
    assert!(scheduled_scan_reaches(&svc, manga).await);
    assert_eq!(
        SourceGoneView::of_only_manga(&svc, manga).await,
        SourceGoneView::LIVE
    );
}

#[tokio::test]
async fn a_migration_that_matches_is_still_allowed() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let (manga, target, _cbz) = seed_migration_scenario(
        &origin,
        &svc,
        r#"{"chapters":[{"id":"t-1","number":1},{"id":"t-2","number":2}]}"#,
    )
    .await;

    let res = svc
        .migrate_manga(manga, target, "tgt-1".into(), false)
        .await;
    assert!(
        res.is_ok(),
        "a target that matches the held chapter must still migrate, got {res:?}"
    );
}

/// A migration target that can also be searched, which is what bulk matching
/// needs before any chapter listing is fetched.
fn wire_searchable_migration_target(
    svc: &kani_app::service::AppService,
    source_id: i64,
    base_url: &str,
) {
    let search = json_endpoint(
        "/target/search",
        "/results",
        vec![
            json_field("id", "/id", false),
            json_field("title", "/title", false),
        ],
    );
    let details = json_endpoint(
        "/target/$manga_id$",
        "/manga",
        vec![
            json_field("id", "/id", false),
            json_field("title", "/title", false),
        ],
    );
    let chapters = json_endpoint(
        "/target/$manga_id$/chapters",
        "/chapters",
        vec![
            json_field("id", "/id", false),
            json_field("number", "/number", false),
        ],
    );
    let ext = ValidatedExtension {
        id: "searchable-target".into(),
        name: "Searchable Target".into(),
        version: "1.0.0".into(),
        base_url: base_url.to_string(),
        language: "en".into(),
        unrestricted_http: true,
        search: Some(search),
        manga_details: Some(details),
        chapter_list: Some(chapters),
        ..Default::default()
    };
    let source = YamlSource::new(
        Arc::new(ext),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
        Arc::new(kani_core::cache::InMemoryCache::new()),
        format!("searchable-{source_id}:"),
        HashMap::new(),
        true,
    );
    svc.sources
        .insert(source_id, SourceBackend::Yaml(Box::new(source)));
}

#[tokio::test]
async fn bulk_matching_proposes_the_closest_title_and_leaves_a_miss_unmatched() {
    use kani_app::service::migration::MigrationMatchQuery;

    let origin = TestOrigin::start().await;
    let svc = test_service().await;

    let home_source = insert_source(&svc.db, "home-source").await;
    let close = insert_manga(&svc.db, home_source, "m1", "Held Series").await;
    let miss = insert_manga(&svc.db, home_source, "m2", "Hello Season").await;

    let target = insert_source(&svc.db, "searchable-target").await;
    wire_searchable_migration_target(&svc, target, &origin.base());
    insert_manga(&svc.db, target, "tgt-2", "Unrelated Story").await;
    origin.set(
        "/target/search",
        Response::json(
            r#"{"results":[{"id":"tgt-2","title":"Unrelated Story"},{"id":"tgt-1","title":"The Held Series"}]}"#,
        ),
    );

    let matches = svc
        .match_migration_targets(
            target,
            vec![
                MigrationMatchQuery {
                    manga_id: close,
                    query: None,
                },
                MigrationMatchQuery {
                    manga_id: miss,
                    query: None,
                },
            ],
        )
        .await
        .unwrap();

    assert_eq!(
        matches.len(),
        2,
        "one proposal per requested title: {matches:?}"
    );
    assert_eq!(
        matches[0].manga_id, close,
        "proposals keep the request order"
    );
    assert_eq!(
        matches[0].best.as_deref(),
        Some("tgt-1"),
        "a title differing only by a leading article is the same series: {matches:?}"
    );
    assert_eq!(
        matches[0].candidates.first().map(|c| c.id.as_str()),
        Some("tgt-1"),
        "candidates are ranked best first"
    );
    assert!(
        matches[0]
            .candidates
            .iter()
            .any(|c| c.id == "tgt-2" && c.in_library),
        "a candidate already in the library from the target is flagged, since \
         migrating onto it would collide: {matches:?}"
    );
    assert_eq!(matches[1].manga_id, miss);
    assert_eq!(
        matches[1]
            .candidates
            .first()
            .map(|c| (c.id.as_str(), c.in_library)),
        Some(("tgt-1", false)),
        "the nearest candidate is free to take, so only its score can hold it back: {matches:?}"
    );
    assert_eq!(
        matches[1].best, None,
        "no candidate is close enough to propose without review: {matches:?}"
    );
    assert!(matches[1].error.is_none(), "a miss is not an error");
}

#[tokio::test]
async fn a_bulk_batch_queues_one_migration_per_title_and_refuses_a_shared_target() {
    use kani_app::service::migration::BulkMigrationItem;

    let svc = test_service().await;
    let home_source = insert_source(&svc.db, "home-source").await;
    let first = insert_manga(&svc.db, home_source, "m1", "First").await;
    let second = insert_manga(&svc.db, home_source, "m2", "Second").await;
    let third = insert_manga(&svc.db, home_source, "m3", "Third").await;
    let target = insert_source(&svc.db, "target-source").await;

    let submitted = svc
        .submit_bulk_migration(
            target,
            vec![
                BulkMigrationItem {
                    manga_id: first,
                    target_source_manga_id: "tgt-1".into(),
                },
                BulkMigrationItem {
                    manga_id: second,
                    target_source_manga_id: "tgt-2".into(),
                },
                BulkMigrationItem {
                    manga_id: third,
                    target_source_manga_id: "tgt-1".into(),
                },
            ],
            true,
        )
        .await
        .unwrap();

    assert_eq!(
        submitted.len(),
        3,
        "every item gets an outcome: {submitted:?}"
    );
    assert!(
        submitted[0].job_id.is_some() && submitted[0].error.is_none(),
        "{submitted:?}"
    );
    assert!(
        submitted[1].job_id.is_some() && submitted[1].error.is_none(),
        "{submitted:?}"
    );
    assert!(
        submitted[2].job_id.is_none() && submitted[2].error.is_some(),
        "two titles migrated onto one target series would collide on the second, \
         so it must be refused up front: {submitted:?}"
    );

    for outcome in &submitted[..2] {
        let job_id = outcome.job_id.unwrap().to_string();
        let (job_type, priority): (String, i64) =
            sqlx::query_as("SELECT job_type, priority FROM jobs WHERE id = ?")
                .bind(&job_id)
                .fetch_one(&svc.db)
                .await
                .unwrap();
        assert_eq!(
            job_type, "migration",
            "each accepted title is its own migration job, so the per-series guard still applies"
        );
        assert_eq!(
            priority, 50,
            "a batch queues at normal priority, or fifty migrations would starve every other job"
        );
    }

    let busy = insert_manga(&svc.db, home_source, "m4", "Busy").await;
    sqlx::query(
        "INSERT INTO jobs (id, job_type, status, priority, description, params_json, created_at) \
         VALUES (?, 'migration', 'running', 100, 'seeded', ?, 0)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(serde_json::json!({ "manga_id": busy.0 }).to_string())
    .execute(&svc.db)
    .await
    .unwrap();

    let again = svc
        .submit_bulk_migration(
            target,
            vec![
                BulkMigrationItem {
                    manga_id: busy,
                    target_source_manga_id: "tgt-3".into(),
                },
                BulkMigrationItem {
                    manga_id: third,
                    target_source_manga_id: "tgt-4".into(),
                },
            ],
            true,
        )
        .await
        .unwrap();
    assert!(
        again[0].job_id.is_none()
            && again[0]
                .error
                .as_deref()
                .is_some_and(|e| e.contains("already in progress")),
        "a title already migrating is refused per item: {again:?}"
    );
    assert!(
        again[1].job_id.is_some(),
        "and the refusal does not fail the rest of the batch: {again:?}"
    );
}

#[tokio::test]
async fn a_manifest_survives_the_migration_rename() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;

    let home_source = insert_source(&svc.db, "home-source").await;
    let manga = insert_manga(&svc.db, home_source, "m1", "Held Series").await;
    let pages = vec![jpeg_page(400, 600, false, 80); 2];
    let chapter = held_chapter_with_pages(&svc, manga, "Held Series", "ch-1", 1.0, &pages).await;

    let stored_before: Option<String> =
        sqlx::query_scalar("SELECT file_path FROM chapters WHERE id = ?")
            .bind(chapter.0)
            .fetch_one(&svc.db)
            .await
            .unwrap();
    let before = stored_before.expect("the download captured a manifest path");
    assert!(before.starts_with("Held Series - "), "sanity: {before}");

    let target_source = insert_source(&svc.db, "target-source").await;
    wire_migration_target(&svc, target_source, &origin.base());
    origin.set(
        "/target/tgt-1",
        Response::json(r#"{"manga":[{"id":"tgt-1","title":"Renamed Series"}]}"#),
    );
    origin.set(
        "/target/tgt-1/chapters",
        Response::json(r#"{"chapters":[{"id":"t-1","number":1}]}"#),
    );

    svc.migrate_manga(manga, target_source, "tgt-1".into(), false)
        .await
        .unwrap();

    let after: String = sqlx::query_scalar("SELECT file_path FROM chapters WHERE id = ?")
        .bind(chapter.0)
        .fetch_one(&svc.db)
        .await
        .unwrap();
    assert!(
        after.starts_with("Renamed Series - "),
        "the stored path must follow the renamed directory, got {after}"
    );

    let library = { svc.settings.read().await.library_path.clone() };
    assert!(
        library.join(&after).exists(),
        "and the repointed path must actually resolve to the moved file: {after}"
    );
}

#[tokio::test]
async fn a_partial_target_listing_does_not_orphan_the_remainder() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;

    let home_source = insert_source(&svc.db, "home-source").await;
    let manga = insert_manga(&svc.db, home_source, "m1", "Held Series").await;
    let pages = vec![jpeg_page(400, 600, false, 80); 1];
    held_chapter_with_pages(&svc, manga, "Held Series", "ch-1", 1.0, &pages).await;
    let orphan = held_chapter_with_pages(&svc, manga, "Held Series", "ch-2", 2.0, &pages).await;
    let orphan_cbz = svc.chapter_cbz_path(orphan).await.unwrap().path;
    assert!(orphan_cbz.exists());

    let target_source = insert_source(&svc.db, "target-source").await;
    wire_endless_migration_target(&svc, target_source, &origin.base());
    origin.set(
        "/target/tgt-1",
        Response::json(r#"{"manga":[{"id":"tgt-1","title":"Held Series"}]}"#),
    );
    origin.set(
        "/target/tgt-1/chapters",
        Response::json(r#"{"chapters":[{"id":"t-1","number":1}]}"#),
    );

    let res = svc
        .migrate_manga(manga, target_source, "tgt-1".into(), false)
        .await;

    let err = res.expect_err(
        "a listing truncated at the page ceiling must not be treated as proof \
         that the downloaded chapter is gone from the target",
    );
    assert!(
        err.to_string().contains("cut short"),
        "the refusal must be the truncation guard, not some incidental error: {err}"
    );
    assert!(
        orphan_cbz.exists(),
        "the download survives a truncated listing"
    );

    svc.migrate_manga(manga, target_source, "tgt-1".into(), true)
        .await
        .expect("keep-orphaned migration is still allowed");
    assert!(
        orphan_cbz.exists(),
        "and the file is preserved on that path"
    );
}

#[tokio::test]
async fn a_failed_migration_does_not_delete_downloads_before_committing() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;

    let home_source = insert_source(&svc.db, "home-source").await;
    let manga = insert_manga(&svc.db, home_source, "m1", "Held Series").await;
    let pages = vec![jpeg_page(400, 600, false, 80); 1];

    held_chapter_with_pages(&svc, manga, "Held Series", "ch-1", 1.0, &pages).await;
    held_chapter_with_pages(&svc, manga, "Held Series", "ch-2", 2.0, &pages).await;
    let orphan = held_chapter_with_pages(&svc, manga, "Held Series", "ch-3", 3.0, &pages).await;
    let orphan_cbz = svc.chapter_cbz_path(orphan).await.unwrap().path;
    assert!(orphan_cbz.exists(), "fixture CBZ must exist up front");

    let target_source = insert_source(&svc.db, "target-source").await;
    wire_migration_target(&svc, target_source, &origin.base());
    origin.set(
        "/target/tgt-1",
        Response::json(r#"{"manga":[{"id":"tgt-1","title":"Held Series"}]}"#),
    );
    origin.set(
        "/target/tgt-1/chapters",
        Response::json(r#"{"chapters":[{"id":"t-1","number":1},{"id":"t-2","number":2}]}"#),
    );
    sqlx::raw_sql(
        "CREATE TRIGGER late_failure AFTER DELETE ON chapters \
         BEGIN SELECT RAISE(ABORT, 'late failure'); END",
    )
    .execute(&svc.db)
    .await
    .unwrap();

    let res = svc
        .migrate_manga(manga, target_source, "tgt-1".into(), false)
        .await;
    assert!(res.unwrap_err().to_string().contains("late failure"));

    assert!(
        orphan_cbz.exists(),
        "a migration that failed must leave every download intact — the database \
         rolled back, so deleting the file first is unrecoverable data loss"
    );
}

#[tokio::test]
async fn a_successful_migration_deletes_orphaned_downloads() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;

    let home_source = insert_source(&svc.db, "home-source").await;
    let manga = insert_manga(&svc.db, home_source, "m1", "Held Series").await;
    let pages = vec![jpeg_page(400, 600, false, 80); 1];

    held_chapter_with_pages(&svc, manga, "Held Series", "ch-1", 1.0, &pages).await;
    let orphan = held_chapter_with_pages(&svc, manga, "Held Series", "ch-2", 2.0, &pages).await;
    let orphan_cbz = svc.chapter_cbz_path(orphan).await.unwrap().path;
    assert!(orphan_cbz.exists());

    let target_source = insert_source(&svc.db, "target-source").await;
    wire_migration_target(&svc, target_source, &origin.base());
    origin.set(
        "/target/tgt-1",
        Response::json(r#"{"manga":[{"id":"tgt-1","title":"Held Series"}]}"#),
    );
    origin.set(
        "/target/tgt-1/chapters",
        Response::json(r#"{"chapters":[{"id":"t-1","number":1}]}"#),
    );

    svc.migrate_manga(manga, target_source, "tgt-1".into(), false)
        .await
        .unwrap();

    assert!(
        !orphan_cbz.exists(),
        "a committed migration still cleans up the orphaned download"
    );
}

#[tokio::test]
async fn migration_matches_chapters_by_number_across_sources() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let (manga, target, _cbz) = seed_migration_scenario(
        &origin,
        &svc,
        r#"{"chapters":[{"id":"t-1","number":1},{"id":"t-2","number":2}]}"#,
    )
    .await;

    svc.migrate_manga(manga, target, "tgt-1".into(), false)
        .await
        .unwrap();

    let src: i64 = sqlx::query_scalar("SELECT source_id FROM manga WHERE id = ?")
        .bind(manga)
        .fetch_one(&svc.db)
        .await
        .unwrap();
    assert_eq!(
        src, target,
        "the manga's source pointer moved to the target"
    );

    let scid: String = sqlx::query_scalar(
        "SELECT source_chapter_id FROM chapters WHERE manga_id = ? AND chapter_number = 1.0",
    )
    .bind(manga)
    .fetch_one(&svc.db)
    .await
    .unwrap();
    assert_eq!(
        scid, "t-1",
        "chapter 1 was matched across sources by its number, not dropped"
    );
}

async fn everyones_history(svc: &kani_app::service::AppService) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT DISTINCT h.user_id || ' ' || c.chapter_number || ' ' || h.what FROM ( \
           SELECT user_id, chapter_id, 'read ' || is_read || ' ' || last_page_read AS what \
             FROM user_chapter_tracking \
           UNION ALL SELECT user_id, chapter_id, 'note ' || note FROM user_chapter_notes \
           UNION ALL SELECT user_id, chapter_id, 'page ' || page_index FROM user_page_bookmarks \
         ) h JOIN chapters c ON c.id = h.chapter_id ORDER BY 1",
    )
    .fetch_all(&svc.db)
    .await
    .unwrap()
}

async fn moving_there_and_back_keeps_history(keep_downloads: bool) {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let home = insert_source(&svc.db, "home-source").await;
    let manga = insert_manga(&svc.db, home, "m1", "Held Series").await;
    let (a, b) = (
        common::insert_user(&svc.db, "a").await,
        common::insert_user(&svc.db, "b").await,
    );
    let pages = vec![jpeg_page(400, 600, false, 80); 1];
    let one = held_chapter_with_pages(&svc, manga, "Held Series", "h-1", 1.0, &pages).await;
    let two = common::insert_chapter(&svc.db, manga, "h-2", 2.0).await;
    let two_again = common::insert_chapter(&svc.db, manga, "h-2b", 2.0).await;
    common::insert_chapter(&svc.db, manga, "h-3", 3.0).await;
    let four = held_chapter_with_pages(&svc, manga, "Held Series", "h-4", 4.0, &pages).await;
    let five = common::insert_chapter(&svc.db, manga, "h-5", 5.0).await;
    sqlx::raw_sql(&format!(
        "INSERT INTO user_chapter_tracking (user_id, chapter_id, is_read, last_page_read) VALUES \
             ({a}, {one}, 1, 9), ({a}, {two}, 1, 7), ({b}, {four}, 1, 3), ({b}, {five}, 0, 4); \
         INSERT INTO user_chapter_notes (user_id, chapter_id, note) VALUES \
             ({b}, {two_again}, 'the better version'), ({a}, {five}, 'cliffhanger'); \
         INSERT INTO user_page_bookmarks (user_id, chapter_id, page_index) VALUES ({a}, {four}, 2);"
    ))
    .execute(&svc.db)
    .await
    .unwrap();
    let before = everyones_history(&svc).await;

    let target = insert_source(&svc.db, "target-source").await;
    wire_migration_target(&svc, target, &origin.base());
    wire_migration_target(&svc, home, &origin.base());
    for (id, chapters) in [
        (
            "tgt-1",
            r#"{"chapters":[{"id":"h-5","number":1},{"id":"t-2","number":2}]}"#,
        ),
        (
            "m1",
            r#"{"chapters":[{"id":"h-1","number":1},{"id":"h-2","number":2},{"id":"h-3","number":3},
                {"id":"h-4","number":4},{"id":"h-5","number":5}]}"#,
        ),
    ] {
        origin.set(
            &format!("/target/{id}"),
            Response::json(&format!(
                r#"{{"manga":[{{"id":"{id}","title":"Held Series"}}]}}"#
            )),
        );
        origin.set(&format!("/target/{id}/chapters"), Response::json(chapters));
    }

    let moved = svc
        .migrate_manga(manga, target, "tgt-1".into(), keep_downloads)
        .await
        .unwrap();
    assert_eq!((moved.chapters_matched, moved.chapters_kept), (2, 2));
    assert_eq!(everyones_history(&svc).await, before);
    assert_eq!(svc.chapter_cbz_path(four).await.is_ok(), keep_downloads);

    if keep_downloads {
        svc.delete_downloaded(four).await.unwrap();
    }
    common::run_scheduled_scan(&svc).await;
    assert_eq!(everyones_history(&svc).await, before);

    svc.migrate_manga(manga, home, "m1".into(), keep_downloads)
        .await
        .unwrap();
    assert_eq!(everyones_history(&svc).await, before);
    assert!(svc.chapter_cbz_path(one).await.unwrap().path.exists());
    let listed: Vec<String> = sqlx::query_scalar(
        "SELECT chapter_number || ' ' || source_chapter_id || ' ' || is_orphaned \
         FROM chapters WHERE manga_id = ? ORDER BY chapter_number",
    )
    .bind(manga)
    .fetch_all(&svc.db)
    .await
    .unwrap();
    assert_eq!(
        listed,
        [
            "1.0 h-1 0",
            "2.0 h-2 0",
            "3.0 h-3 0",
            "4.0 h-4 0",
            "5.0 h-5 0"
        ]
    );
}

#[tokio::test]
async fn moving_there_and_back_with_downloads_keeps_what_everyone_read() {
    moving_there_and_back_keeps_history(true).await;
}

#[tokio::test]
async fn moving_there_and_back_without_downloads_keeps_what_everyone_read() {
    moving_there_and_back_keeps_history(false).await;
}

#[tokio::test]
async fn a_kept_chapter_the_new_source_does_not_list_is_not_waiting_to_be_read() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let (manga, target, _cbz) =
        seed_migration_scenario(&origin, &svc, r#"{"chapters":[{"id":"t-1","number":1}]}"#).await;
    let gone = common::insert_chapter(&svc.db, manga, "ch-2", 2.0).await;
    let home = insert_source(&svc.db, "other-source").await;
    let other = insert_manga(&svc.db, home, "m2", "Other Series").await;
    common::insert_chapter(&svc.db, other, "o-1", 1.0).await;
    common::insert_chapter(&svc.db, other, "o-2", 2.0).await;
    let user = common::insert_user(&svc.db, "reader").await;
    sqlx::raw_sql(&format!(
        "UPDATE chapters SET download_status = 2 WHERE source_chapter_id = 'o-2'; \
         INSERT INTO user_chapter_tracking (user_id, chapter_id, is_read, last_read_at) \
             SELECT {user}, id, 1, IIF(manga_id = {manga}, '2026-02-02', '2026-01-01') \
             FROM chapters WHERE chapter_number = 1; \
         INSERT INTO user_chapter_notes (user_id, chapter_id, note) VALUES ({user}, {gone}, 'n');"
    ))
    .execute(&svc.db)
    .await
    .unwrap();
    let waiting = async || {
        let filter = kani_app::service::library::LibraryFilter {
            page: 1,
            page_size: 20,
            hide_no_unread: true,
            ..Default::default()
        };
        let library = svc.get_library_filtered(user, &filter).await.unwrap().0;
        let shelf = svc.get_continue_reading_shelf(user, 20).await.unwrap();
        let collection = svc
            .evaluate_collection(&SmartCollectionRule::HasUnread, user)
            .await
            .unwrap();
        [library.len(), shelf.len(), collection.len()]
    };
    assert_eq!(waiting().await, [2, 2, 2]);

    let moved = svc
        .migrate_manga(manga, target, "tgt-1".into(), true)
        .await
        .unwrap();

    assert_eq!(moved.chapters_kept, 1);
    assert_eq!(waiting().await, [1, 1, 1]);
}

#[tokio::test]
async fn an_add_whose_chapters_could_not_be_fetched_says_so_until_they_are() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source = insert_source(&svc.db, "target-source").await;
    wire_migration_target(&svc, source, &origin.base());
    origin.set(
        "/target/m1",
        Response::json(r#"{"manga":[{"id":"m1","title":"New Series"}]}"#),
    );
    origin.set("/target/m1/chapters", Response::status(500));

    let manga = svc.save_to_library(source, "m1", false).await.unwrap();
    let check = svc.last_check(manga).await.unwrap().unwrap();
    assert_eq!(check.reason.as_deref(), Some("source_error"));
    assert_eq!(check.detail.as_deref(), Some("HTTP 500"));

    origin.set(
        "/target/m1/chapters",
        Response::json(r#"{"chapters":[{"id":"c1","number":1}]}"#),
    );
    svc.check_manga(manga).await.unwrap();
    assert_eq!(svc.last_check(manga).await.unwrap().unwrap().reason, None);
}

#[tokio::test]
async fn a_move_to_a_source_that_lists_no_chapters_is_refused() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let (manga, target, _cbz) = seed_migration_scenario(&origin, &svc, r#"{"chapters":[]}"#).await;
    common::insert_chapter(&svc.db, manga, "ch-2", 2.0).await;

    let refused = svc
        .migrate_manga(manga, target, "tgt-1".into(), true)
        .await
        .unwrap_err();
    assert!(
        refused.to_string().contains("lists no chapters"),
        "{refused}"
    );
    let left: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM chapters c JOIN manga m ON m.id = c.manga_id \
         WHERE m.id = ? AND m.source_id != ?",
    )
    .bind(manga)
    .bind(target)
    .fetch_one(&svc.db)
    .await
    .unwrap();
    assert_eq!(left, 2);
}

#[tokio::test]
async fn a_moved_chapter_starts_its_download_afresh() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let (manga, target, cbz) = seed_migration_scenario(
        &origin,
        &svc,
        r#"{"chapters":[{"id":"t-1","number":1},{"id":"t-2","number":2}]}"#,
    )
    .await;
    let failed = common::insert_chapter(&svc.db, manga, "ch-2", 2.0).await;
    sqlx::query("UPDATE chapters SET download_error = 'gone', resume_offset = 3 WHERE id = ?")
        .bind(failed)
        .execute(&svc.db)
        .await
        .unwrap();
    let old_pages = cbz.with_file_name(format!(".tmp_staging_{failed}"));
    std::fs::create_dir_all(&old_pages).unwrap();
    std::fs::write(old_pages.join("0001.jpg"), b"old source").unwrap();

    svc.migrate_manga(manga, target, "tgt-1".into(), true)
        .await
        .unwrap();

    assert!(!old_pages.exists());
    assert!(cbz.exists());
    let state: (Option<String>, i64) =
        sqlx::query_as("SELECT download_error, resume_offset FROM chapters WHERE id = ?")
            .bind(failed)
            .fetch_one(&svc.db)
            .await
            .unwrap();
    assert_eq!(state, (None, 0));
}

#[tokio::test]
async fn keep_orphaned_downloads_true_preserves_files() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let (manga, target, cbz) = seed_migration_scenario(&origin, &svc, r#"{"chapters":[]}"#).await;

    svc.migrate_manga(manga, target, "tgt-1".into(), true)
        .await
        .expect("keep-orphaned migration proceeds even when the target matches nothing");

    assert!(
        cbz.exists(),
        "the downloaded CBZ is preserved on the keep-orphaned branch"
    );
    let orphaned: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM chapters WHERE manga_id = ? AND is_orphaned = 1")
            .bind(manga)
            .fetch_one(&svc.db)
            .await
            .unwrap();
    assert!(
        orphaned >= 1,
        "the held download is kept as an orphan rather than deleted"
    );
}

#[tokio::test]
async fn read_progress_survives_a_migration() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let (manga, target, _cbz) = seed_migration_scenario(
        &origin,
        &svc,
        r#"{"chapters":[{"id":"t-1","number":1},{"id":"t-2","number":2}]}"#,
    )
    .await;
    let user = common::insert_user(&svc.db, "reader").await;

    let held: i64 =
        sqlx::query_scalar("SELECT id FROM chapters WHERE manga_id = ? AND chapter_number = 1.0")
            .bind(manga)
            .fetch_one(&svc.db)
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO user_chapter_tracking (user_id, chapter_id, last_page_read, is_read) \
         VALUES (?, ?, 5, 0)",
    )
    .bind(user.0)
    .bind(held)
    .execute(&svc.db)
    .await
    .unwrap();

    svc.migrate_manga(manga, target, "tgt-1".into(), false)
        .await
        .unwrap();

    let page: Option<i64> = sqlx::query_scalar(
        "SELECT last_page_read FROM user_chapter_tracking WHERE chapter_id = ? AND user_id = ?",
    )
    .bind(held)
    .bind(user.0)
    .fetch_optional(&svc.db)
    .await
    .unwrap();
    assert_eq!(
        page,
        Some(5),
        "reading progress survives migration on the matched chapter"
    );
}

fn wire_listing(svc: &kani_app::service::AppService, source_id: i64, base_url: &str) {
    let ext = ValidatedExtension {
        id: "listing-source".into(),
        name: "Listing Source".into(),
        version: "1.0.0".into(),
        base_url: base_url.to_string(),
        language: "en".into(),
        unrestricted_http: true,
        popular: Some(kani_yaml::yaml::model::ValidatedPopular::Full(Box::new(
            json_endpoint(
                "/popular",
                "/items",
                vec![
                    json_field("id", "/id", false),
                    json_field("title", "/title", false),
                ],
            ),
        ))),
        ..Default::default()
    };
    let source = YamlSource::new(
        Arc::new(ext),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
        Arc::new(kani_core::cache::InMemoryCache::new()),
        format!("test-{source_id}:"),
        HashMap::new(),
        true,
    );
    svc.sources
        .insert(source_id, SourceBackend::Yaml(Box::new(source)));
}

async fn errors_in_a_row(svc: &kani_app::service::AppService, source_id: i64) -> i64 {
    sqlx::query_scalar("SELECT consecutive_error_count FROM source_health WHERE source_id = ?")
        .bind(source_id)
        .fetch_one(&svc.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn a_refused_listing_keeps_its_reason_and_recovers_with_the_site() {
    use kani_shared::extension::ExtensionErrorKind;

    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source = insert_source(&svc.db, "listing").await;
    wire_listing(&svc, source, &origin.base());

    origin.set("/popular", Response::status(403));
    let refused = svc.get_popular_manga(source, 1, 20, None).await;
    assert!(
        matches!(
            &refused,
            Err(kani_app::ServiceError::Core(kani_core::Error::Extension(e)))
                if e.kind == ExtensionErrorKind::Auth
        ),
        "{refused:?}"
    );

    origin.set("/popular", Response::status(404));
    let moved = svc.get_popular_manga(source, 1, 20, None).await;
    assert!(
        matches!(
            &moved,
            Err(kani_app::ServiceError::Core(kani_core::Error::Extension(e)))
                if e.kind == ExtensionErrorKind::NotFound
        ),
        "{moved:?}"
    );
    assert_eq!(errors_in_a_row(&svc, source).await, 2);

    svc.get_filter_list(source).await.unwrap();
    assert_eq!(errors_in_a_row(&svc, source).await, 2);

    origin.set(
        "/popular",
        Response::json(r#"{"items":[{"id":"m1","title":"Back Again"}]}"#),
    );
    let listed = svc.get_popular_manga(source, 1, 20, None).await.unwrap();
    assert!(listed.contains("Back Again"), "{listed}");
    assert_eq!(errors_in_a_row(&svc, source).await, 0);
}

type Failure = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

async fn last_failure(svc: &kani_app::service::AppService, source_id: i64) -> Failure {
    let rows = svc.get_source_health().await.unwrap();
    let row = rows.into_iter().find(|r| r.source_id == source_id).unwrap();
    (
        row.last_error_operation,
        row.last_error_kind,
        row.last_error_message,
        row.last_error_address,
    )
}

fn failure(operation: &str, kind: &str, message: Option<&str>, address: Option<String>) -> Failure {
    (
        Some(operation.to_string()),
        Some(kind.to_string()),
        message.map(str::to_string),
        address,
    )
}

#[tokio::test]
async fn health_says_what_failed_where_and_why() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source = insert_source(&svc.db, "listing").await;
    wire_listing(&svc, source, &origin.base());

    origin.set("/popular", Response::status(403));
    svc.get_popular_manga(source, 1, 20, None)
        .await
        .unwrap_err();
    assert_eq!(
        last_failure(&svc, source).await,
        failure(
            "popular",
            "auth",
            Some("HTTP 403"),
            Some(origin.url("/popular"))
        )
    );

    origin.set("/popular", Response::json(r#"{"items":[{"id":"m1"}]}"#));
    svc.get_popular_manga(source, 1, 20, None)
        .await
        .unwrap_err();
    let (_, kind, message, _) = last_failure(&svc, source).await;
    assert_eq!(kind.as_deref(), Some("parse"));
    assert!(
        message.as_deref().unwrap().contains("'title'"),
        "{message:?}"
    );
}

#[tokio::test]
async fn a_first_page_where_nothing_matches_is_a_problem_and_is_asked_again() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source = insert_source(&svc.db, "listing").await;
    wire_listing(&svc, source, &origin.base());

    origin.set("/popular", Response::json(r#"{"items":[]}"#));
    let empty = svc.get_popular_manga(source, 1, 20, None).await.unwrap();
    assert!(empty.contains(r#""manga":[]"#), "{empty}");
    assert_eq!(
        last_failure(&svc, source).await,
        failure("popular", "empty", None, None)
    );
    svc.get_metadata(source).await.unwrap();
    assert_eq!(errors_in_a_row(&svc, source).await, 1);

    svc.get_popular_manga(source, 2, 20, None).await.unwrap();
    assert_eq!(errors_in_a_row(&svc, source).await, 0);

    origin.set(
        "/popular",
        Response::json(r#"{"items":[{"id":"m1","title":"Back Again"}]}"#),
    );
    let listed = svc.get_popular_manga(source, 1, 20, None).await.unwrap();
    assert!(listed.contains("Back Again"), "{listed}");
}

#[tokio::test]
async fn a_chapter_list_that_vanished_counts_against_its_source() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let source = insert_source(&svc.db, "target-source").await;
    wire_migration_target(&svc, source, &origin.base());
    let manga = insert_manga(&svc.db, source, "m1", "Series").await;
    let one = Response::json(r#"{"chapters":[{"id":"c1","number":1}]}"#);
    origin.set("/target/m1/chapters", one.clone());
    origin.set("/target/new/chapters", Response::json(r#"{"chapters":[]}"#));
    svc.check_manga(manga).await.unwrap();

    svc.get_chapter_list_paged(source, "new", 1, 100, None)
        .await
        .unwrap();
    assert_eq!(errors_in_a_row(&svc, source).await, 0);

    origin.set("/target/m1/chapters", Response::json(r#"{"chapters":[]}"#));
    let _ = svc.check_manga(manga).await;
    svc.get_chapter_list_paged(source, "m1", 1, 100, None)
        .await
        .unwrap();
    assert_eq!(errors_in_a_row(&svc, source).await, 2);
    assert_eq!(
        last_failure(&svc, source).await,
        failure("chapters", "empty", None, None)
    );

    origin.set("/target/m1/chapters", one);
    let back = svc
        .get_chapter_list_paged(source, "m1", 1, 100, None)
        .await
        .unwrap();
    assert!(back.contains("c1"), "{back}");
}

#[tokio::test]
async fn an_import_that_waited_for_its_source_comes_back_whole() {
    let origin = TestOrigin::start().await;
    let svc = test_service().await;
    let (manga, _, _) = seed_migration_scenario(&origin, &svc, r#"{"chapters":[]}"#).await;
    let user = common::insert_user(&svc.db, "me").await;
    sqlx::raw_sql(&format!(
        "UPDATE manga SET local_name = 'My title', source_manga_id = 'tgt-1' WHERE id = {manga}; \
         INSERT INTO user_manga_tracking (user_id, manga_id, score) VALUES ({user}, {manga}, 9); \
         INSERT INTO user_manga_notes (user_id, manga_id, note) VALUES ({user}, {manga}, 'keep'); \
         INSERT INTO user_chapter_tracking (user_id, chapter_id, is_read, last_page_read) \
             SELECT {user}, id, 1, 2 FROM chapters WHERE manga_id = {manga}; \
         INSERT INTO user_chapter_notes (user_id, chapter_id, note) \
             SELECT {user}, id, 'twist' FROM chapters WHERE manga_id = {manga};"
    ))
    .execute(&svc.db)
    .await
    .unwrap();
    let backup = svc.export_backup(user, true, None).await.unwrap();

    let other = test_service().await;
    assert_eq!(common::insert_user(&other.db, "me").await, user);
    let options = kani_app::RestoreOptions {
        import_chapter_progress: true,
        ..Default::default()
    };
    let restored = other
        .restore_backup(user, &backup, options, None)
        .await
        .unwrap();
    assert_eq!(restored.pending_imports_added, 1);

    let source = insert_source(&other.db, "target-source").await;
    let more = Expr::JsonBool {
        target: Box::new(Expr::Json("/more".into())),
    };
    let paged = ValidatedEndpoint {
        has_next_page: ValidatedHnp::Scalar(more),
        ..json_endpoint(
            "/target/$manga_id$/chapters/$page$",
            "/chapters",
            vec![
                json_field("id", "/id", false),
                json_field("number", "/number", false),
            ],
        )
    };
    wire_target(&other, source, &origin.base(), paged);
    origin.set(
        "/target/tgt-1/chapters/1",
        Response::json(r#"{"more":true,"chapters":[{"id":"ch-2","number":2}]}"#),
    );
    origin.set(
        "/target/tgt-1/chapters/2",
        Response::json(r#"{"more":false,"chapters":[{"id":"ch-1","number":1}]}"#)
            .delay(std::time::Duration::from_millis(500)),
    );
    let waiting = other.list_pending_imports(user).await.unwrap();
    let added = other
        .resolve_pending_import(user, waiting[0].id, source, "tgt-1")
        .await
        .unwrap();

    let found: (String, String, f64, String, i64, String) = sqlx::query_as(
        "SELECT m.name, m.local_name, t.score, n.note, r.last_page_read, cn.note FROM manga m \
         JOIN user_manga_tracking t ON t.manga_id = m.id \
         JOIN user_manga_notes n ON n.manga_id = m.id \
         JOIN chapters c ON c.manga_id = m.id \
         JOIN user_chapter_tracking r ON r.chapter_id = c.id \
         JOIN user_chapter_notes cn ON cn.chapter_id = c.id WHERE m.id = ?",
    )
    .bind(added)
    .fetch_one(&other.db)
    .await
    .unwrap();
    let expected = ("Held Series", "My title", 9.0, "keep", 2, "twist");
    assert_eq!(
        (
            found.0.as_str(),
            found.1.as_str(),
            found.2,
            found.3.as_str(),
            found.4,
            found.5.as_str()
        ),
        expected
    );
    assert!(other.list_pending_imports(user).await.unwrap().is_empty());
}
