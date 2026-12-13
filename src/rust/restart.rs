//! Explicit, workspace-scoped restart when Conductor cannot report idle state.

use std::path::Path;

use crate::{profile, respawn};

pub fn run(agent: &str, session: &str, dir: &Path, force: bool) -> Result<(), String> {
    let ids = respawn::ids(session);
    let here = dir.to_string_lossy();
    let mut pids = Vec::new();
    for run in respawn::scan(agent) {
        if !ids.contains(&run.session) || !respawn::same(&run.workspace, &here) {
            continue;
        }
        if profile::configured_name(agent, Path::new(&run.config)).is_none() {
            continue;
        }
        pids.push(run.pid);
    }
    if pids.is_empty() {
        return Err("No matching routed process in this workspace; reopen the chat or verify the session ID.".into());
    }
    if !force && !respawn::idle(agent, session, &here) {
        return Err("Conductor does not confirm that the chat is idle. Wait for the reply, or use --force only after confirming it is safe.".into());
    }
    if !respawn::stop(&pids) {
        return Err(
            "Could not signal every matching agent; no restart success was recorded.".into(),
        );
    }
    println!("Requested restart for this chat only. Send a message to resume it; verify the started account afterwards.");
    Ok(())
}
