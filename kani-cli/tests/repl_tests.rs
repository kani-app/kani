#![allow(clippy::unwrap_used)]

use kani_cli::repl::{explain, resolve, test_cmd};
use std::path::Path;

fn fixture(name: &str) -> String {
    Path::new("tests/fixtures")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

#[test]
fn inspect_repl_test_yaml() {
    kani_cli::repl::inspect::run(&fixture("repl-test.yaml")).unwrap();
}

#[test]
fn explain_trim_chain_has_steps() {
    let trace = explain::explain(r#"self.first("a").text().trim()"#).unwrap();
    assert!(
        trace.len() >= 3,
        "expected ≥3 trace steps, got {}",
        trace.len()
    );
    assert_eq!(
        trace.steps[0].expr_kind, "Trim",
        "outermost step should be Trim"
    );
    let last = trace.steps.last().unwrap();
    assert_eq!(last.expr_kind, "Self", "innermost step should be Self");
}

#[test]
fn explain_longer_chain() {
    let trace = explain::explain(r#"self.first("a").attr("href").split("/").at(-1)"#).unwrap();
    assert!(
        trace.len() >= 3,
        "expected ≥3 trace steps, got {}",
        trace.len()
    );
    assert_eq!(trace.steps[0].expr_kind, "At");
    assert_eq!(trace.steps.last().unwrap().expr_kind, "Self");
}

#[test]
fn explain_display_formatting() {
    let trace = explain::explain(r#"self.text().trim()"#).unwrap();
    let rendered = trace.to_string();
    assert!(rendered.contains("[Trim]"), "expected [Trim] in output");
    assert!(rendered.contains("[Text]"), "expected [Text] in output");
    assert!(rendered.contains("[Self]"), "expected [Self] in output");
    assert!(
        rendered.contains("  [Text]"),
        "Text should be indented under Trim"
    );
}

#[test]
fn test_command_counts_rows() {
    test_cmd::run_test(
        &fixture("repl-test.yaml"),
        &fixture("repl-test.har"),
        "popular",
        3,
        None,
    )
    .unwrap();
}

#[test]
fn test_command_wrong_count_fails() {
    let result = test_cmd::run_test(
        &fixture("repl-test.yaml"),
        &fixture("repl-test.har"),
        "popular",
        99,
        None,
    );
    assert!(result.is_err(), "should fail with wrong expected count");
}

#[test]
fn replay_matches_expected() {
    test_cmd::run_replay(
        &fixture("repl-test.yaml"),
        &fixture("repl-test.har"),
        "popular",
        &fixture("expected-popular.json"),
        None,
    )
    .unwrap();
}

/// The request a source would send is the thing a fixture cannot check, so it
/// gets asserted directly: declared queries, filter defaults, the multiselect
/// shape, and the pagination offset all have to appear.
#[test]
fn resolve_builds_the_request_the_host_would_send() {
    let (ext, ep, _) =
        test_cmd::load_endpoint(&fixture("resolve-request.yaml"), "popular").unwrap();
    let inputs = resolve::Inputs {
        args: vec!["page=3".to_string()],
        filters: vec!["tags=action,drama".to_string()],
        ..Default::default()
    };
    let resolved = resolve::resolve(&ext, &ep, "popular", &inputs).unwrap();

    assert_eq!(
        resolved.url(),
        "https://api.example.com/items?from=page-3&order=score&rating=safe&tags[]=action&tags[]=drama&page=3"
    );
}

#[test]
fn resolve_applies_declared_filter_defaults_without_overrides() {
    let (ext, ep, _) =
        test_cmd::load_endpoint(&fixture("resolve-request.yaml"), "popular").unwrap();
    let resolved = resolve::resolve(&ext, &ep, "popular", &resolve::Inputs::default()).unwrap();

    let rating: Vec<_> = resolved
        .request
        .queries
        .iter()
        .filter(|(k, _)| k == "rating")
        .collect();
    assert_eq!(
        rating,
        vec![&("rating".to_string(), "safe".to_string())],
        "the declared default was not applied: {:?}",
        resolved.request.queries
    );
}

fn resolved(endpoint: &str, args: &[&str], prefs: &[&str]) -> resolve::ResolvedRequest {
    let (ext, ep, _) = test_cmd::load_endpoint(&fixture("resolve-inputs.yaml"), endpoint).unwrap();
    let inputs = resolve::Inputs {
        args: args.iter().map(|a| a.to_string()).collect(),
        prefs: prefs.iter().map(|p| p.to_string()).collect(),
        ..Default::default()
    };
    resolve::resolve(&ext, &ep, endpoint, &inputs).unwrap()
}

#[test]
fn resolve_fills_preferences_from_their_defaults() {
    let request = resolved("popular", &[], &[]).request;
    assert_eq!(request.url, "https://api.example.com/en%2Fgb/items");
    assert_eq!(
        request.queries,
        [
            ("page", "1"),
            ("size", "20"),
            ("timeframe", "weekly"),
            ("window", "last-weekly")
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()))
    );
    assert_eq!(
        request.headers,
        [("X-Token".to_string(), "Bearer ".to_string())]
    );
}

#[test]
fn resolve_prefers_a_given_preference_over_its_default() {
    let request = resolved("popular", &[], &["timeframe=daily", "api_key=a=b"]).request;
    assert!(
        request
            .queries
            .contains(&("timeframe".to_string(), "daily".to_string()))
    );
    assert_eq!(request.headers[0].1, "Bearer a=b");
}

#[test]
fn resolve_decodes_a_composite_id() {
    for args in [
        &["manga_id=h1|one-piece"][..],
        &["manga.hid=h1", "manga.slug=one-piece"],
    ] {
        let request = resolved("manga_details", args, &[]).request;
        assert_eq!(request.url, "https://api.example.com/manga/h1/one-piece");
    }
}

#[test]
fn resolve_renders_the_request_body() {
    let request = resolved("search", &["query=one piece", "page=2"], &[]).request;
    let body = request.body.expect("the declared body");
    assert_eq!(body.content_type, "application/json");
    let sent: serde_json::Value = serde_json::from_slice(&body.bytes).unwrap();
    assert_eq!(
        sent,
        serde_json::json!({ "text": "one piece", "page": 2, "order": "weekly" })
    );
}

#[test]
fn resolve_refuses_a_preference_the_source_does_not_declare() {
    let (ext, ep, _) = test_cmd::load_endpoint(&fixture("resolve-inputs.yaml"), "popular").unwrap();
    let inputs = resolve::Inputs {
        prefs: vec!["timefram=daily".to_string()],
        ..Default::default()
    };
    let error = resolve::resolve(&ext, &ep, "popular", &inputs)
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("timefram"), "{error}");
    assert!(error.contains("timeframe, region, api_key"), "{error}");
}

#[test]
fn record_sends_the_preferences_composite_id_and_body() {
    use std::io::{Read, Write};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut received = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = stream.read(&mut chunk).unwrap();
            received.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&received).to_string();
            if n == 0 || text.contains("\"weekly\"") {
                break;
            }
        }
        let body = r#"{"items":[]}"#;
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        String::from_utf8_lossy(&received).to_string()
    });

    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.yaml");
    let yaml = std::fs::read_to_string(fixture("resolve-inputs.yaml"))
        .unwrap()
        .replace("https://api.example.com", &format!("http://{address}"));
    std::fs::write(&source, yaml).unwrap();
    let output = dir.path().join("out.har");

    kani_cli::repl::record::run_with(
        &source.to_string_lossy(),
        "search",
        &resolve::Inputs {
            args: vec!["query=naruto".to_string()],
            ..Default::default()
        },
        &output.to_string_lossy(),
        kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true),
    )
    .unwrap();

    let received = server.join().unwrap();
    assert!(received.starts_with("POST /search"), "{received}");
    assert!(received.contains(r#""text":"naruto""#), "{received}");
    assert!(received.contains(r#""order":"weekly""#), "{received}");
    assert!(output.exists());
}
