//! Electron project workspaces and legacy repositories use distinct identities.

mod common;

use common::Sandbox;

fn database(s: &Sandbox) -> String {
    let db = s.path("electron.db");
    let sql = "
        create table projects (id text primary key, display_name text);
        create table repos (id text primary key, name text, root_path text);
        create table project_repositories (project_id text, repository_id text);
        create table workspace_checkouts (workspace_id text, repository_id text, path text);
        create table workspaces (local_id text primary key, id text, project_id text,
            directory_name text, workspace_path text, state text, active_session_id text,
            created_at text, workspace_name text, branch text);
        create table sessions (id text primary key, workspace_id text, claude_session_id text,
            agent_type text, status text, unread_count integer, title text,
            context_used_percent real, context_token_count integer, is_hidden integer,
            updated_at text, created_at text, model text, permission_mode text,
            codex_thinking_level text, claude_effort_level text, agent_personality text,
            fast_mode integer);
        create table session_messages (id text, session_id text, role text, content text,
            sent_at text, created_at text, model text, cancelled_at text);
        insert into projects values ('p1','Single project'), ('p2','Multi project');
        insert into repos values ('r1','Repo A','/tmp/repo-a'), ('r2','Repo B','/tmp/repo-b');
        insert into project_repositories values ('p1','r1'), ('p2','r1'), ('p2','r2');
        insert into workspaces values
            ('local-one','cloud-one','p1','one','/tmp/ws/one','active','s1','2026-01-02','One','main'),
            ('local-two','cloud-two','p2','two','/tmp/ws/two','active','s2','2026-01-01','Two','main');
        insert into sessions values
            ('s1','local-one','agent-one','claude','idle',0,'First',10,20,0,
              '2026-01-02','2026-01-02','sonnet','default','','high','',0),
            ('s2','cloud-two','agent-two','codex','idle',0,'Second',20,30,0,
              '2026-01-01','2026-01-01','gpt','default','high','','',0);
        insert into session_messages values
            ('m1','s1','user','hello','2026-01-02','2026-01-02','sonnet',null);
    ";
    let result = std::process::Command::new("sqlite3")
        .arg(&db)
        .arg(sql)
        .output()
        .unwrap();
    assert!(result.status.success());
    db.to_string_lossy().into_owned()
}

#[test]
fn resolves_local_and_cloud_workspace_ids_and_project_paths() {
    let s = Sandbox::new();
    let db = database(&s);
    let env = [("CONDUCTOR_DB", db.as_str())];
    s.hats_env(&["database-check"], &env).ok();
    for id in ["local-one", "cloud-one"] {
        assert_eq!(
            s.hats_env(&["resolve", id], &env).ok().stdout.trim(),
            "/tmp/ws/one"
        );
    }
    assert_eq!(
        s.hats_env(&["resolve-repo", "r1"], &env).ok().stdout.trim(),
        "/tmp/repo-a"
    );
    assert_eq!(
        s.hats_env(&["resolve-project", "p1"], &env)
            .ok()
            .stdout
            .trim(),
        "/tmp/repo-a"
    );
    assert!(s
        .hats_env(&["resolve-project", "p2"], &env)
        .ok()
        .stdout
        .is_empty());
    assert_eq!(
        s.hats_env(&["resolve-session", "s2"], &env)
            .ok()
            .stdout
            .trim(),
        "/tmp/ws/two"
    );
}

