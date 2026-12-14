//! Helpers for testing shared-mode lifecycle on a disposable macOS runner.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use super::super::lock_probe::{spawn, Running};

/// A native server must actually hold the stock SQLite file open. Observing the
/// file's existence alone is insufficient when an existing profile is reused.
pub(super) fn owns_database(app: &Path, db: &Path) -> bool {
    let Ok(out) = Command::new("/usr/sbin/lsof").arg("-t").arg(db).output() else {
        return false;
    };
    let root = app.canonicalize().unwrap();
    String::from_utf8_lossy(&out.stdout).lines().any(|pid| {
        if pid.parse::<u32>().is_err() {
            return false;
        }
        Command::new("ps")
            .args(["-p", pid, "-o", "comm="])
            .output()
            .is_ok_and(|process| {
                process.status.success()
                    && Path::new(String::from_utf8_lossy(&process.stdout).trim())
                        .starts_with(root.join("Contents"))
            })
    })
}

pub(super) fn wait_for_database(app: &Path, db: &Path, process: &mut Running) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while !owns_database(app, db) {
        assert!(
            process.0.try_wait().unwrap().is_none(),
            "leader exited before opening stock data"
        );
        assert!(Instant::now() < deadline, "leader never opened stock data");
        std::thread::sleep(Duration::from_millis(250));
    }
}

pub(super) fn stop_and_wait(app: &Path, db: &Path, process: Running) {
    drop(process);
    let deadline = Instant::now() + Duration::from_secs(30);
    while owns_database(app, db) {
        assert!(
            Instant::now() < deadline,
            "native server retained the database after quit"
        );
        std::thread::sleep(Duration::from_millis(250));
    }
}

pub(super) fn diagnostics(home: &Path, label: &str) {
    let log = std::fs::read_to_string(home.join(format!("{label}.log"))).unwrap_or_default();
    for line in log.lines().filter(|line| {
        line.contains("[hats-shared]")
            || line.contains("TypeError:")
            || line.contains("ReferenceError:")
            || line.contains("SyntaxError:")
            || line.contains("Error occurred in handler")
            || line.contains("A JavaScript error occurred")
    }) {
        println!("{label}: {}", line.chars().take(1500).collect::<String>());
    }
}

pub(super) fn rejected(leader: &Path, other: &Path, db: &Path, home: &Path, label: &str) {
    println!("Shared native data: starting {label}");
    let mut challenger = spawn(other, home, label);
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        assert!(
            !owns_database(other, db),
            "second native server opened the stock database"
        );
        if let Some(status) = challenger.0.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            diagnostics(home, label);
            panic!("{label}: challenger failed to quit");
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    diagnostics(home, label);
    assert!(status.success(), "{label}: challenger crashed: {status}");
    if label == "copy-rejected" {
        let log = std::fs::read_to_string(home.join(format!("{label}.log"))).unwrap();
        assert!(
            log.contains("[hats-shared] lock-rejected"),
            "candidate exited without proving it was refused by the shared lock"
        );
    }
    assert!(
        owns_database(leader, db),
        "{label}: leader lost its database"
    );
    println!("Shared native data: {label} refused");
}

pub(super) fn sql(db: &Path, statement: &str, read_only: bool) -> String {
    let mut command = Command::new("/usr/bin/sqlite3");
    if read_only {
        command.arg("-readonly");
    }
    let result = command.arg(db).arg(statement).output().unwrap();
    assert!(
        result.status.success(),
        "disposable database query failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap().trim().to_string()
}

pub(super) fn hats(home: &Path, args: &[&str]) -> Output {
    let binary = PathBuf::from(std::env::var_os("HATS_TEST_BINARY").expect("release test binary"));
    let output = Command::new(binary)
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("USER", std::env::var("USER").unwrap())
        .env("LOGNAME", std::env::var("USER").unwrap())
        .env("PATH", "/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin")
        .env("SHELL", "/bin/bash")
        .env("TMPDIR", home)
        .env("CONDUCTOR_ACCOUNTS_ROOT", home.join(".conductor-accounts"))
        .output()
        .expect("run release hats CLI");
    println!(
        "hats {}: {} {}",
        args[0],
        String::from_utf8_lossy(&output.stdout).trim(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    output
}

pub(super) fn ok(home: &Path, args: &[&str]) -> String {
    let output = hats(home, args);
    assert!(output.status.success(), "hats {} failed", args[0]);
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub(super) fn expect_refusal(app: &Path, db: &Path, home: &Path, label: &str, reason: &str) {
    let mut child = spawn(app, home, label);
    let deadline = Instant::now() + Duration::from_secs(40);
    loop {
        assert!(!owns_database(app, db), "{label}: native database opened");
        if let Some(status) = child.0.try_wait().unwrap() {
            assert!(!status.success(), "{label}: unsafe launch succeeded");
            break;
        }
        assert!(Instant::now() < deadline, "{label}: app failed to refuse");
        std::thread::sleep(Duration::from_millis(250));
    }
    diagnostics(home, label);
    let log = std::fs::read_to_string(home.join(format!("{label}.log"))).unwrap();
    assert!(log.contains(reason), "{label}: expected {reason}");
}

pub(super) fn wait_for_smoke(marker: &Path, process: &mut Running, home: &Path) {
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        let stage = std::fs::read_to_string(marker).unwrap_or_default();
        if stage.trim() == "hats-electron-smoke-ok" {
            return;
        }
        if process.0.try_wait().unwrap().is_some() || Instant::now() >= deadline {
            diagnostics(home, "shared-first");
            panic!("shared renderer probe did not complete; last stage: {stage}");
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}
