//! Multi-tab workspace selection must not confuse providers or session IDs.

mod common;

use common::Sandbox;
use std::path::PathBuf;

fn fixture(s: &Sandbox, db: &std::path::Path) -> String {
    let ws = s.workspace("ws-a");
    let escaped = ws.replace('\'', "''");
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    let sql = format!(
        "create table workspaces(local_id text primary key,id text,project_id text, \
         workspace_path text,state text,active_session_id text); \
         create table sessions(id text primary key,workspace_id text, \
         claude_session_id text,agent_type text,is_hidden integer,closed_at text,status text); \
         insert into workspaces values('local-ws','cloud-ws','project','{escaped}', \
         'active','codex-tab'); \
         insert into sessions values('claude-tab','local-ws','claude-router-id','claude',0,null,'idle'); \
         insert into sessions values('codex-tab','cloud-ws',null,'codex',0,null,'idle'); \
         insert into sessions values('hidden-tab','local-ws',null,'claude',1,null,'idle'); \
         insert into sessions values('closed-tab','local-ws',null,'claude',0,'closed','idle');"
    );
    assert!(std::process::Command::new("sqlite3")
        .arg(db)
        .arg(sql)
        .status()
        .unwrap()
        .success());
    ws
}

fn sql(db: &std::path::Path, statement: &str) {
    assert!(std::process::Command::new("sqlite3")
        .arg(db)
        .arg(statement)
        .status()
        .unwrap()
        .success());
}

#[test]
fn requested_claude_tab_resolves_even_when_workspace_pointer_names_codex() {
    let s = Sandbox::new();
    let db = s.path("tabs.db");
    let ws = fixture(&s, &db);
    s.profile("claude", "work2");
    s.profile("codex", "work2");
    let env = [
        ("CONDUCTOR_DB", db.to_str().unwrap()),
        ("CONDUCTOR_WORKSPACE_PATH", &ws),
    ];
    assert_eq!(
        s.hats_env(&["session", &ws, "claude"], &env)
            .ok()
            .stdout
            .trim(),
        "claude-router-id"
    );
    assert_eq!(
        s.hats_env(&["session", &ws, "codex"], &env)
            .ok()
            .stdout
            .trim(),
        "codex-tab"
    );
    s.hats_env(&["pin", "work2"], &env).ok();
    assert_eq!(
        s.read("accounts/sessions/claude/claude-router-id").trim(),
        "work2"
    );
    assert!(!s.exists("accounts/sessions/codex/codex-tab"));
}

#[test]
fn two_claude_tabs_require_a_named_tab_and_resolve_its_router_alias() {
    let s = Sandbox::new();
    let db = s.path("tabs.db");
    let ws = fixture(&s, &db);
    sql(
        &db,
        "insert into sessions values('second-tab','cloud-ws',null,'claude',0,null,'idle')",
    );
    s.profile("claude", "work2");
    let env = [
        ("CONDUCTOR_DB", db.to_str().unwrap()),
        ("CONDUCTOR_WORKSPACE_PATH", &ws),
    ];
    s.hats_env(&["pin", "work2", "claude"], &env)
        .failed()
        .says("shared terminal cannot choose safely");
    assert!(!s.exists("accounts/sessions/claude/claude-router-id"));
    assert!(!s.exists("accounts/sessions/claude/second-tab"));
    s.hats_env(&["pin", "work2", "claude", "claude-tab"], &env)
        .ok();
    assert_eq!(
        s.read("accounts/sessions/claude/claude-router-id").trim(),
        "work2"
    );
    assert!(!s.exists("accounts/sessions/claude/claude-tab"));
    s.hats_env(&["pin", "work2", "claude", "codex-tab"], &env)
        .failed()
        .says("belongs to codex");
    let json = s.hats_env(&["json", &ws, "claude-tab"], &env).ok().json();
    assert_eq!(json["providers"][0]["session"], "claude-router-id");
    assert_eq!(json["providers"][1]["session"], "");
    let routed = s.route_env("claude", "ws-a", &["--session-id=claude-tab"], &env);
    assert!(routed.ends_with("/claude/work2"));
    assert_eq!(
        s.read("accounts/sessions/claude/started/claude-router-id")
            .trim(),
        "work2"
    );
    s.hats_env(&["unpin", "claude", "claude-tab"], &env).ok();
    assert!(!s.exists("accounts/sessions/claude/claude-router-id"));
}

