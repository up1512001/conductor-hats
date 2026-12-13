//! CI-only experiment: share the stock Electron instance-lock directory, not
//! its native database or credentials. The production builder cannot enable
//! this probe. Both leaders must launch alone and reject the other process.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::{bundle, open_checked, save, shared_layout, MAIN};
use crate::{devapp, sign};

struct Running(Child);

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

fn spawn(app: &Path, home: &Path, label: &str) -> Running {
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

fn database(home: &Path, id: &str) -> PathBuf {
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
    })
    .unwrap();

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

/// A native server must actually hold the stock SQLite file open. Observing the
/// file's existence alone is insufficient when an existing profile is reused.
fn owns_database(app: &Path, db: &Path) -> bool {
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

fn wait_for_database(app: &Path, db: &Path, process: &mut Running) {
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

fn stop_and_wait(app: &Path, db: &Path, process: Running) {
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

fn diagnostics(home: &Path, label: &str) {
    let log = std::fs::read_to_string(home.join(format!("{label}.log"))).unwrap_or_default();
    for line in log.lines().filter(|line| {
        line.contains("[hats-shared]")
            || line.contains("TypeError:")
            || line.contains("ReferenceError:")
            || line.contains("SyntaxError:")
            || line.contains("Error occurred in handler")
            || line.contains("A JavaScript error occurred")
    }) {
        println!("{label}: {}", line.chars().take(300).collect::<String>());
    }
}

fn rejected(leader: &Path, other: &Path, db: &Path, home: &Path, label: &str) {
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
    assert!(owns_database(leader, db), "{label}: leader lost its database");
    println!("Shared native data: {label} refused");
}

fn sql(db: &Path, statement: &str, read_only: bool) -> String {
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

#[test]
#[ignore = "requires the pinned vendor package on a disposable ARM64 macOS CI runner"]
fn shared_native_data_round_trip() {
    assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    assert_eq!(std::env::consts::ARCH, "aarch64");
    let stock = PathBuf::from(std::env::var_os("HATS_LOCK_REFERENCE").unwrap())
        .canonicalize()
        .unwrap();
    let root = PathBuf::from(std::env::var_os("RUNNER_TEMP").unwrap())
        .join(format!("hats-shared-native-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let home = root.join("home");
    std::fs::create_dir_all(home.join("Library/Application Support/com.conductor.app")).unwrap();
    let copy = root.join("Conductor Shared Probe.app");
    bundle::build(&devapp::Options {
        src: stock.clone(),
        dst: copy.clone(),
        id: crate::DEV_ID.into(),
        force: false,
    })
    .unwrap();
    let mut archive = open_checked(&copy).unwrap();
    let main = shared_layout::rewrite(&archive.text(MAIN).unwrap(), &stock).unwrap();
    archive.replace(MAIN, main.as_bytes()).unwrap();
    save(&copy, &archive).unwrap();
    sign::resign_electron_outer(&copy).unwrap();
    let db = database(&home, "com.conductor.app");

    let mut original = spawn(&stock, &home, "original-seed");
    wait_for_database(&stock, &db, &mut original);
    let deadline = Instant::now() + Duration::from_secs(90);
    while sql(
        &db,
        "select count(*) from sqlite_schema where name='workspaces'",
        true,
    ) != "1"
    {
        assert!(Instant::now() < deadline, "stock schema never initialized");
        std::thread::sleep(Duration::from_millis(250));
    }
    stop_and_wait(&stock, &db, original);

    let workspace = home.join("hats-existing-workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let path = workspace.to_string_lossy().replace('\'', "''");
    let id = "a707aa11-0000-4000-8000-000000000001";
    let seed = format!(
        "insert into workspaces(local_id, directory_name, workspace_name, workspace_path, state) \
         values('{id}', 'hats-existing-workspace', 'Existing workspace', '{path}', 'archived')"
    );
    sql(&db, &seed, false);
    let count = format!(
        "select count(*) from workspaces where local_id='{id}' and workspace_path='{path}'"
    );
    assert_eq!(sql(&db, &count, true), "1");

    let mut original = spawn(&stock, &home, "original-first");
    wait_for_database(&stock, &db, &mut original);
    rejected(&stock, &copy, &db, &home, "copy-rejected");
    stop_and_wait(&stock, &db, original);

    println!("Shared native data: starting shared-first");
    let mut shared = spawn(&copy, &home, "shared-first");
    wait_for_database(&copy, &db, &mut shared);
    diagnostics(&home, "shared-first");
    assert_eq!(sql(&db, &count, true), "1");
    assert!(!database(&home, super::identity::COPY_ID).exists());
    rejected(&copy, &stock, &db, &home, "original-rejected");
    stop_and_wait(&copy, &db, shared);

    let mut original = spawn(&stock, &home, "original-return");
    wait_for_database(&stock, &db, &mut original);
    assert_eq!(sql(&db, &count, true), "1");
    stop_and_wait(&stock, &db, original);
    assert_eq!(sql(&db, "pragma quick_check", true), "ok");
    println!("Shared native data probe: existing workspace preserved, both launch orders exclusive, stock reopened its database");
}
