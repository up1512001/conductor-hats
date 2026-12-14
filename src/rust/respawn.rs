//! Moving a running chat to the account it was just switched to.
//!
//! A chat's agent takes its config directory when it starts and never reads
//! another, so a pin alone only decides the next process. Conductor starts that
//! next process itself, with `--resume`, the next time the chat is used after its
//! agent has gone, and the router then reads the pin. Transcripts are shared by
//! every profile, so the conversation carries over.
//!
//! So the agent is stopped, and only while Conductor records the chat as idle:
//! stopping one mid-turn would lose the turn. A chat that is working is left to
//! finish, and a detached waiter stops it once Conductor marks it idle.

use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::{paths, places};

pub(crate) use crate::process_scan::scan;

const POLL: Duration = Duration::from_secs(2);
const PATIENCE: Duration = Duration::from_secs(2 * 60 * 60);

/// What happened to the chat's running agent.
pub enum Outcome {
    /// No agent is running for it; the next one starts on the new account.
    NotRunning,
    /// Already on that account.
    AlreadyThere,
    /// Stopped now; the next message brings it back on the new account.
    Restarted,
    /// Mid-turn; it moves once the turn ends.
    AfterTurn,
    UnknownState,
    Failed,
}

/// Moves `session`'s running agent to `profile` as soon as that is safe.
pub fn move_now_or_later(agent: &str, profile: &str, session: &str) -> Outcome {
    let runs = agents(agent, session);
    let Some(first) = runs.first() else {
        return Outcome::NotRunning;
    };
    let workspace = &first.workspace;
    if runs.iter().any(|run| !same(&run.workspace, workspace)) {
        return Outcome::UnknownState;
    }
    let want = paths::profile_dir(agent, profile);
    let stale = agents_off(agent, session, workspace, &want.to_string_lossy());
    if stale.is_empty() {
        return Outcome::AlreadyThere;
    }
    if idle(agent, session, workspace) {
        return if stop(&stale) {
            Outcome::Restarted
        } else {
            Outcome::Failed
        };
    }
    if !wait_detached(agent, profile, session, workspace) {
        return Outcome::Failed;
    }
    if status(agent, session, workspace).len() != 1 {
        Outcome::UnknownState
    } else {
        Outcome::AfterTurn
    }
}

/// `hats respawn-when-idle <agent> <profile> <session> <workspace>`, the detached half.
pub fn run(rest: &[String]) -> Result<(), String> {
    match (
        rest.first(),
        rest.get(1),
        rest.get(2).and_then(|s| crate::id::session(s)),
        rest.get(3),
    ) {
        (Some(agent), Some(profile), Some(session), Some(workspace)) => {
            crate::id::agent(agent)?;
            crate::profile::require(agent, profile)?;
            wait_then_move(agent, profile, session, workspace);
            Ok(())
        }
        _ => Err("usage: hats respawn-when-idle <agent> <profile> <session> <workspace>".into()),
    }
}

/// The detached half: waits for the turn to end, then stops the agent.
fn wait_then_move(agent: &str, profile: &str, session: &str, workspace: &str) {
    let want = paths::profile_dir(agent, profile)
        .to_string_lossy()
        .to_string();
    let started = Instant::now();
    while started.elapsed() < PATIENCE {
        let target = crate::session::pinned(agent, session).or_else(|| {
            crate::routes::resolve(agent, std::path::Path::new(workspace))
                .filter(|route| route.exact)
                .map(|route| route.profile)
        });
        if target.as_deref() != Some(profile) {
            return;
        }
        let stale = agents_off(agent, session, workspace, &want);
        if stale.is_empty() {
            return;
        }
        if idle(agent, session, workspace) && stop(&stale) {
            return;
        }
        std::thread::sleep(POLL);
    }
}

fn wait_detached(agent: &str, profile: &str, session: &str, workspace: &str) -> bool {
    let Ok(me) = std::env::current_exe() else {
        return false;
    };
    Command::new(me)
        .args(["respawn-when-idle", agent, profile, session, workspace])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .is_ok()
}