#[test]
fn chat_history_and_mobile_routes_preserve_the_project_and_local_id() {
    let s = Sandbox::new();
    let db = database(&s);
    let env = [("CONDUCTOR_DB", db.as_str())];
    let chats = s.hats_env(&["chats", "--json"], &env).ok().json();
    assert_eq!(chats.as_array().unwrap().len(), 2);
    assert_eq!(chats[0]["project"], "Single project");
    assert_eq!(chats[0]["project_path"], "/tmp/repo-a");
    assert_eq!(chats[0]["workspace_id"], "local-one");
    assert_eq!(chats[0]["repository_id"], "p1");
    assert_eq!(chats[1]["project"], "Multi project");
    assert_eq!(chats[1]["workspace_id"], "local-two");
    assert_eq!(chats[1]["effort"], "high");
    s.hats_env(&["transcript", "s1"], &env).ok().says("hello");
    s.hats_env(&["remote", "enqueue", "s2", "reply"], &env).ok();
    let route = s
        .hats_env(&["remote", "next", "cloud-two"], &env)
        .ok()
        .json();
    assert_eq!(route["workspace_id"], "local-two");
    assert_eq!(route["repository_id"], "p2");
    assert_eq!(route["group_kind"], "project");
    assert_eq!(route["router_session"], "agent-two");
}

#[test]
fn ambiguous_cloud_and_local_ids_are_never_chosen() {
    let s = Sandbox::new();
    let db = database(&s);
    let result = std::process::Command::new("sqlite3")
        .arg(&db)
        .arg("update workspaces set id='local-two' where local_id='local-one'")
        .output()
        .unwrap();
    assert!(result.status.success());
    let env = [("CONDUCTOR_DB", db.as_str())];
    assert!(s
        .hats_env(&["resolve", "local-two"], &env)
        .ok()
        .stdout
        .is_empty());
}

#[test]
fn checkouts_inherit_the_exact_owning_workspace_route() {
    let s = Sandbox::new();
    let db = database(&s);
    let root = s.workspace("ws-a");
    let other = s.workspace("ws-b");
    let checkout = s.workspace("checkout");
    let nested = s.workspace("checkout/src");
    let sql = format!(
        "update workspaces set workspace_path='{}' where local_id='local-one'; \
         update workspaces set workspace_path='{}' where local_id='local-two'; \
         insert into workspace_checkouts values ('cloud-one','r1','{}')",
        root.replace('\'', "''"),
        other.replace('\'', "''"),
        checkout.replace('\'', "''")
    );
    assert!(std::process::Command::new("sqlite3")
        .arg(&db)
        .arg(sql)
        .status()
        .unwrap()
        .success());
    let env = [("CONDUCTOR_DB", db.as_str())];
    s.profile("claude", "work");
    s.profile("claude", "personal");
    s.profile("codex", "work");
    s.hats_env(&["use", "work", "claude", &root], &env).ok();
    s.hats_env(&["use", "personal", "claude", &other], &env)
        .ok();
    s.hats_env(&["use", "work", "codex", &root], &env).ok();
    assert_eq!(
        s.route_env("claude", "checkout", &[], &env),
        s.accounts().join("claude/work").to_string_lossy()
    );
    assert_eq!(
        s.route_env("codex", "checkout/src", &[], &env),
        s.accounts().join("codex/work").to_string_lossy()
    );
    s.hats(&["install"]).ok();
    s.hats_env(&["use", "personal", "claude", &nested], &env)
        .ok();
    assert_eq!(
        s.route_env("claude", "checkout", &[], &env),
        s.accounts().join("claude/personal").to_string_lossy()
    );
    s.hats_env(&["which", &nested, "claude"], &env)
        .ok()
        .says("route:      personal   (this workspace)");
    s.hats_env(&["unassign", &nested], &env).ok();
    assert_eq!(s.route_env("claude", "checkout", &[], &env), "");
    s.hats_env(&["use", "work", "claude", &root], &env).ok();
    let ambiguous = format!(
        "insert into workspace_checkouts values ('local-two','r2','{}')",
        checkout.replace('\'', "''")
    );
    assert!(std::process::Command::new("sqlite3")
        .arg(&db)
        .arg(ambiguous)
        .status()
        .unwrap()
        .success());
    assert_eq!(s.route_env("claude", "checkout", &[], &env), "");
    s.hats_env(&["use", "personal", "claude", &checkout], &env)
        .failed()
        .says("checkout belongs to multiple workspaces");
}
