//! Process discovery and restart guards with a private database and fake ps/kill.

mod common;

use common::Sandbox;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

struct Fixture {
    sandbox: Sandbox,
    workspace: String,
    database: String,
    path: String,
    line: String,
    kill_log: String,
}

impl Fixture {
    fn new(status: &str) -> Self {
        let sandbox = Sandbox::new();
        sandbox.profile("claude", "work");
        sandbox.profile("claude", "personal");
        let workspace = sandbox.workspace("workspace with spaces");
        let db = sandbox.path("conductor.db");
        let database = db.to_string_lossy().to_string();
        let sql = format!(
            "create table workspaces(id text, workspace_path text); \
             create table sessions(id text, claude_session_id text, agent_type text, status text, workspace_id text); \
             insert into workspaces values('ws', '{}'); \
             insert into sessions values('chat-123','chat-123','claude','{status}','ws');",
            workspace.replace('\'', "''")
        );
        let out = Command::new("sqlite3")
            .args([database.as_str(), &sql])
            .output()
            .expect("sqlite3");
        assert!(out.status.success());
        let bin = sandbox.workspace("fixture-bin");
        for (name, body) in [
            ("ps", "#!/bin/sh\nprintf '%s\\n' \"$HATS_FIXTURE_PS\"\n"),
            (
                "kill",
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$HATS_FIXTURE_KILL\"\n",
            ),
        ] {
            let file = sandbox.path(&format!("fixture-bin/{name}"));
            std::fs::write(&file, body).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let path = format!("{bin}:{}", std::env::var("PATH").unwrap_or_default());
        let line = format!(
            "123 /usr/local/bin/claude --session-id chat-123 CONDUCTOR_ACCOUNTS_ROUTING=claude \
             CLAUDE_CONFIG_DIR={} CONDUCTOR_WORKSPACE_PATH={workspace}",
            sandbox.accounts().join("claude/personal").display()
        );
        let kill_log = sandbox.path("kill-log").to_string_lossy().to_string();
        Self {
            sandbox,
            workspace,
            database,
            path,
            line,
            kill_log,
        }
    }

    fn run(&self, args: &[&str]) -> common::Run {
        self.sandbox.hats_env(
            args,
            &[
                ("PATH", &self.path),
                ("CONDUCTOR_WORKSPACE_PATH", &self.workspace),
                ("CONDUCTOR_DB", &self.database),
                ("HATS_FIXTURE_PS", &self.line),
                ("HATS_FIXTURE_KILL", &self.kill_log),
            ],
        )
    }
}

#[test]
fn an_idle_pinned_chat_requests_a_targeted_restart() {
    let f = Fixture::new("idle");
    f.run(&["pin", "work", "claude", "chat-123"]).ok();
    assert_eq!(f.sandbox.read("kill-log").trim(), "-TERM 123");
}

#[test]
fn a_busy_chat_is_not_terminated_by_an_unforced_restart() {
    let f = Fixture::new("running");
    f.run(&["restart", "claude", "chat-123"]).failed();
    assert!(!f.sandbox.exists("kill-log"));
}

#[test]
fn a_restart_does_not_target_another_workspace() {
    let mut f = Fixture::new("idle");
    f.workspace = f.sandbox.workspace("another workspace");
    f.run(&["restart", "claude", "chat-123", "--force"])
        .failed();
    assert!(!f.sandbox.exists("kill-log"));
}
