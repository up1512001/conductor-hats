//! Exercise the public shared-mode commands with a real disposable vendor database.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::lock_probe::{database, spawn};
use crate::sign;

#[path = "shared_probe_support.rs"]
mod support;
use support::*;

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

    let src = stock.to_str().unwrap();
    let app = copy.to_str().unwrap();
    ok(&home, &["install"]);
    for agent in ["claude", "codex"] {
        std::fs::create_dir_all(
            home.join(".conductor-accounts")
                .join(agent)
                .join("smoke-profile"),
        )
        .unwrap();
    }
    ok(&home, &["dev-app", "--shared", "--src", src, "--app", app]);
    ok(&home, &["patch", "--app", app]);
    assert!(ok(&home, &["verify", "--app", app]).contains("data mode: shared"));
    let native = Path::new("Contents/Resources/conductor-native-server");
    let original_native = stock.join(native);
    let copied_native = copy.join(native);
    sign::verify(&original_native).unwrap();
    sign::verify(&copied_native).unwrap();
    assert_eq!(
        super::archive::sha256(&std::fs::read(&original_native).unwrap()).unwrap(),
        super::archive::sha256(&std::fs::read(&copied_native).unwrap()).unwrap()
    );
    println!("Shared CLI retains the original signed native executable");

    ok(&home, &["revert", "--app", app]);
    assert!(!hats(
        &home,
        &[
            "repatch",
            "--isolated",
            "--keep-app",
            "--no-launch",
            "--src",
            src,
            "--app",
            app
        ]
    )
    .status
    .success());
    ok(
        &home,
        &[
            "repatch",
            "--keep-app",
            "--no-launch",
            "--src",
            src,
            "--app",
            app,
        ],
    );
    assert!(ok(&home, &["verify", "--app", app]).contains("data mode: shared"));
    ok(
        &home,
        &["repatch", "--no-launch", "--src", src, "--app", app],
    );
    assert!(ok(&home, &["verify", "--app", app]).contains("data mode: shared"));

    let held = std::fs::File::open(&db).unwrap();
    expect_refusal(&copy, &db, &home, "orphan-db", "stock-database-still-open");
    drop(held);
    let parked = stock.with_file_name("Conductor reference parked.app");
    std::fs::rename(&stock, &parked).unwrap();
    let result = std::panic::catch_unwind(|| {
        expect_refusal(&copy, &db, &home, "missing-stock", "preflight-failed");
    });
    std::fs::rename(&parked, &stock).unwrap();
    result.unwrap();

    let marker = home.join("shared-renderer.ok");
    let script = home.join("shared-renderer.js");
    let generated = Command::new("node")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tools/electron-smoke.mjs"))
        .arg(&marker)
        .arg("shared")
        .output()
        .unwrap();
    assert!(generated.status.success());
    std::fs::write(&script, generated.stdout).unwrap();
    ok(
        &home,
        &[
            "patch",
            "--app",
            app,
            "--with-panel",
            "--prepend",
            "--script",
            script.to_str().unwrap(),
        ],
    );
    assert!(ok(&home, &["verify", "--app", app]).contains("data mode: shared"));

    let mut original = spawn(&stock, &home, "original-first");
    wait_for_database(&stock, &db, &mut original);
    let asar = copy.join("Contents/Resources/app.asar");
    let before = super::archive::sha256(&std::fs::read(&asar).unwrap()).unwrap();
    assert!(!hats(
        &home,
        &["dev-app", "--shared", "--force", "--src", src, "--app", app]
    )
    .status
    .success());
    assert_eq!(
        super::archive::sha256(&std::fs::read(&asar).unwrap()).unwrap(),
        before
    );
    rejected(&stock, &copy, &db, &home, "copy-rejected");
    stop_and_wait(&stock, &db, original);

    println!("Shared native data: starting shared-first");
    let mut shared = spawn(&copy, &home, "shared-first");
    wait_for_database(&copy, &db, &mut shared);
    diagnostics(&home, "shared-first");
    wait_for_smoke(&marker, &mut shared, &home);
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
    let stock_db_hash = super::archive::sha256(&std::fs::read(&db).unwrap()).unwrap();
    ok(
        &home,
        &[
            "repatch",
            "--isolated",
            "--no-launch",
            "--src",
            src,
            "--app",
            app,
        ],
    );
    assert!(ok(&home, &["verify", "--app", app]).contains("data mode: isolated"));
    assert_eq!(
        super::archive::sha256(&std::fs::read(&db).unwrap()).unwrap(),
        stock_db_hash
    );
    sign::verify(&stock).unwrap();
    println!("Offline metadata snapshot read the actual vendor-created database");
    println!("Public shared CLI, signed native backend, renderer and mode switching passed");
    println!("Shared native data probe: existing workspace preserved, both launch orders exclusive, stock reopened its database");
}
