//! CI-only experiment: share the stock Electron instance-lock directory, not
//! its native database or credentials. The production builder cannot enable
//! this probe. Both leaders must launch alone and reject the other process.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::{bundle, open_checked, save, MAIN};
use crate::{devapp, sign};

pub(super) struct Running(pub(super) Child);

impl Drop for Running {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = Command::new("kill")
                .args(["-TERM", &self.0.id().to_string()])
                .status();
            for _ in 0..100 {
                if self.0.try_wait().ok().flatten().is_some() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

pub(super) fn spawn(app: &Path, home: &Path, label: &str) -> Running {
    let executable = devapp::plist_get(&app.join("Contents/Info.plist"), "CFBundleExecutable")
        .expect("vendor executable");
    let log = std::fs::File::create(home.join(format!("{label}.log"))).unwrap();
    let stderr = log.try_clone().unwrap();
    Running(
        Command::new(app.join("Contents/MacOS").join(executable))
            .env_clear()
            .env("HOME", home)
            .env("USER", std::env::var("USER").unwrap())
            .env("LOGNAME", std::env::var("USER").unwrap())
            .env("PATH", "/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin")
            .env("SHELL", "/bin/bash")
            .env("TMPDIR", home)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(stderr))
            .spawn()
            .expect("launch vendor app"),
    )
}

pub(super) fn database(home: &Path, id: &str) -> PathBuf {
    home.join("Library/Application Support")
        .join(id)
        .join("conductor.db")
}

fn exercise(leader: &Path, leader_id: &str, other: &Path, other_id: &str, home: &Path) {
    std::fs::create_dir_all(home.join("Library/Application Support/com.conductor.app")).unwrap();
    let mut first = spawn(leader, home, "leader");
    let deadline = Instant::now() + Duration::from_secs(90);
    while !database(home, leader_id).is_file() {
        assert!(
            first.0.try_wait().unwrap().is_none(),
            "leader {leader_id} exited early; see {}",
            home.display()
        );
        assert!(
            Instant::now() < deadline,
            "leader {leader_id} did not initialize its database; see {}",
            home.display()
        );
        std::thread::sleep(Duration::from_millis(250));
    }
    let mut second = spawn(other, home, "challenger");
    let deadline = Instant::now() + Duration::from_secs(25);
    let status = loop {
        assert!(
            !database(home, other_id).exists(),
            "challenger {other_id} started a native database"
        );
        if let Some(status) = second.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "challenger {other_id} did not exit; see {}",
            home.display()
        );
        std::thread::sleep(Duration::from_millis(250));
    };
    assert!(
        status.success(),
        "challenger {other_id} crashed rather than exiting normally: {status}"
    );
    assert!(
        first.0.try_wait().unwrap().is_none(),
        "the leader exited when challenged"
    );
    assert!(!database(home, other_id).exists());
    println!("Instance-lock probe: {leader_id} rejected {other_id} before native database initialization");
}

/// Refuse a linked database in a real isolated bundle before native startup.
fn reject_linked_database(app: &Path, root: &Path) {
    for hard in [false, true] {
        let home = root.join(if hard { "hardlink" } else { "symlink" });
        let stock = database(&home, "com.conductor.app");
        let copy = database(&home, super::identity::COPY_ID);
        std::fs::create_dir_all(stock.parent().unwrap()).unwrap();
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        let sentinel = b"unmodified stock database sentinel";
        std::fs::write(&stock, sentinel).unwrap();
        if hard {
            std::fs::hard_link(&stock, &copy).unwrap();
        } else {
            std::os::unix::fs::symlink(&stock, &copy).unwrap();
        }
        let mut child = spawn(app, &home, "unsafe-copy");
        let deadline = Instant::now() + Duration::from_secs(30);
        let status = loop {
            if let Some(status) = child.0.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline, "linked copy failed to exit");
            std::thread::sleep(Duration::from_millis(250));
        };
        let log = std::fs::read_to_string(home.join("unsafe-copy.log")).unwrap();
        assert!(!status.success());
        assert!(log.contains("[hats-copy] unsafe-data-path"));
        assert_eq!(std::fs::read(&stock).unwrap(), sentinel);
        assert!(!stock.with_extension("db-wal").exists());
    }
    println!("Isolated Electron rejected linked databases before native startup");
}

#[test]
#[ignore = "requires a disposable GitHub-hosted ARM64 macOS runner and official signed package"]
fn stock_and_copy_contend_for_the_same_lock() {
    assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    assert_eq!(std::env::consts::ARCH, "aarch64");
    let stock = PathBuf::from(std::env::var_os("HATS_LOCK_REFERENCE").expect("reference app"));
    let root = PathBuf::from(std::env::var_os("RUNNER_TEMP").expect("runner temp"))
        .join(format!("hats-lock-probe-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let probe = root.join("Conductor Lock Probe.app");
    bundle::build(&devapp::Options {
        src: stock.clone(),
        dst: probe.clone(),
        id: crate::DEV_ID.into(),
        force: false,
        mode: super::DataMode::Isolated,
    })
    .unwrap();

    reject_linked_database(&probe, &root);

    let mut archive = open_checked(&probe).unwrap();
    let main = archive.text(MAIN).unwrap();
    let anchor = r#".setPath("userData", paths.appData)"#;
    assert_eq!(
        main.matches(anchor).count(),
        1,
        "unknown vendor userData layout"
    );
    let replacement = r#".setPath("userData", require("node:path").join(require("node:path").dirname(paths.appData), "com.conductor.app"))"#;
    archive
        .replace(MAIN, main.replacen(anchor, replacement, 1).as_bytes())
        .unwrap();
    save(&probe, &archive).unwrap();
    sign::resign_electron_outer(&probe).unwrap();

    exercise(
        &stock,
        "com.conductor.app",
        &probe,
        super::identity::COPY_ID,
        &root.join("stock-first"),
    );
    exercise(
        &probe,
        super::identity::COPY_ID,
        &stock,
        "com.conductor.app",
        &root.join("copy-first"),
    );
}