#[test]
fn nested_checkout_and_symlink_spelling_do_not_hide_the_chat() {
    let s = Sandbox::new();
    let db = s.path("tabs.db");
    let ws = fixture(&s, &db);
    let nested = PathBuf::from(&ws).join("src");
    std::fs::create_dir(&nested).unwrap();
    let alias = s.path("workspace-link");
    std::os::unix::fs::symlink(&ws, &alias).unwrap();
    let env = [("CONDUCTOR_DB", db.to_str().unwrap())];
    for path in [nested, alias] {
        assert_eq!(
            s.hats_env(&["session", path.to_str().unwrap(), "claude"], &env)
                .ok()
                .stdout
                .trim(),
            "claude-router-id"
        );
    }
}

#[test]
fn claude_transcripts_are_never_reported_as_codex_sessions() {
    let s = Sandbox::new();
    let ws = s.workspace("ws-a");
    s.transcript("ws-a", "claude-transcript");
    s.hats(&["session", &ws, "claude"])
        .ok()
        .says("claude-transcript");
    s.hats(&["session", &ws, "codex"])
        .ok()
        .says("no chat")
        .silent_about("claude-transcript");
}

#[test]
fn same_workspace_in_two_copies_needs_a_scope_and_keeps_pins_separate() {
    let s = Sandbox::new();
    let stock = s.path("Library/Application Support/com.conductor.app/conductor.db");
    let copy = s.path("Library/Application Support/com.conductor.app.hats/conductor.db");
    let ws = fixture(&s, &stock);
    fixture(&s, &copy);
    s.profile("claude", "work2");
    let env = [("CONDUCTOR_WORKSPACE_PATH", ws.as_str())];
    s.hats_env(&["pin", "work2", "claude"], &env)
        .failed()
        .says("workspace owners");
    s.hats_env(&["pin", "work2", "claude", "claude-tab"], &env)
        .failed()
        .says("ambiguous");
    let data = copy.parent().unwrap().to_str().unwrap();
    let env = [env[0], ("CONDUCTOR_APP_DATA_DIR", data)];
    s.hats_env(&["pin", "work2", "claude"], &env).ok();
    assert_eq!(
        s.read("accounts/sessions-electron/claude/claude-router-id")
            .trim(),
        "work2"
    );
    assert!(!s.exists("accounts/sessions/claude/claude-router-id"));
}

#[test]
fn checkout_ownership_resolves_a_workspace_without_a_root_path() {
    let s = Sandbox::new();
    let db = s.path("tabs.db");
    let ws = fixture(&s, &db);
    let statement = format!(
        "update workspaces set workspace_path=null; \
         alter table workspaces add column directory_name text default 'ws-a'; \
         alter table sessions add column unread_count integer default 0; \
         alter table sessions add column title text default 'Test chat'; \
         alter table sessions add column context_used_percent real default 0; \
         alter table sessions add column updated_at text default '2026-12-14'; \
         create table workspace_checkouts(workspace_id text,path text); \
         insert into workspace_checkouts values('cloud-ws','{}')",
        ws.replace('\'', "''")
    );
    sql(&db, &statement);
    let env = [("CONDUCTOR_DB", db.to_str().unwrap())];
    assert_eq!(
        s.hats_env(&["session", &ws, "claude"], &env)
            .ok()
            .stdout
            .trim(),
        "claude-router-id"
    );
    assert_eq!(
        s.hats_env(&["resolve", "local-ws"], &env)
            .ok()
            .stdout
            .trim(),
        ws
    );
    s.hats_env(&["workspaces"], &env).ok().says("ws-a");
    let listed = s.hats_env(&["chats", "--json"], &env).ok().json();
    assert!(listed
        .as_array()
        .unwrap()
        .iter()
        .any(|chat| { chat["session"] == "claude-tab" && chat["path"] == ws.as_str() }));
    sql(
        &db,
        "insert into workspace_checkouts values('local-ws','/tmp/second-checkout')",
    );
    assert!(s
        .hats_env(&["resolve", "local-ws"], &env)
        .ok()
        .stdout
        .trim()
        .is_empty());
    let listed = s.hats_env(&["chats", "--json"], &env).ok().json();
    assert!(listed
        .as_array()
        .unwrap()
        .iter()
        .any(|chat| { chat["session"] == "claude-tab" && chat["path"] == "" }));
}

#[test]
fn isolated_explicit_ids_must_exist_in_the_selected_database() {
    let s = Sandbox::new();
    let db = s.path("Library/Application Support/com.conductor.app.hats/conductor.db");
    let ws = fixture(&s, &db);
    s.profile("claude", "work2");
    let env = [("CONDUCTOR_DB", db.to_str().unwrap())];
    s.hats_env(&["pin", "work2", "claude", "missing-tab"], &env)
        .failed()
        .says("no such session");
    let json = s.hats_env(&["json", &ws, "missing-tab"], &env).ok().json();
    assert_eq!(json["providers"][0]["session"], "");
    assert_eq!(json["providers"][1]["session"], "");
    assert!(!s.exists("accounts/sessions-electron/claude/missing-tab"));
}
