//! Electron copy patching and integrity-aware archive handling.

mod archive;
mod bundle;
mod data_path;
mod identity;
mod mode;
mod native_keychain;
mod native_keychain_layout;
mod runner;
mod scope;
mod scripts;
mod shared_layout;

#[cfg(test)]
mod lock_probe;
#[cfg(test)]
mod shared_probe;

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::{devapp, patch};
use archive::Archive;

pub use bundle::{build, rebuild};
pub(crate) use bundle::{ensure_stopped, stage_copy};
pub(crate) use data_path::readable as readable_database;
pub(crate) use mode::{current_mode, select_mode, DataMode};
pub use scope::{copy_database, isolated_scope, native_identifier, scoped_identifier};
pub(crate) use scripts::patch_scripts;

const HTML: &str = "frontend/index.html";
const MAIN: &str = "main.cjs";
const PRELOAD: &str = "preload.cjs";
const PANEL: &str = "frontend/hats-panel.js";
const GUARD: &str = "frontend/hats-guard.js";
const TAGS: &str =
    "<script src=\"/hats-guard.js\"></script>\n<script defer src=\"/hats-panel.js\"></script>\n";

pub fn is_app(app: &Path) -> bool {
    archive_path(app).is_file()
}

fn archive_path(app: &Path) -> PathBuf {
    app.join("Contents/Resources/app.asar")
}

fn plist_path(app: &Path) -> PathBuf {
    app.join("Contents/Info.plist")
}

const HASH_KEY: &str = "ElectronAsarIntegrity:Resources/app.asar:hash";

fn open_checked(app: &Path) -> Result<Archive, String> {
    let archive = Archive::open(&archive_path(app))?;
    let expected = devapp::plist_get(&plist_path(app), HASH_KEY)
        .ok_or("missing ASAR integrity in Info.plist")?;
    if archive.original_hash()? != expected {
        return Err("ASAR header hash does not match Info.plist".into());
    }
    Ok(archive)
}

fn save(app: &Path, archive: &Archive) -> Result<(), String> {
    let (data, hash) = archive.encode()?;
    crate::lock::write_atomic_bytes(&archive_path(app), &data)?;
    devapp::plist_set(&plist_path(app), HASH_KEY, &hash)
}

fn backup_key(app: &Path) -> Result<String, String> {
    let full = if app.exists() {
        app.canonicalize().map_err(|e| e.to_string())?
    } else {
        let parent = app.parent().ok_or("copy must have a parent directory")?;
        let name = app.file_name().ok_or("copy must have a name")?;
        parent.canonicalize().map_err(|e| e.to_string())?.join(name)
    };
    archive::sha256(full.as_os_str().as_encoded_bytes())
}

/// New copy identities include the vendor archive hash. A failed rebuild must
/// not replace the pristine backup needed by the previous working copy.
fn backup_path(app: &Path, archive: &Archive) -> Result<PathBuf, String> {
    let hash = backup_key(app)?;
    let version = archive::sha256(archive.text(MAIN)?.as_bytes())?;
    Ok(patch::dirs_accounts_root()
        .join("ui-patch-backups")
        .join(format!("{hash}-{version}.asar.orig")))
}

fn existing_backup(app: &Path, archive: &Archive) -> Result<PathBuf, String> {
    let path = backup_path(app, archive)?;
    if path.is_file() {
        return Ok(path);
    }
    let hash = backup_key(app)?;
    Ok(patch::dirs_accounts_root()
        .join("ui-patch-backups")
        .join(format!("{hash}.asar.orig")))
}

fn install_panel(archive: &mut Archive) -> Result<(), String> {
    archive.verify(MAIN)?;
    archive.verify(PRELOAD)?;
    if !archive
        .text(PRELOAD)?
        .contains("__CONDUCTOR_DESKTOP_INTERNALS__")
    {
        return Err("unknown Electron desktop bridge; no changes made".into());
    }
    let html = archive.text(HTML)?;
    if html.contains("/hats-panel.js") || html.matches("</head>").count() != 1 {
        return Err("unexpected renderer document; no changes made".into());
    }
    let entry = patch::pick_entry(&html)?;
    archive.verify(&format!("frontend/{}", entry.trim_start_matches('/')))?;
    archive.insert(PANEL, patch::PANEL.as_bytes())?;
    archive.insert(GUARD, patch::GUARD.as_bytes())?;
    let meta = if mode::from_main(&archive.text(MAIN)?) == mode::DataMode::Shared {
        mode::SHARED_META
    } else {
        ""
    };
    archive.replace(
        HTML,
        html.replace("</head>", &format!("{meta}{TAGS}</head>"))
            .as_bytes(),
    )?;
    Ok(())
}

fn copy_only(app: &Path) -> Result<(), String> {
    crate::guard(app, false)?;
    if app.is_symlink() {
        return Err("refusing to patch a symlinked Electron bundle".into());
    }
    if devapp::bundle_id(app).as_deref() != Some(identity::COPY_ID) {
        return Err(
            "Electron patching requires an isolated Hats copy; run hats dev-app first".into(),
        );
    }
    mode::verify(app, &open_checked(app)?.text(MAIN)?).map(|_| ())
}

