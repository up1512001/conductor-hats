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

    let checkout = match crate::workspace_schema::checkout_owner(dir) {
        crate::workspace_schema::CheckoutOwner::Unique(root) => Some(root),
        crate::workspace_schema::CheckoutOwner::Ambiguous => return None,
        crate::workspace_schema::CheckoutOwner::Unknown => None,
    };
    let dir = checkout.as_deref().unwrap_or(dir);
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

    if let Some(dir) = std::env::var_os("CONDUCTOR_AGENT_BIN_DIR") {
        let bundled = PathBuf::from(dir).join(agent);
        if is_executable(&bundled) {
            return Some(bundled);
        }
    }
    if let Some(db) = crate::electron::copy_database() {
        return db
            .parent()
            .and_then(|dir| managed_agent(dir, agent))
            .or_else(|| which(agent));
    }
    let support = paths::home().join("Library/Application Support");
    let app_dir = std::env::var_os("CONDUCTOR_APP_DATA_DIR").map(PathBuf::from);
    for dir in [
        app_dir,
        Some(support.join("com.conductor.app")),
        Some(support.join("com.conductor.app.hats")),
        Some(support.join("com.conductor.dev")),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(binary) = managed_agent(&dir, agent) {
            return Some(binary);
        }
    }

    which(agent)
}

/// Electron's binary manager installs agents in versioned directories. Prefer
/// the vendor's stable launcher if present; otherwise choose the highest
/// executable stable version numerically, not lexicographically.
fn managed_agent(dir: &Path, agent: &str) -> Option<PathBuf> {
    let bundled = dir.join("bin").join(agent);
    if is_executable(&bundled) {
        return Some(bundled);
    }
    std::fs::read_dir(dir.join("agent-binaries").join(agent))
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let version = stable_version(name.to_str()?)?;
            let binary = entry.path().join(agent);
            is_executable(&binary).then_some((version, binary))
        })
        .max_by_key(|(version, _)| *version)
        .map(|(_, binary)| binary)
}

fn stable_version(name: &str) -> Option<[u64; 3]> {
    let mut parts = name.split('.');
    let version = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(version)
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let executable = std::fs::metadata(path)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false);
    if !executable {
        return false;
    }
    let same = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok())
        .zip(path.canonicalize().ok())
        .is_some_and(|(a, b)| a == b);
    !same
}

/// Skips anything that resolves back to this binary, so a `hats` on `$PATH`
/// named after the agent cannot make the router call itself.
fn which(agent: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(agent))
        .find(|candidate| is_executable(candidate))
}
