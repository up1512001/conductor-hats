//! Resolve the versioned agent binaries actually installed by Electron.

mod common;

use common::Sandbox;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn stub(path: &Path, name: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\necho {name}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn the_electron_copy_prefers_its_own_latest_stable_agent() {
    let s = Sandbox::new();
    let prod = s.path("Library/Application Support/com.conductor.app");
    let dev = s.path("Library/Application Support/com.conductor.app.hats");
    for (agent, override_var) in [
        ("claude", "CONDUCTOR_ACCOUNTS_CLAUDE_BIN"),
        ("codex", "CONDUCTOR_ACCOUNTS_CODEX_BIN"),
    ] {
        stub(&prod.join("bin").join(agent), "production-agent");
        for (version, label) in [
            ("2.9.1", "old-agent"),
            ("2.10.0", "copy-agent"),
            ("3.0.0-beta", "preview-agent"),
        ] {
            stub(
                &dev.join("agent-binaries")
                    .join(agent)
                    .join(version)
                    .join(agent),
                label,
            );
        }
        let bad = dev.join("agent-binaries").join(agent).join("9.0.0");
        std::fs::create_dir_all(&bad).unwrap();
        std::os::unix::fs::symlink(common::HATS, bad.join(agent)).unwrap();

        let run = s
            .router(agent, "ws-a")
            .env_remove(override_var)
            .env_remove("CONDUCTOR_AGENT_BIN_DIR")
            .env("CONDUCTOR_APP_DATA_DIR", &dev)
            .output()
            .unwrap();
        assert!(run.status.success());
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "copy-agent");

        stub(&dev.join("bin").join(agent), "stable-launcher");
        let run = s
            .router(agent, "ws-a")
            .env_remove(override_var)
            .env_remove("CONDUCTOR_AGENT_BIN_DIR")
            .env("CONDUCTOR_APP_DATA_DIR", &dev)
            .output()
            .unwrap();
        assert!(run.status.success());
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            "stable-launcher"
        );
    }
}

#[test]
fn outside_electron_the_managed_production_agent_is_available() {
    let s = Sandbox::new();
    let dir = s
        .path("Library/Application Support/com.conductor.app/agent-binaries/claude/2.1.341/claude");
    stub(&dir, "managed-agent");
    let run = s
        .router("claude", "ws-a")
        .env_remove("CONDUCTOR_ACCOUNTS_CLAUDE_BIN")
        .env_remove("CONDUCTOR_AGENT_BIN_DIR")
        .env_remove("CONDUCTOR_APP_DATA_DIR")
        .output()
        .unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "managed-agent");
}

#[test]
fn scoped_electron_agent_does_not_take_a_different_copy_managed_binary() {
    let s = Sandbox::new();
    let prod = s.path("Library/Application Support/com.conductor.app/bin/claude");
    stub(&prod, "production-agent");
    let run = s
        .router("claude", "ws-a")
        .env_remove("CONDUCTOR_ACCOUNTS_CLAUDE_BIN")
        .env_remove("CONDUCTOR_AGENT_BIN_DIR")
        .env("CONDUCTOR_APP_IDENTIFIER", "com.conductor.app.hats")
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&run.stdout).contains("production-agent"));
    assert_eq!(run.status.code(), Some(127));
}
