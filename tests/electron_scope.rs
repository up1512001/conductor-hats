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
    let out = Command::new("sqlite3").arg(&db).arg(sql).output().unwrap();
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

#[test]
fn stock_scope_and_isolated_scope_never_share_session_pins_or_pending_choices() {
    let s = Sandbox::new();
    let prod = database(&s, "com.conductor.app", "production");
    let dev = database(&s, "com.conductor.app.hats", "development");
    let stock = [("CONDUCTOR_APP_IDENTIFIER", "com.conductor.app")];
    let isolated = [("CONDUCTOR_APP_IDENTIFIER", "com.conductor.app.hats")];

    s.hats_env(&["workspaces"], &stock)
        .ok()
        .says("production")
        .silent_about("development");
    let conflict = [stock[0], ("CONDUCTOR_DB", dev.to_str().unwrap())];
    s.hats_env(&["workspaces"], &conflict)
        .ok()
        .silent_about("production")
        .silent_about("development");

    s.profile("claude", "personal");
    s.profile("claude", "work");
    s.hats_env(&["next", "personal", "claude"], &stock).ok();
    s.hats_env(&["next", "work", "claude"], &isolated).ok();
    assert!(s.read("accounts/next-claude").starts_with("personal\n"));
    assert!(s
        .read("accounts/next-electron-claude")
        .starts_with("work\n"));

    s.hats_env(&["pin", "personal", "claude", "same-chat"], &stock)
        .ok();
    s.hats_env(&["pin", "work", "claude", "same-chat"], &isolated)
        .ok();
    assert_eq!(
        s.read("accounts/sessions/claude/same-chat").trim(),
        "personal"
    );
    assert_eq!(
        s.read("accounts/sessions-electron/claude/same-chat").trim(),
        "work"
    );
    s.hats_env(&["sessions"], &[("CONDUCTOR_DB", dev.to_str().unwrap())])
        .ok()
        .says("work")
        .silent_about("personal");
    s.hats_env(&["sessions"], &[("CONDUCTOR_DB", prod.to_str().unwrap())])
        .ok()
        .says("personal")
        .silent_about("work");
}

#[test]
fn isolated_database_aliases_never_resolve_stock_workspaces() {
    let s = Sandbox::new();
    let prod = database(&s, "com.conductor.app", "production");
    let dev = database(&s, "com.conductor.app.hats", "development");
    let selected = [("CONDUCTOR_APP_IDENTIFIER", "com.conductor.app.hats")];
    std::fs::remove_file(&dev).unwrap();
    std::os::unix::fs::symlink(&prod, &dev).unwrap();
    s.hats_env(&["workspaces"], &selected)
        .ok()
        .silent_about("production");
    std::fs::remove_file(&dev).unwrap();
    std::fs::hard_link(&prod, &dev).unwrap();
    s.hats_env(&["workspaces"], &selected)
        .ok()
        .silent_about("production");
    std::fs::remove_file(&dev).unwrap();
    database(&s, "com.conductor.app.hats", "development");
    let journal = dev.with_extension("db-wal");
    std::os::unix::fs::symlink(&prod, &journal).unwrap();
    assert!(
        s.hats_env(&["workspaces"], &selected)
            .ok()
            .stdout
            .is_empty()
    );
    std::fs::remove_file(&journal).unwrap();
    s.hats_env(&["workspaces"], &selected)
        .ok()
        .says("development");
}
