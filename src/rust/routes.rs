//! Provider-scoped workspace routes. Legacy two-column rows remain readable.

use std::path::Path;

use crate::{id, paths};

pub struct Match {
    pub profile: String,
    /// True when the route named this directory rather than a parent or the
    /// default. The most specific thing anyone can express, so it outranks a
    /// repository binding.
    pub exact: bool,
}

/// Longest matching prefix wins. A route covers a directory and everything under
/// it, never a sibling sharing a name prefix: `/a/b` must not match `/a/bc`.
///
/// Each side is compared in both its written and its fully resolved form. On
/// macOS `/var` is a symlink to `/private/var`, and a route recorded from a shell
/// keeps the logical path while a resolved one does not, so comparing only one
/// form silently matches nothing.
pub fn resolve(agent: &str, dir: &Path) -> Option<Match> {
    let text = std::fs::read_to_string(paths::routes_file()).ok()?;
    resolve_text(agent, dir, &text)
}

pub fn resolve_text(agent: &str, dir: &Path, text: &str) -> Option<Match> {
    let forms = both_forms(dir);

    let mut best: Option<(usize, Match)> = None;
    let mut fallback: Option<String> = None;

    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((provider, path, profile)) = parse(line) else {
            continue;
        };
        if provider != agent {
            continue;
        }
        let Some(profile) = id::profile_or_none(profile) else {
            continue;
        };
        if path == "default" {
            fallback = Some(profile.to_string());
            continue;
        }
        let candidates = both_forms(Path::new(path));
        let Some(exact) = compare(&forms, &candidates) else {
            continue;
        };
        if best
            .as_ref()
            .map(|(len, previous)| (exact, path.len()) >= (previous.exact, *len))
            .unwrap_or(true)
        {
            best = Some((
                path.len(),
                Match {
                    profile: profile.to_string(),
                    exact,
                },
            ));
        }
    }

    best.map(|(_, m)| m).or_else(|| {
        fallback.map(|profile| Match {
            profile,
            exact: false,
        })
    })
}

/// New rows contain provider, path and profile, separated by tabs. A legacy row
/// belongs to Codex only when its profile exists there and not in Claude.
/// Ambiguous legacy names keep their historical Claude default.
pub fn parse(line: &str) -> Option<(&str, &str, &str)> {
    if line.trim().is_empty() || line.starts_with('#') {
        return None;
    }
    let (first, rest) = line.split_once('\t').or_else(|| line.split_once(' '))?;
    if first == "claude" || first == "codex" {
        let (path, profile) = rest.split_once('\t')?;
        return Some((first, path, id::profile_or_none(profile.trim())?));
    }
    let profile = id::profile_or_none(rest.trim())?;
    let agent = if paths::profile_dir("codex", profile).is_dir()
        && !paths::profile_dir("claude", profile).is_dir()
    {
        "codex"
    } else {
        "claude"
    };
    Some((agent, first, profile))
}

pub fn same_key(a: &str, b: &str) -> bool {
    a == b
        || (a != "default"
            && b != "default"
            && paths::normalize(Path::new(a)) == paths::normalize(Path::new(b)))
}

/// A path as written, and as the filesystem resolves it.
fn both_forms(path: &Path) -> Vec<String> {
    let mut out = vec![path.to_string_lossy().to_string()];
    if let Ok(real) = path.canonicalize() {
        let real = real.to_string_lossy().to_string();
        if !out.contains(&real) {
            out.push(real);
        }
    }
    out
}

/// `Some(true)` when a route names the directory itself, `Some(false)` when it
/// covers a parent of it, `None` when it does not apply.
fn compare(dir: &[String], route: &[String]) -> Option<bool> {
    for d in dir {
        for r in route {
            if d == r {
                return Some(true);
            }
        }
    }
    for d in dir {
        for r in route {
            if d.starts_with(&format!("{r}/")) {
                return Some(false);
            }
        }
    }
    None
}
