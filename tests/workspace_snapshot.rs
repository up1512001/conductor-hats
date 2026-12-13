//! Offline metadata inventory must not copy credentials or replace a file.

#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

mod common;

use common::Sandbox;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

fn database(s: &Sandbox) -> PathBuf {
    let db = s.path("Library/Application Support/com.conductor.app/conductor.db");
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    let sql = "
        create table projects (id text, display_name text, kind text,
            storage_name text, display_order integer, organization_id text);
        create table repos (id text, name text, display_name text, root_path text,
            default_branch text, remote_url text, conductor_config text, organization_id text);
        create table project_repositories (project_id text, repository_id text, position integer);
        create table workspaces (local_id text, project_id text, directory_name text,
            workspace_name text, workspace_path text, state text, branch text,
            intended_target_branch text, id text, creator_user_id text,
            hosting_server_url text, organization_id text);
        create table workspace_checkouts (workspace_id text, repository_id text,
            path text, position integer, branch text, upstream_remote_url text);
        create table secrets (token text);
        insert into secrets values ('secret-test-token');
        insert into projects values ('p','Project','local','project',0,null);
        insert into repos values ('r','Repo','Repo','/tmp/repo','main',
            'secret-remote-url','secret-config-blob',null);
        insert into project_repositories values ('p','r',0);
        insert into workspaces values ('w','p','workspace','Workspace','/tmp/ws',
            'active','feature','main','private-cloud-id','private-user',null,null);
        insert into workspaces values ('remote','p','remote','Remote','/tmp/remote',
            'active','feature','main',null,null,'secret-host',null);
        insert into workspaces values ('org','p','org','Org','/tmp/org',
            'active','feature','main',null,null,null,'private-org');
        insert into workspace_checkouts values ('w','r','/tmp/ws/repo',0,'feature','secret-upstream');
    ";
    assert!(Command::new("sqlite3")
        .arg(&db)
        .arg(sql)
        .status()
        .unwrap()
        .success());
    db
}

#[test]
fn snapshot_is_private_read_only_and_never_overwrites() {
    let s = Sandbox::new();
    let db = database(&s);
    let original = std::fs::read(&db).unwrap();
    let out = s.path(".conductor-hats-snapshots/before.json");
    s.hats(&["workspace-snapshot", "before"]).ok();
    let raw = std::fs::read_to_string(&out).unwrap();
    let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(value["projects"][0]["name"], "Project");
    assert_eq!(value["repositories"][0]["root_path"], "/tmp/repo");
    assert_eq!(value["workspaces"][0]["local_id"], "w");
    assert_eq!(value["workspaces"].as_array().unwrap().len(), 1);
    assert_eq!(value["checkouts"][0]["path"], "/tmp/ws/repo");
    for secret in ["secret-", "private-org", "private-cloud-id", "private-user"] {
        assert!(!raw.contains(secret));
    }
    assert_eq!(std::fs::read(&db).unwrap(), original);
    assert_eq!(
        std::fs::metadata(&out).unwrap().permissions().mode() & 0o777,
        0o600
    );
    s.hats(&["workspace-snapshot", "before"]).failed();
    assert_eq!(std::fs::read_to_string(&out).unwrap(), raw);
    s.hats(&["workspace-snapshot", "../outside"]).failed();
    assert!(!s.exists("outside.json"));
}

#[test]
fn refuses_running_or_linked_source_and_linked_output() {
    let s = Sandbox::new();
    let db = database(&s);
    let held = std::fs::File::open(&db).unwrap();
    s.hats(&["workspace-snapshot", "busy"])
        .failed()
        .says("quit Conductor");
    drop(held);
    assert!(!s.exists(".conductor-hats-snapshots/busy.json"));

    let dir = s.path(".conductor-hats-snapshots");
    std::os::unix::fs::symlink(db.parent().unwrap(), &dir).unwrap();
    s.hats(&["workspace-snapshot", "linked"]).failed();
    assert!(!db.parent().unwrap().join("linked.json").exists());
    std::fs::remove_file(dir).unwrap();

    let moved = db.with_extension("original");
    std::fs::rename(&db, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &db).unwrap();
    s.hats(&["workspace-snapshot", "linked-source"]).failed();
    assert!(!s.exists(".conductor-hats-snapshots/linked-source.json"));
}
