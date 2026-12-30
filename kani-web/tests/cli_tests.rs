use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn run(args: &[&str]) -> (Output, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let output = run_in(dir.path(), args);
    let created = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    (output, created)
}

fn run_in(dir: &std::path::Path, args: &[&str]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kani-web"))
        .args(args)
        .current_dir(dir)
        .env("KANI_DATA_DIR", dir)
        .env("KANI_LIBRARY_DIR", dir)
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
    child.wait_with_output().unwrap()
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

#[tokio::test]
async fn two_factor_can_be_reset_from_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let service = kani_app::service::AppService::new(dir.path())
        .await
        .unwrap();
    let id = sqlx::query("INSERT INTO users (username, email, password_hash, change_id) VALUES ('sam', 's@test.local', 'x', x'00')")
        .execute(&service.db)
        .await
        .unwrap()
        .last_insert_rowid();
    let id = kani_app::ids::UserId(id);
    service.begin_totp_setup(id, "sam").await.unwrap();
    let code = service.current_totp_code(id).await.unwrap();
    service.verify_totp_setup(id, &code).await.unwrap();

    let wrong_user = run_in(dir.path(), &["--reset-two-factor", "nobody"]);
    assert_eq!(wrong_user.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&wrong_user.stderr).contains("nobody"));
    assert!(service.is_totp_enabled(id).await.unwrap());

    let reset = run_in(dir.path(), &["--reset-two-factor", "sam"]);
    assert!(reset.status.success(), "{reset:?}");
    assert!(!service.is_totp_enabled(id).await.unwrap());
    let codes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_backup_codes")
        .fetch_one(&service.db)
        .await
        .unwrap();
    assert_eq!(codes, 0);
}

#[test]
fn resetting_two_factor_without_a_database_creates_nothing() {
    let (output, created) = run(&["--reset-two-factor", "sam"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("KANI_DATA_DIR"));
    assert!(created.is_empty(), "{created:?}");
}
