//! Electron panel and agent commands must not read another copy's database.

mod common;

use common::Sandbox;
use std::path::PathBuf;
use std::process::Command;

fn database(s: &Sandbox, bundle: &str, workspace: &str) -> PathBuf {
    let dir = s.path("Library/Application Support").join(bundle);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("conductor.db");
    let sql = format!(
        "create table workspaces (id text, workspace_path text, state text); \
         insert into workspaces values ('same-id', '/tmp/{workspace}', 'ready');"
    );
    let out = Command::new("sqlite3")
        .arg(&db)
        .arg(sql)
        .output()
        .unwrap();
    assert!(out.status.success());
    db
}

#[test]
fn native_electron_commands_resolve_only_the_copy_even_with_duplicate_ids() {
    let s = Sandbox::new();
    let prod = database(&s, "com.conductor.app", "production");
    database(&s, "com.conductor.app.hats", "development");
    let selected = [("CONDUCTOR_APP_IDENTIFIER", "com.conductor.app.hats")];
    s.hats_env(&["workspaces"], &selected)
        .ok()
        .says("development")
        .silent_about("production");
    assert_eq!(
        s.hats_env(&["resolve", "same-id"], &selected)
            .ok()
            .stdout
            .trim(),
        "/tmp/development"
    );
    let conflicting = [selected[0], ("CONDUCTOR_DB", prod.to_str().unwrap())];
    s.hats_env(&["workspaces"], &conflicting)
        .ok()
        .silent_about("production")
        .silent_about("development");
}

#[test]
fn electron_queue_cannot_adopt_another_copys_pairing() {
    let s = Sandbox::new();
    let prod = database(&s, "com.conductor.app", "production");
    let dev = database(&s, "com.conductor.app.hats", "development");
    let db = dev.to_string_lossy();
    let selected = [
        ("CONDUCTOR_APP_IDENTIFIER", "com.conductor.app.hats"),
        ("CONDUCTOR_DB", db.as_ref()),
    ];
    let pair = s.accounts().join("serve-source");
    std::fs::write(&pair, prod.to_string_lossy().as_bytes()).unwrap();
    s.hats_env(&["remote", "next", "same-id"], &selected)
        .failed()
        .says("not paired with this Electron copy");
    std::fs::write(&pair, dev.to_string_lossy().as_bytes()).unwrap();
    assert_eq!(
        s.hats_env(&["remote", "next", "same-id"], &selected)
            .ok()
            .stdout
            .trim(),
        "null"
    );
}
