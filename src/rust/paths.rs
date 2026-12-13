//! Where everything lives on disk, and the two environment variables Conductor
//! sets when it spawns an agent.

use std::path::{Path, PathBuf};

use crate::id;

pub fn accounts_root() -> PathBuf {
    std::env::var_os("CONDUCTOR_ACCOUNTS_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".conductor-accounts"))
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

pub fn routes_file() -> PathBuf {
    accounts_root().join("routes")
}

/// The isolated Electron copy owns separate session IDs, even if a vendor
/// sync operation happens to expose the same UUID in the stock database.
pub fn session_dir() -> PathBuf {
    let name = if crate::electron::isolated_scope() {
        "sessions-electron"
    } else {
        "sessions"
    };
    accounts_root().join(name)
}

/// An isolated Electron database must never consume another copy's queued
/// message or control, even when both databases contain the same chat ID.
pub fn mobile_queue_root(name: &str) -> PathBuf {
    let root = accounts_root();
    if crate::electron::isolated_scope() {
        root.join(format!("{name}-electron"))
    } else {
        root.join(name)
    }
}

pub fn profile_dir(agent: &str, profile: &str) -> PathBuf {
    accounts_root().join(agent).join(profile)
}

/// Resolved, because routes are compared as strings and macOS puts $TMPDIR under
/// the /var to /private/var symlink.
pub fn normalize(dir: &Path) -> PathBuf {
    dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())
}

/// The directory Conductor would run the agent in. Inside a Conductor session the
/// app says so; from a terminal the working directory is right.
pub fn workspace_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("CONDUCTOR_WORKSPACE_PATH") {
        if !p.is_empty() {
            return normalize(Path::new(&p));
        }
    }
    normalize(&std::env::current_dir().unwrap_or_default())
}

/// Conductor can pass session identifiers in either equals or separate form.
pub fn session_id(args: &[String]) -> Option<String> {
    for flag in ["--session-id", "--resume"] {
        for (i, arg) in args.iter().enumerate() {
            let value = if arg == flag {
                args.get(i + 1).map(String::as_str)
            } else {
                arg.strip_prefix(flag).and_then(|v| v.strip_prefix('='))
            };
            if let Some(valid) = value.and_then(id::session) {
                return Some(valid.to_string());
            }
        }
    }
    None
}

pub fn env_var_for(agent: &str) -> &'static str {
    match agent {
        "codex" => "CODEX_HOME",
        _ => "CLAUDE_CONFIG_DIR",
    }
}

pub fn first_line(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let line = text.lines().next()?.trim();
    if line.is_empty() {
        None
    } else {
        Some(line.to_string())
    }
}

pub fn profiles(agent: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(accounts_root().join(agent)) else {
        return out;
    };
    for entry in entries.flatten() {
        if entry.path().is_dir() {
            if let Some(name) = entry.file_name().to_str() {
                out.push(name.to_string());
            }
        }
    }
    out.sort();
    out
}
