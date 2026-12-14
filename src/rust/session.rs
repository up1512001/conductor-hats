//! Which chat is live in a workspace, and pinning one to an account.
//!
//! A workspace holds many chats and each runs its own long lived agent process,
//! so "the account this workspace uses" is not the same question as "the account
//! this chat is on". The router has always honoured a per session pin; nothing
//! could set one deliberately, and the panel could not see one.
//!
//! The agent writes a transcript per chat under `projects/<encoded workspace>`,
//! and every profile shares that directory through a symlink, so the newest
//! transcript names the chat being typed in whichever account is answering.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::{id, paths, profile};

/// A chat is only "current" if it has been written to recently. Beyond this the
/// workspace is idle and there is nothing to pin.
const FRESH: Duration = Duration::from_secs(300);

/// Two chats written within this of each other are both plausibly in view, and
/// picking the newer would be a guess.
const AMBIGUOUS_WITHIN: Duration = Duration::from_secs(2);

pub fn pin_path(agent: &str, session: &str) -> PathBuf {
    paths::session_dir().join(agent).join(session)
}

/// Claude Code's own encoding: the absolute path with every separator replaced
/// by a dash.
fn encode(dir: &Path) -> String {
    dir.to_string_lossy().replace('/', "-")
}

/// Every directory a transcript for this workspace could be in. Profiles share
/// one `projects` through a symlink, but a profile added before that was true
/// may still have its own.
fn transcript_dirs(agent: &str, dir: &Path) -> Vec<PathBuf> {
    let encoded = encode(dir);
    let mut out = vec![paths::home().join(".claude/projects").join(&encoded)];
    for name in paths::profiles(agent) {
        out.push(
            paths::profile_dir(agent, &name)
                .join("projects")
                .join(&encoded),
        );
    }
    out
}

struct Transcript {
    session: String,
    at: SystemTime,
}

fn transcripts(agent: &str, dir: &Path) -> Vec<Transcript> {
    let mut out: Vec<Transcript> = Vec::new();
    for base in transcript_dirs(agent, dir) {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e != "jsonl").unwrap_or(true) {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some(session) = id::session(stem) else {
                continue;
            };
            let Ok(at) = entry.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            if out.iter().any(|t| t.session == session) {
                continue;
            }
            out.push(Transcript {
                session: session.to_string(),
                at,
            });
        }
    }
    out.sort_by_key(|t| std::cmp::Reverse(t.at));
    out
}

/// Why there is no current chat, so the caller can say which rather than going
/// quiet.
pub enum Current {
    Chat(String),
    Idle,
    Ambiguous(usize),
}

/// Resolve a provider in the workspace, or refuse ambiguous same-provider tabs.
pub fn current(agent: &str, dir: &Path) -> Current {
    let Ok(workspace) = crate::workspace_schema::route_root(dir) else {
        return Current::Ambiguous(2);
    };
    use crate::chat_target::Lookup;
    match crate::chat_target::lookup(agent, &workspace) {
        Lookup::Chat(id) => return Current::Chat(id),
        Lookup::Empty => return Current::Idle,
        Lookup::Ambiguous(n) => return Current::Ambiguous(n),
        Lookup::Unknown => {}
    }
    /* Claude's transcript tree cannot identify Codex. Scoped Electron commands
     * must not infer a chat from another copy's transcripts. */
    if agent != "claude" || crate::electron::copy_database().is_some() {
        return Current::Idle;
    }
    let found = transcripts(agent, &workspace);
    let Some(newest) = found.first() else {
        return Current::Idle;
    };
    let age = SystemTime::now()
        .duration_since(newest.at)
        .unwrap_or(Duration::ZERO);
    if age > FRESH {
        return Current::Idle;
    }
    let rivals = found
        .iter()
        .filter(|t| newest.at.duration_since(t.at).unwrap_or(Duration::ZERO) <= AMBIGUOUS_WITHIN)
        .count();
    if rivals > 1 {
        return Current::Ambiguous(rivals);
    }
    Current::Chat(newest.session.clone())
}

/// Where the account a chat actually started on is recorded.
///
/// Separate from the pin, and it has to be. The pin says what the next process
/// will use; a running conversation took its account when it spawned and cannot
/// be moved. With one file for both, choosing an account made the panel report
/// the new one immediately while the conversation on screen carried on under the
/// old, which is the misreporting this whole feature exists to end.
fn started_path(agent: &str, session: &str) -> PathBuf {
    paths::session_dir()
        .join(agent)
        .join("started")
        .join(session)
}

