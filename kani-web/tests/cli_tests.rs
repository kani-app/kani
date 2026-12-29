#![allow(clippy::unwrap_used)]

use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn run(args: &[&str]) -> (Output, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_kani-web"))
        .args(args)
        .current_dir(dir.path())
        .env("KANI_DATA_DIR", dir.path())
        .env("KANI_LIBRARY_DIR", dir.path())
        .env("KANI_BIND", "127.0.0.1:0")
        .env(
            "KANI_STATIC_DIR",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../static"),
        )
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > Duration::from_secs(5) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("{args:?} started the server");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let created = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    (child.wait_with_output().unwrap(), created)
}

#[test]
fn help_and_version_print_without_touching_the_data_directory() {
    for (args, expected) in [
        (["--help"], "Usage: kani-web"),
        (["-h"], "Usage: kani-web"),
        (["--version"], env!("CARGO_PKG_VERSION")),
        (["-V"], env!("CARGO_PKG_VERSION")),
    ] {
        let (output, created) = run(&args);
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(output.status.success(), "{args:?}");
        assert!(stdout.contains(expected), "{args:?}: {stdout}");
        assert!(created.is_empty(), "{args:?} created {created:?}");
    }
}

#[test]
fn an_unknown_argument_is_refused_before_anything_starts() {
    let (output, created) = run(&["--prot=9000"]);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr.contains("--prot=9000"), "{stderr}");
    assert!(stderr.contains("--help"), "{stderr}");
    assert!(created.is_empty(), "{created:?}");
}
