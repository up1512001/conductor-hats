//! Process discovery for routed agents. Never log their environment.

use std::path::Path;
use std::process::Command;

use crate::{id, paths};

pub(crate) struct Running {
    pub(crate) pid: String,
    pub(crate) session: String,
    pub(crate) config: String,
    pub(crate) workspace: String,
}

/// BSD ps appends environment assignments after the command line. Keep the
/// spans between assignments intact so paths containing spaces are not cut off.
/// A duplicate routing field is ambiguous; refuse it rather than guess.
fn assignments(line: &str) -> Vec<(usize, &str, usize)> {
    line.match_indices(char::is_whitespace)
        .filter_map(|(offset, separator)| {
            let start = offset + separator.len();
            let (key, _) = line[start..].split_once('=')?;
            let first = key.bytes().next()?;
            if !(first.is_ascii_alphabetic() || first == b'_')
                || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return None;
            }
            Some((start, key, start + key.len() + 1))
        })
        .collect()
}

fn value<'a>(line: &'a str, fields: &[(usize, &str, usize)], key: &str) -> Option<&'a str> {
    let mut found = fields
        .iter()
        .enumerate()
        .filter(|(_, field)| field.1 == key);
    let (index, field) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let end = fields.get(index + 1).map_or(line.len(), |f| f.0);
    Some(line[field.2..end].trim_end())
}

fn parse(agent: &str, line: &str) -> Option<Running> {
    let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
    if !pid.parse::<u32>().is_ok_and(|pid| pid > 1) {
        return None;
    }
    let rest = rest.trim_start();
    let fields = assignments(rest);
    let command = rest[..fields.first()?.0].trim_end();
    let exe = command.split(" --").next()?.trim_end();
    if !exe.ends_with(&format!("/{agent}")) {
        return None;
    }
    if value(rest, &fields, "CONDUCTOR_ACCOUNTS_ROUTING")? != agent {
        return None;
    }
    if let Ok(want) = std::env::var("CONDUCTOR_APP_IDENTIFIER") {
        if want == "com.conductor.app.hats"
            && value(rest, &fields, "CONDUCTOR_APP_IDENTIFIER") != Some(want.as_str())
        {
            return None;
        }
    }
    let args: Vec<String> = command.split_whitespace().map(str::to_string).collect();
    let session = paths::session_id(&args)?;
    let workspace = value(rest, &fields, "CONDUCTOR_WORKSPACE_PATH")?;
    if !Path::new(workspace).is_absolute() {
        return None;
    }
    let config = value(rest, &fields, paths::env_var_for(agent)).unwrap_or("");
    Some(Running {
        pid: pid.to_string(),
        session,
        config: config.to_string(),
        workspace: workspace.to_string(),
    })
}

pub(crate) fn scan(agent: &str) -> Vec<Running> {
    if id::agent(agent).is_err() {
        return Vec::new();
    }
    let Ok(out) = Command::new("ps")
        .args(["-axEww", "-o", "pid=,command="])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| parse(agent, line))
        .filter_map(|mut run| {
            let workspace = crate::workspace_schema::route_root(Path::new(&run.workspace)).ok()?;
            run.workspace = workspace.to_string_lossy().into_owned();
            Some(run)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_spaces_and_split_session_argument() {
        let line = "123 /Users/you/Library/Application Support/com.conductor.app/bin/claude \
                    --resume chat-123 PATH=/usr/bin CONDUCTOR_ACCOUNTS_ROUTING=claude \
                    CLAUDE_CONFIG_DIR=/Users/you/My Accounts/claude/work \
                    CONDUCTOR_WORKSPACE_PATH=/Users/you/My Projects/one HOME=/Users/you";
        let run = parse("claude", line).expect("routed process");
        assert_eq!(run.session, "chat-123");
        assert_eq!(run.config, "/Users/you/My Accounts/claude/work");
        assert_eq!(run.workspace, "/Users/you/My Projects/one");
    }

    #[test]
    fn rejects_unmarked_and_ambiguous_processes() {
        let line = "123 /usr/local/bin/claude --resume=chat-123 \
                    CONDUCTOR_WORKSPACE_PATH=/tmp/one";
        assert!(parse("claude", line).is_none());
        let line =
            format!("{line} CONDUCTOR_ACCOUNTS_ROUTING=claude CONDUCTOR_WORKSPACE_PATH=/tmp/two");
        assert!(parse("claude", &line).is_none());
    }
}