/// The account the agent for this chat took when it spawned.
pub fn started(agent: &str, session: &str) -> Option<String> {
    let session = id::session(session)?;
    let found = paths::first_line(&started_path(agent, session))?;
    id::profile_or_none(&found).map(str::to_string)
}

/// Written by the router as it hands an agent its account, and by nothing else.
pub fn record_started(agent: &str, session: &str, name: &str) {
    let Some(session) = id::session(session) else {
        return;
    };
    let Some(name) = id::profile_or_none(name) else {
        return;
    };
    let path = started_path(agent, session);
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let _ = crate::lock::write_atomic(&path, &format!("{name}\n"));
}

/// Clears the record when a managed launch is forgotten or an agent fails to start.
pub fn forget_started(agent: &str, session: &str) {
    if let Some(session) = id::session(session) {
        let _ = std::fs::remove_file(started_path(agent, session));
    }
}

pub fn pinned(agent: &str, session: &str) -> Option<String> {
    let session = id::session(session)?;
    let found = paths::first_line(&pin_path(agent, session))?;
    let name = id::profile_or_none(&found)?;
    paths::profile_dir(agent, name)
        .is_dir()
        .then(|| name.to_string())
}

/// Pins a chat to a profile.
///
/// The agent process for a running chat took its config directory at spawn and
/// no longer reads anything, so it is stopped once the chat is idle and
/// Conductor resumes the conversation under the pin on the next message.
pub fn pin(name: &str, agent: &str, session: &str) -> Result<(), String> {
    profile::require(agent, name)?;
    let session = id::session(session).ok_or("that is not a session id")?;
    let path = pin_path(agent, session);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    crate::lock::write_atomic(&path, &format!("{name}\n"))?;
    println!("This chat now uses '{name}'.");
    use crate::respawn::Outcome;
    match crate::respawn::move_now_or_later(agent, name, session) {
        Outcome::Restarted => println!("Your next message continues the conversation on '{name}'."),
        Outcome::AfterTurn => {
            println!("It moves to '{name}' as soon as the current reply finishes.")
        }
        Outcome::UnknownState => println!(
            "Account selected, but Conductor's idle state is unavailable. Use 'hats restart {agent} {session} --force' only after confirming the chat is idle."
        ),
        Outcome::Failed => println!("Account selected, but the agent restart could not be scheduled or signalled. Reopen the chat or use hats restart."),
        Outcome::AlreadyThere | Outcome::NotRunning => {}
    }
    Ok(())
}

pub fn unpin(agent: &str, session: &str) -> Result<(), String> {
    let session = id::session(session).ok_or("that is not a session id")?;
    let path = pin_path(agent, session);
    if !path.is_file() {
        println!("That chat was not pinned; it follows the workspace.");
        return Ok(());
    }
    std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("Unpinned. That chat follows the workspace again from its next start.");
    crate::respawn::follow_workspace(agent, session);
    Ok(())
}

/// Resolves the session a command should act on: the argument if given, else the
/// chat currently being written to.
pub fn target(agent: &str, dir: &Path, arg: Option<&String>) -> Result<String, String> {
    if let Some(given) = arg {
        let given = id::session(given).ok_or_else(|| format!("'{given}' is not a session id"))?;
        return Ok(crate::chat_target::named(agent, given)?.unwrap_or_else(|| given.to_string()));
    }
    match current(agent, dir) {
        Current::Chat(s) => Ok(crate::chat_target::named(agent, &s)?.unwrap_or(s)),
        Current::Idle => Err(format!(
            "could not identify a {agent} tab in this workspace.\n\
             Run hats chats --json to find its session ID, then pass it explicitly."
        )),
        Current::Ambiguous(n) => Err(format!(
            "{n} possible {agent} chats or workspace owners; the shared terminal cannot choose safely.\n\
             Run hats chats --json and pass the intended session ID explicitly."
        )),
    }
}

/// Prints the workspace a chat belongs to, for the panel when Conductor's
/// frontend does not say which workspace is open but does say which chat.
pub fn print_workspace(chat: &str) -> Result<(), String> {
    let chat = id::session(chat).ok_or("that is not a session id")?;
    let sql = format!(
        "select w.workspace_path from hats_sessions s join hats_workspaces w on w.hats_id = s.hats_workspace_id \
         where s.id = '{chat}' or s.claude_session_id = '{chat}'"
    );
    if let Some(path) = crate::places::rows(&sql)
        .into_iter()
        .find(|p| !p.is_empty())
    {
        println!("{path}");
    }
    Ok(())
}
