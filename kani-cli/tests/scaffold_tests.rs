#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::path::Path;

use kani_cli::commands::{build, check, new};
use kani_cli::repl::{record, resolve::Inputs, test_cmd};

const LISTING: &str = r#"<a class="item" href="/manga/m1"><h2>One</h2></a>
    <a class="item" href="/manga/m2"><h2>Two</h2></a>"#;
const SERIES: &str = r#"<h1>One</h1><p class="status">Ongoing</p><b class="tag">Action</b>
    <a class="chapter" href="/read/c2">2</a><a class="chapter" href="/read/c1">1</a>"#;
const PAGES: &str = r#"<img src="/1.png"><img src="/2.png"><img src="/3.png">"#;

fn serve() -> std::net::SocketAddr {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut received = vec![0u8; 8192];
            let n = stream.read(&mut received).unwrap();
            let request = String::from_utf8_lossy(&received[..n]).to_string();
            let (status, body) = match request.split(' ').nth(1).unwrap_or_default() {
                path if path.starts_with("/find?") => ("200 OK", LISTING),
                "/manga/m1" => ("200 OK", SERIES),
                "/read/c1" => ("200 OK", PAGES),
                _ => ("404 Not Found", ""),
            };
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    address
}

#[test]
fn every_endpoint_of_a_filled_in_scaffold_can_be_recorded_and_tested() {
    let dir = tempfile::tempdir().unwrap();
    new::run_in(dir.path(), "my-source").unwrap();
    let file = dir.path().join("my-source.yaml");
    let blank = std::fs::read_to_string(&file).unwrap();
    let (listing, rest) = blank.split_once("  manga_details:").unwrap();
    let filled = format!(
        "{}  manga_details:{}",
        listing
            .replace("/TODO/search", "/find")
            .replace("\"TODO\"", "\".item\""),
        rest.replace("/TODO/$manga_id$", "/manga/$manga_id$")
            .replace("/TODO/$chapter_id$", "/read/$chapter_id$")
            .replace("\"TODO\"", "\".chapter\"")
    )
    .replace("https://TODO.example.com", &format!("http://{}", serve()));
    assert!(!filled.replace("fill in the TODOs", "").contains("TODO"));
    std::fs::write(&file, filled).unwrap();
    assert_eq!(check::problems(&file).unwrap(), Vec::<String>::new());

    let file = file.to_str().unwrap();
    for (endpoint, args, rows) in [
        ("popular", vec![], 2),
        ("search", vec!["query=one"], 2),
        ("manga_details", vec!["manga_id=m1"], 1),
        ("chapter_list", vec!["manga_id=m1"], 2),
        ("pages", vec!["chapter_id=c1"], 3),
    ] {
        let har = dir.path().join(format!("{endpoint}.har"));
        let har = har.to_str().unwrap();
        let inputs = Inputs {
            args: args.into_iter().map(str::to_string).collect(),
            ..Default::default()
        };
        let http = kani_core::http::SmartClient::new(None)
            .unwrap()
            .with_allow_loopback_egress(true);
        record::run_with(file, endpoint, &inputs, har, http)
            .unwrap_or_else(|e| panic!("record {endpoint}: {e}"));
        test_cmd::run_test(file, har, endpoint, rows, None)
            .unwrap_or_else(|e| panic!("test {endpoint}: {e}"));
    }
}

#[test]
fn a_new_rust_extension_builds_into_something_kani_would_install() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_str().unwrap();
    new::run_rust(
        "My Source",
        Some(root),
        Some(&workspace.join("kani-shared")),
    )
    .unwrap();
    std::fs::copy(
        workspace.join("Cargo.lock"),
        dir.path().join("kani-my-source/Cargo.lock"),
    )
    .unwrap();

    let out = dir.path().join("out");
    build::run(
        Some("kani-my-source"),
        false,
        false,
        None,
        Some(root),
        out.to_str(),
        true,
    )
    .unwrap();

    let found = check::inspect(&out.join("my-source.wasm")).unwrap();
    assert_eq!(found.problems, Vec::<String>::new());
    let identity = found.identity.unwrap();
    assert_eq!(
        (identity.id.as_str(), identity.name.as_str()),
        ("my-source", "My Source")
    );
}

#[test]
fn building_everything_where_there_is_nothing_to_build_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let member = dir.path().join("kani-example");
    std::fs::create_dir_all(&member).unwrap();
    std::fs::write(member.join("Cargo.toml"), "").unwrap();

    let error = build::run(None, true, false, None, dir.path().to_str(), None, false)
        .unwrap_err()
        .to_string();
    assert!(error.contains("holds no published extensions"), "{error}");
}
