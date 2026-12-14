//! Sets the version everywhere it appears, in one place.
//!
//!   cargo run --example set-version -- 0.4.0     set it
//!   cargo run --example set-version -- --check   report each file, fail on skew
//!
//! Keep the CLI, panel, manifests, lockfile and changelog in agreement.
//! Release builds call this tool in a disposable checkout, without changing
//! the tagged commit or resolving any new dependencies.
//!
//! An example rather than a binary, so a release build never carries it.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

struct Field {
    file: &'static str,
    prefix: &'static str,
    suffix: &'static str,
}

const FIELDS: [Field; 3] = [
    Field {
        file: "Cargo.toml",
        prefix: "version = \"",
        suffix: "\"",
    },
    Field {
        file: "package.json",
        prefix: "\"version\": \"",
        suffix: "\",",
    },
    Field {
        file: "src/panel/index.ts",
        prefix: "const VERSION = \"",
        suffix: "\";",
    },
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(field: &Field) -> Option<String> {
    let body = std::fs::read_to_string(root().join(field.file)).ok()?;
    body.lines().find_map(|line| {
        let trimmed = line.trim();
        Some(
            trimmed
                .strip_prefix(field.prefix)?
                .strip_suffix(field.suffix)?
                .to_string(),
        )
    })
}

/// The first heading that names a release, skipping an Unreleased one.
fn changelog() -> Option<String> {
    let body = std::fs::read_to_string(root().join("CHANGELOG.md")).ok()?;
    body.lines()
        .filter_map(|line| line.strip_prefix("## "))
        .map(|line| {
            line.split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string()
        })
        .find(|entry| entry.starts_with(|c: char| c.is_ascii_digit()))
}

fn lock_version() -> Option<String> {
    let body = std::fs::read_to_string(root().join("Cargo.lock")).ok()?;
    let mut entries = body.split("[[package]]\n").filter_map(|entry| {
        if !entry.lines().any(|line| line == "name = \"hats\"") {
            return None;
        }
        entry.lines().find_map(|line| {
            Some(
                line.strip_prefix("version = \"")?
                    .strip_suffix('"')?
                    .to_string(),
            )
        })
    });
    let version = entries.next()?;
    if entries.next().is_some() {
        return None;
    }
    Some(version)
}

fn report() -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = FIELDS
        .iter()
        .map(|f| (f.file.to_string(), read(f).unwrap_or_else(|| "?".into())))
        .collect();
    found.push((
        "Cargo.lock".into(),
        lock_version().unwrap_or_else(|| "?".into()),
    ));
    found.push((
        "CHANGELOG.md".into(),
        changelog().unwrap_or_else(|| "?".into()),
    ));
    found
}

fn check() -> Result<String, String> {
    let found = report();
    for (file, version) in &found {
        println!("{file:<20} {version}");
    }
    let mut versions: Vec<&String> = found.iter().map(|(_, v)| v).collect();
    versions.sort();
    versions.dedup();
    match versions.as_slice() {
        [one] if one.as_str() != "?" => Ok((*one).clone()),
        _ => Err("versions disagree".into()),
    }
}

/// Rewrites the one line that carries the version, leaving the rest untouched.
fn rewrite(path: &Path, matches: impl Fn(&str) -> bool, line: &str) -> Result<(), String> {
    let body = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut done = false;
    let out: Vec<String> = body
        .lines()
        .map(|existing| {
            if done || !matches(existing.trim()) {
                return existing.to_string();
            }
            done = true;
            let indent: String = existing.chars().take_while(|c| c.is_whitespace()).collect();
            format!("{indent}{line}")
        })
        .collect();
    if !done {
        return Err(format!("no version line in {}", path.display()));
    }
    let mut text = out.join("\n");
    text.push('\n');
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

fn set(new: &str) -> Result<(), String> {
    let (core, prerelease) = new
        .split_once('-')
        .map_or((new, None), |(core, pre)| (core, Some(pre)));
    let number = |part: &str| {
        !part.is_empty()
            && part.bytes().all(|c| c.is_ascii_digit())
            && (part == "0" || !part.starts_with('0'))
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3
        || !parts.iter().all(|part| number(part))
        || prerelease.is_some_and(|pre| {
            !pre.split('.').all(|part| {
                !part.is_empty()
                    && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                    && (!part.bytes().all(|c| c.is_ascii_digit()) || number(part))
            })
        })
    {
        return Err(format!(
            "expected a semantic version like 0.3.0 or 0.3.0-beta.1, got '{new}'"
        ));
    }

    let current = check()?;
    if current == new {
        return Ok(());
    }
    let changelog_path = root().join("CHANGELOG.md");
    let notes = std::fs::read_to_string(&changelog_path).map_err(|e| e.to_string())?;
    if notes.lines().any(|line| line == format!("## {new}")) {
        return Err(format!("changelog already contains release {new}"));
    }
    let unreleased = notes
        .split_once("## Unreleased\n")
        .map(|(_, rest)| rest.split("\n## ").next().unwrap_or_default().trim());
    let new_heading = if unreleased == Some("") {
        format!("## {new}\n\nTagged release of the current source.")
    } else {
        format!("## {new}")
    };
    let lock_path = root().join("Cargo.lock");
    let lock = std::fs::read_to_string(&lock_path).map_err(|e| e.to_string())?;
    let before = format!("name = \"hats\"\nversion = \"{current}\"");
    if lock.matches(&before).count() != 1 {
        return Err("cannot locate the unique hats lockfile entry".into());
    }
    let after = format!("name = \"hats\"\nversion = \"{new}\"");

    for field in &FIELDS {
        let path = root().join(field.file);
        let prefix = field.prefix;
        let suffix = field.suffix;
        rewrite(
            &path,
            |line| line.starts_with(prefix) && line.ends_with(suffix),
            &format!("{prefix}{new}{suffix}"),
        )?;
    }

    std::fs::write(&lock_path, lock.replacen(&before, &after, 1)).map_err(|e| e.to_string())?;
    if notes.lines().any(|line| line == "## Unreleased") {
        rewrite(
            &changelog_path,
            |line| line == "## Unreleased",
            &new_heading,
        )?;
    } else {
        let first_release = notes
            .lines()
            .find(|line| line.starts_with("## "))
            .ok_or("no release heading in changelog")?;
        let heading =
            format!("## {new}\n\nTagged release of the current source.\n\n{first_release}");
        std::fs::write(&changelog_path, notes.replacen(first_release, &heading, 1))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let arg = std::env::args().nth(1).unwrap_or_default();
    let result = match arg.as_str() {
        "--check" => check().map(|v| println!("all agree on {v}")),
        "" => Err("usage: cargo run --example set-version -- <version> | --check".into()),
        new => set(new).and_then(|_| check().map(|v| println!("all agree on {v}"))),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("set-version: {e}");
            ExitCode::FAILURE
        }
    }
}
