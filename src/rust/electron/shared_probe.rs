//! CI-only populated-database round trip on the pinned vendor release.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::lock_probe::{database, spawn, Running};
use super::{bundle, open_checked, save, shared_layout, MAIN};
use crate::{devapp, sign};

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
        println!("{label}: {}", line.chars().take(1500).collect::<String>());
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
        mode: super::DataMode::Isolated,
    })
    .unwrap();
    let mut archive = open_checked(&copy).unwrap();
    let main = shared_layout::rewrite(&archive.text(MAIN).unwrap(), &stock).unwrap();
    archive.replace(MAIN, main.as_bytes()).unwrap();
    save(&copy, &archive).unwrap();
    let native = Path::new("Contents/Resources/conductor-native-server");
    let original_native = stock.join(native);
    let copied_native = copy.join(native);
    std::fs::copy(&original_native, &copied_native).unwrap();
    sign::verify(&original_native).unwrap();
    sign::verify(&copied_native).unwrap();
    assert_eq!(
        super::archive::sha256(&std::fs::read(&original_native).unwrap()).unwrap(),
        super::archive::sha256(&std::fs::read(&copied_native).unwrap()).unwrap()
    );
    sign::resign_electron_outer(&copy).unwrap();
    sign::verify(&copied_native).unwrap();
    println!("Shared candidate retains the original signed native executable");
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
    let manifest = crate::workspace_snapshot::read_metadata(&db).unwrap();
    assert_eq!(manifest["format"], "hats-workspace-metadata-v1");
    assert!(manifest["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["local_id"] == id && row["name"] == "Existing workspace"));
    sign::verify(&stock).unwrap();
    println!("Offline metadata snapshot read the actual vendor-created database");
    println!("Shared native data probe: existing workspace preserved, both launch orders exclusive, stock reopened its database");
}