fn pristine_for_patch(app: &Path) -> Result<Archive, String> {
    let current = open_checked(app)?;
    let original = if is_patched(&current.text(HTML)?) {
        let pristine = Archive::open(&existing_backup(app, &current)?)?;
        if pristine.text("package.json")? != current.text("package.json")?
            || pristine.text(MAIN)? != current.text(MAIN)?
        {
            return Err("stale Electron backup; run hats repatch to rebuild the copy".into());
        }
        pristine.verify(HTML)?;
        pristine.verify(MAIN)?;
        pristine.verify(PRELOAD)?;
        if is_patched(&pristine.text(HTML)?) {
            return Err("Electron backup is already patched".into());
        }
        pristine
    } else {
        crate::lock::write_atomic_bytes(
            &backup_path(app, &current)?,
            &std::fs::read(archive_path(app)).map_err(|e| e.to_string())?,
        )?;
        current
    };
    Ok(original)
}

fn is_patched(html: &str) -> bool {
    html.contains("/hats-panel.js") || html.contains(scripts::MARKER)
}

pub fn patch(app: &Path) -> Result<(), String> {
    copy_only(app)?;
    bundle::ensure_stopped(app)?;
    let mut next = pristine_for_patch(app)?;
    install_panel(&mut next)?;
    bundle::transaction(app, |staged| {
        save(staged, &next)?;
        crate::sign::resign_electron_outer(staged)?;
        verify(staged)
    })?;
    devapp::register(app);
    println!("    Electron panel installed; archive and signature valid");
    Ok(())
}

pub fn revert(app: &Path) -> Result<(), String> {
    copy_only(app)?;
    bundle::ensure_stopped(app)?;
    let current = open_checked(app)?;
    let pristine = Archive::open(&existing_backup(app, &current)?)?;
    pristine.verify(HTML)?;
    pristine.verify(MAIN)?;
    pristine.verify(PRELOAD)?;
    if pristine.text("package.json")? != current.text("package.json")?
        || pristine.text(MAIN)? != current.text(MAIN)?
        || is_patched(&pristine.text(HTML)?)
    {
        return Err("invalid or stale Electron backup".into());
    }
    bundle::transaction(app, |staged| {
        save(staged, &pristine)?;
        crate::sign::resign_electron_outer(staged)?;
        open_checked(staged)?.verify(HTML)
    })?;
    devapp::register(app);
    println!("    restored Electron frontend without changing its data mode");
    Ok(())
}

pub fn verify(app: &Path) -> Result<(), String> {
    let archive = open_checked(app)?;
    for entry in [MAIN, PRELOAD, HTML, PANEL, GUARD] {
        archive.verify(entry)?;
    }
    let mode = mode::verify(app, &archive.text(MAIN)?)?;
    let html = archive.text(HTML)?;
    if html.contains(mode::SHARED_META) != (mode == mode::DataMode::Shared)
        || !html.contains(TAGS)
        || !archive.text(PANEL)?.contains(patch::MARKER)
        || devapp::bundle_id(app).as_deref() != Some(identity::COPY_ID)
        || devapp::url_scheme(app).as_deref() != Some("conductor-dev")
    {
        return Err("Electron copy identity or panel verification failed".into());
    }
    crate::sign::verify_electron(app)?;
    println!("    Electron identity, ASAR SHA-256 hashes and signature valid");
    println!("    data mode: {}", mode.name());
    Ok(())
}

/// Verify the installed bundle and its extracted cache without changing either.
pub fn verify_installed(app: &Path) -> Result<(), String> {
    verify(app)?;
    if current_mode(app)? == DataMode::Isolated {
        runner::verify_isolated_cache()?;
    }
    Ok(())
}

pub fn asset_bytes(app: &Path, pattern: &str) -> Result<Vec<u8>, String> {
    let archive = open_checked(app)?;
    let key = archive
        .entries()
        .into_iter()
        .find(|key| key.starts_with("frontend/") && key.contains(pattern))
        .ok_or_else(|| format!("no Electron frontend asset matching {pattern}"))?;
    archive.verify(&key)?;
    Ok(archive.bytes(&key)?.to_vec())
}

pub fn list(app: &Path, pattern: Option<&str>, dump: bool) -> Result<(), String> {
    if dump {
        let data = asset_bytes(app, pattern.ok_or("specify an Electron frontend asset")?)?;
        std::io::stdout()
            .write_all(&data)
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    let archive = open_checked(app)?;
    let mut shown = 0;
    for key in archive.entries() {
        if key.starts_with("frontend/") && pattern.is_none_or(|p| key.contains(p)) {
            println!(
                "{:>10}  /{}",
                archive.bytes(&key)?.len(),
                key.trim_start_matches("frontend/")
            );
            shown += 1;
        }
    }
    println!("{shown} Electron frontend assets");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_identity_has_a_distinct_identifier() {
        assert_ne!(identity::COPY_ID, "com.conductor.app");
        assert!(identity::COPY_ID.starts_with("com.conductor.app."));
    }
}
