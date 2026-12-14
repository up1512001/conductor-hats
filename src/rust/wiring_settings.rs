//! Preserve existing executable overrides and never remove somebody else's route.

use std::path::{Path, PathBuf};

use super::{CLAUDE_KEY, CODEX_KEY};
use crate::{lock, paths, settings};

#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    settings: PathBuf,
    previous: [Option<String>; 2],
}

fn state() -> PathBuf {
    paths::accounts_root().join("routing-settings.json")
}

fn load(path: &Path) -> Result<Saved, String> {
    let saved = match std::fs::read_to_string(state()) {
        Ok(body) => serde_json::from_str::<Saved>(&body)
            .map_err(|e| format!("saved routing settings: {e}"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Saved {
            settings: path.to_path_buf(),
            previous: [None, None],
        },
        Err(e) => return Err(e.to_string()),
    };
    if saved.settings != path {
        return Err("saved routing settings belong to a different settings file".into());
    }
    Ok(saved)
}

fn keys() -> [(&'static str, &'static str); 2] {
    [(CLAUDE_KEY, "claude-router"), (CODEX_KEY, "codex-router")]
}

pub fn enable(path: &Path, bin: &Path) -> Result<(), String> {
    let _guard = lock::Lock::acquire(&state())?;
    let mut saved = load(path)?;
    for (i, (key, router)) in keys().into_iter().enumerate() {
        let ours = bin.join(router).to_string_lossy().into_owned();
        let line = settings::key_line(path, key)?;
        if settings::get_key(path, key).as_deref() != Some(ours.as_str()) {
            saved.previous[i] = line;
        }
    }
    let body = serde_json::to_string(&saved).map_err(|e| e.to_string())?;
    lock::write_atomic(&state(), &body)?;
    for (key, router) in keys() {
        settings::set_key(path, key, &bin.join(router).to_string_lossy())?;
    }
    Ok(())
}

pub fn disable(path: &Path, bin: &Path) -> Result<(), String> {
    let _guard = lock::Lock::acquire(&state())?;
    let saved = load(path)?;
    for (i, (key, router)) in keys().into_iter().enumerate() {
        let ours = bin.join(router).to_string_lossy().into_owned();
        let _ = settings::key_line(path, key)?;
        if settings::get_key(path, key).as_deref() != Some(ours.as_str()) {
            continue;
        }
        match &saved.previous[i] {
            Some(line) => settings::set_line(path, key, line)?,
            None => settings::unset_key(path, key)?,
        }
    }
    match std::fs::remove_file(state()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
