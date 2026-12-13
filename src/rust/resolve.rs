//! Which account a spawn gets, and which binary to hand it to.

use std::path::{Path, PathBuf};

use crate::{id, paths, routes, session};

/// Highest precedence first:
///
///   1. `CONDUCTOR_ACCOUNT`, a one-off override for a single spawn
///   2. the session pin: the account chosen for this chat in the panel
///   3. a route naming this exact workspace, which outranks a repository binding
///   4. an account chosen in the composer while this workspace was being created
///   5. a repository binding, which Conductor has already applied to the
///      environment
///   6. a parent-directory route, then the default
///
/// The creation choice sits above a repository binding. Choosing an account in
/// the New Workspace composer is an explicit act for the workspace being made,
/// and a binding written weeks earlier silently overruled it. It cannot leak into
/// workspaces that already exist: only one created after the choice may take
/// it, and taking it writes that workspace its own route.
///
/// `env_bound` is true when the agent's config directory is already set, which is
/// how a repository binding arrives.
pub fn decide(agent: &str, dir: &Path, session: Option<&str>, env_bound: bool) -> Option<String> {
    choose(agent, dir, session, env_bound, true)
}

/// The same precedence, without writing any routing or session state.
pub fn preview(agent: &str, dir: &Path, session: Option<&str>, env_bound: bool) -> Option<String> {
    choose(agent, dir, session, env_bound, false)
}

fn choose(
    agent: &str,
    dir: &Path,
    session: Option<&str>,
    env_bound: bool,
    persist: bool,
) -> Option<String> {
    if let Some(forced) = std::env::var_os("CONDUCTOR_ACCOUNT") {
        let forced = forced.to_string_lossy().to_string();
        if !forced.is_empty() {
            return id::profile_or_none(&forced).map(str::to_string);
        }
    }

    if let Some(session) = session.and_then(id::session) {
        if let Some(pinned) = session::pinned(agent, session) {
            if crate::debug::on() {
                crate::debug::line(&format!("router: pin {session} -> {pinned}"));
            }
            return Some(pinned);
        }
    }

    let found = routes::resolve(agent, dir);
    if let Some(m) = &found {
        if m.exact {
            return Some(m.profile.clone());
        }
    }

    /* A workspace with no account of its own, and an account chosen while it was
     * being created. Spent here, and written down as an ordinary route, so this
     * workspace keeps it and the next one created does not inherit it. */
    if crate::debug::on() {
        crate::debug::line(&format!(
            "router: dir={} exact={} pending={}",
            dir.display(),
            found.as_ref().map(|m| m.exact).unwrap_or(false),
            crate::pending::peek(agent).unwrap_or_else(|| "none".into())
        ));
    }
    let chosen = if persist {
        crate::pending::take(agent, dir)
    } else {
        crate::pending::would_take(agent, dir)
    };
    if chosen.is_some() {
        return chosen;
    }
    if env_bound {
        return None;
    }
    found.map(|m| m.profile)
}

/// The real agent, never this binary. An override for the tests, then a pinned
/// path, then the copy Conductor ships, then `$PATH`.
pub fn agent_binary(agent: &str) -> Option<PathBuf> {
    let override_var = match agent {
        "codex" => "CONDUCTOR_ACCOUNTS_CODEX_BIN",
        _ => "CONDUCTOR_ACCOUNTS_CLAUDE_BIN",
    };
    if let Some(p) = std::env::var_os(override_var) {
        let p = PathBuf::from(p);
        if is_executable(&p) {
            return Some(p);
        }
    }

    if let Some(pinned) = paths::first_line(&paths::accounts_root().join(format!("{agent}-bin"))) {
        let p = PathBuf::from(pinned);
        if is_executable(&p) {
            return Some(p);
        }
    }

    let support = paths::home().join("Library/Application Support");
    let bundled_dir = std::env::var_os("CONDUCTOR_AGENT_BIN_DIR").map(PathBuf::from);
    let app_dir = std::env::var_os("CONDUCTOR_APP_DATA_DIR").map(PathBuf::from);
    for dir in [
        bundled_dir,
        app_dir.map(|p| p.join("bin")),
        Some(support.join("com.conductor.app/bin")),
        Some(support.join("com.conductor.app.hats/bin")),
    ]
    .into_iter()
    .flatten()
    {
        let bundled = dir.join(agent);
        if is_executable(&bundled) {
            return Some(bundled);
        }
    }

    which(agent)
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// Skips anything that resolves back to this binary, so a `hats` on `$PATH`
/// named after the agent cannot make the router call itself.
fn which(agent: &str) -> Option<PathBuf> {
    let self_path = std::env::current_exe().ok();
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(agent);
        if !is_executable(&candidate) {
            continue;
        }
        let same = self_path
            .as_ref()
            .and_then(|s| s.canonicalize().ok())
            .zip(candidate.canonicalize().ok())
            .map(|(a, b)| a == b)
            .unwrap_or(false);
        if !same {
            return Some(candidate);
        }
    }
    None
}