/// Only a live, unambiguous status for this provider and workspace can
/// authorize a restart. Never use the immutable database fallback here.
fn status(agent: &str, session: &str, workspace: &str) -> Vec<String> {
    if crate::id::agent(agent).is_err() || crate::id::session(session).is_none() {
        return Vec::new();
    }
    let sql = format!(
        "select s.status, w.workspace_path from hats_sessions s join hats_workspaces w on w.hats_id = s.hats_workspace_id \
         where s.agent_type = '{agent}' and (s.id = '{session}' or s.claude_session_id = '{session}')"
    );
    places::databases()
        .iter()
        .filter_map(|db| places::ask(db, &sql, "mode=ro"))
        .flatten()
        .filter_map(|row| {
            let (state, path) = row.split_once('|')?;
            same(path, workspace).then(|| state.to_string())
        })
        .collect()
}

pub(crate) fn idle(agent: &str, session: &str, workspace: &str) -> bool {
    let rows = status(agent, session, workspace);
    rows.len() == 1 && rows[0] == "idle"
}

/// Every id this chat can appear under on an agent's command line.
pub(crate) fn ids(session: &str) -> Vec<String> {
    let sql = format!(
        "select id, coalesce(claude_session_id, '') from sessions \
         where id = '{session}' or claude_session_id = '{session}'"
    );
    let mut out = vec![session.to_string()];
    for row in places::rows(&sql) {
        for id in row.split('|').filter(|s| !s.is_empty()) {
            if !out.iter().any(|o| o == id) {
                out.push(id.to_string());
            }
        }
    }
    out
}

/// Agent processes for this chat, with their config directory.
fn agents(agent: &str, session: &str) -> Vec<crate::process_scan::Running> {
    let ids = ids(session);
    scan(agent)
        .into_iter()
        .filter(|r| ids.contains(&r.session))
        .collect()
}

/// Rejoin an explicit workspace route after an individual pin is removed.
pub fn follow_workspace(agent: &str, session: &str) {
    let runs = agents(agent, session);
    let Some(first) = runs.first() else {
        return;
    };
    if runs
        .iter()
        .any(|run| !same(&run.workspace, &first.workspace))
    {
        return;
    }
    let Some(route) = crate::routes::resolve(agent, std::path::Path::new(&first.workspace)) else {
        return;
    };
    if route.exact {
        let outcome = move_now_or_later(agent, &route.profile, session);
        if matches!(outcome, Outcome::UnknownState | Outcome::Failed) {
            eprintln!(
                "Could not confirm the restart; check the chat and use hats restart if needed."
            );
        }
    }
}

/// Moves every chat running in a workspace to `profile`, except chats set to
/// another account on their own. Returns how many were moving.
pub fn move_workspace(agent: &str, profile: &str, dir: &std::path::Path) -> usize {
    let want = paths::profile_dir(agent, profile)
        .to_string_lossy()
        .to_string();
    let here = dir.to_string_lossy().to_string();
    let mut moving = 0;
    for run in scan(agent) {
        if !same(&run.workspace, &here) {
            continue;
        }
        if same(&run.config, &want) {
            continue;
        }
        let Ok(named) = crate::chat_target::canonical(agent, &run.session) else {
            continue;
        };
        let session = named.as_deref().unwrap_or(&run.session);
        match crate::session::pinned(agent, session) {
            Some(other) if other != profile => continue,
            _ => {}
        }
        if (idle(agent, &run.session, &run.workspace) && stop(&[run.pid]))
            || wait_detached(agent, profile, &run.session, &run.workspace)
        {
            moving += 1;
        }
    }
    moving
}

pub(crate) fn same(a: &str, b: &str) -> bool {
    !a.is_empty()
        && !b.is_empty()
        && (a.trim_end_matches('/') == b.trim_end_matches('/')
            || paths::normalize(std::path::Path::new(a))
                == paths::normalize(std::path::Path::new(b)))
}

/// Processes for this chat and workspace that have not taken the target config.
fn agents_off(agent: &str, session: &str, workspace: &str, want: &str) -> Vec<String> {
    agents(agent, session)
        .into_iter()
        .filter(|run| same(&run.workspace, workspace) && !same(&run.config, want))
        .map(|run| run.pid)
        .collect()
}

pub(crate) fn stop(pids: &[String]) -> bool {
    let mut ok = true;
    for pid in pids {
        if !pid.parse::<u32>().is_ok_and(|p| p > 1)
            || !Command::new("kill")
                .arg("-TERM")
                .arg(pid)
                .status()
                .is_ok_and(|s| s.success())
        {
            ok = false;
        }
    }
    ok
}
