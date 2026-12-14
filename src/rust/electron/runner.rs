//! Preserve the pinned vendor runtime and SQLite library as a signing pair.
//!
//! Older Electron copies re-signed every resource executable. Repair only
//! the known isolated runner cache from verified, unmodified vendor files.
//! Never touch databases, logs, other cache versions or production data.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::Command;

const INTERNAL: &str = "Contents/Resources/bin/.internal";
pub(super) const VERSION: &str = "2260a96be2ca6b9b";
const STAMP: &str = "conductor-runtime.runner-version";
const STAMP_HASH: &str = "1cd2ffda1aec4c1f57c6e02af738f086f234f6f8717ca347f4655b66e351abc6";
const PAIR: [(&str, &str); 2] = [
    (
        "conductor-runtime",
        "8f5f999f1142e03c964200b60469c9bde17844bbf676edb6d25e2a87220adf22",
    ),
    (
        "libsqlite3.dylib",
        "5e6bf75f593853f845d58d482226fa4de3e20eeb03c0b8fee7e425a170b80af8",
    ),
];

fn regular(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(info) if info.is_file() && info.nlink() == 1 => Ok(true),
        Ok(_) => Err("unsafe linked or non-regular runner file".into()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

fn matches_hash(path: &Path, expected: &str) -> Result<bool, String> {
    if !regular(path)? {
        return Ok(false);
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    Ok(super::archive::sha256(&bytes)? == expected)
}

fn require_pair(dir: &Path) -> Result<(), String> {
    for (name, hash) in PAIR {
        let file = dir.join(name);
        if !matches_hash(&file, hash)? {
            return Err(format!(
                "runner resource {name} differs from the pinned vendor signature; run hats repatch"
            ));
        }
        crate::sign::verify(&file)?;
    }
    Ok(())
}

pub(super) fn verify(app: &Path) -> Result<(), String> {
    let root = app.canonicalize().map_err(|e| e.to_string())?;
    let dir = root.join(INTERNAL);
    if dir.canonicalize().ok().as_ref() != Some(&dir)
        || !matches_hash(&dir.join(STAMP), STAMP_HASH)?
        || fs::read_to_string(dir.join(STAMP))
            .map_err(|e| e.to_string())?
            .trim()
            != VERSION
    {
        return Err("unrecognized Electron runner version; no changes made".into());
    }
    require_pair(&dir)
}

fn existing_cache(home: &Path) -> Result<Option<PathBuf>, String> {
    let mut dir = home.to_path_buf();
    for part in [
        "Library",
        "Application Support",
        super::identity::COPY_ID,
        "runners",
        VERSION,
    ] {
        dir.push(part);
        match fs::symlink_metadata(&dir) {
            Ok(info) if info.is_dir() => {}
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Ok(_) => return Err("unsafe isolated runner cache directory".into()),
            Err(error) => return Err(error.to_string()),
        }
    }
    if dir.canonicalize().ok().as_ref() != Some(&dir) {
        return Err("isolated runner cache is linked".into());
    }
    Ok(Some(dir))
}

/// The public verify command must distinguish bundle health from a stale
/// extracted runtime. Fresh copies legitimately have no runner cache yet.
pub(super) fn verify_isolated_cache() -> Result<(), String> {
    let home = crate::paths::home()
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if let Some(dir) = existing_cache(&home)? {
        require_pair(&dir).map_err(|error| format!("isolated runner cache: {error}"))?;
        println!("    isolated runner cache: pinned vendor signatures valid");
    } else {
        println!("    isolated runner cache: not yet initialized");
    }
    Ok(())
}

fn offline(dir: &Path) -> Result<(), String> {
    let out = Command::new("/usr/sbin/lsof")
        .args(["-t", "+D"])
        .arg(dir)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.code() != Some(1) || !out.stdout.is_empty() || !out.stderr.is_empty() {
        return Err("quit Conductor Dev and its native runner before rebuilding".into());
    }
    let data = dir
        .parent()
        .and_then(Path::parent)
        .ok_or("missing isolated data path")?;
    let db = data.join("conductor.db");
    if regular(&db)? {
        crate::workspace_snapshot::offline(&db)?;
    }
    Ok(())
}

struct Stage(PathBuf);

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Restore only the disposable executable files. Verify both replacements
/// before renaming. An interrupted repair can be retried on the next rebuild;
/// no application is launched after an error.
pub(super) fn repair_isolated_cache(app: &Path) -> Result<(), String> {
    if crate::devapp::bundle_id(app).as_deref() != Some(super::identity::COPY_ID) {
        return Err("refusing to repair a non-Hats runner cache".into());
    }
    verify(app)?;
    let home = crate::paths::home()
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let Some(dir) = existing_cache(&home)? else {
        return Ok(());
    };
    let mut changed = false;
    for (name, hash) in PAIR {
        changed |= !matches_hash(&dir.join(name), hash)?;
    }
    if !changed {
        return Ok(());
    }
    offline(&dir)?;
    let source = app.join(INTERNAL);
    let temp = dir.join(format!(".hats-runner-{}", crate::auth::random_hex(16)?));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&temp)
        .map_err(|e| e.to_string())?;
    let stage = Stage(temp);
    for (name, _) in PAIR {
        fs::copy(source.join(name), stage.0.join(name)).map_err(|e| e.to_string())?;
    }
    require_pair(&stage.0)?;
    if existing_cache(&home)?.as_ref() != Some(&dir) {
        return Err("isolated runner cache moved during repair".into());
    }
    offline(&dir)?;
    for (name, _) in PAIR {
        regular(&dir.join(name))?;
    }
    for (name, _) in PAIR {
        fs::rename(stage.0.join(name), dir.join(name)).map_err(|e| e.to_string())?;
    }
    require_pair(&dir)?;
    println!("    restored pinned vendor runner and SQLite signatures in isolated cache");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_lookup_never_follows_linked_directories() {
        use std::os::unix::fs::symlink;
        let home = std::env::temp_dir().join(format!(
            "hats-runner-test-{}",
            crate::auth::random_hex(16).unwrap()
        ));
        fs::create_dir(&home).unwrap();
        let stage = Stage(home);
        let home = stage.0.canonicalize().unwrap();
        assert!(existing_cache(&home).unwrap().is_none());
        let library = home.join("Library");
        symlink(std::env::temp_dir(), &library).unwrap();
        assert!(existing_cache(&home).is_err());
        fs::remove_file(library).unwrap();
        let dir = home
            .join("Library/Application Support")
            .join(super::super::identity::COPY_ID)
            .join("runners")
            .join(VERSION);
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(existing_cache(&home).unwrap(), Some(dir.clone()));
        let linked = dir.join(PAIR[0].0);
        symlink(dir.join("other"), &linked).unwrap();
        assert!(regular(&linked).is_err());
    }
}
