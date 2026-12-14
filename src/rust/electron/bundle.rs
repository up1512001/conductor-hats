//! Stage copies and changes outside the live bundle; restore on replacement failure.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::{identity, mode, native_keychain, open_checked, runner, save, shared_layout, MAIN};
use crate::{devapp, sign};

struct Stage(PathBuf, std::cell::Cell<bool>);

impl Stage {
    fn new(app: &Path) -> Result<Self, String> {
        let parent = app.parent().ok_or("copy must have a parent directory")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        for n in 0..64 {
            let dir = parent.join(format!(".hats-electron-{}-{n}", std::process::id()));
            match std::fs::create_dir(&dir) {
                Ok(()) => return Ok(Self(dir, std::cell::Cell::new(true))),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("could not stage the Electron copy".into())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if self.1.get() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

fn copy(src: &Path, dst: &Path) -> Result<(), String> {
    if !Command::new("ditto")
        .arg(src)
        .arg(dst)
        .status()
        .map_err(|e| e.to_string())?
        .success()
    {
        return Err("copying the Electron bundle failed".into());
    }
    Ok(())
}

pub fn ensure_stopped(app: &Path) -> Result<(), String> {
    if !app.exists() {
        return Ok(());
    }
    let root = app.canonicalize().map_err(|e| e.to_string())?;
    let prefix = format!("{}/Contents/", root.display());
    let out = Command::new("ps")
        .args(["-ax", "-o", "comm="])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("cannot verify that the Electron copy is stopped".into());
    }
    if String::from_utf8_lossy(&out.stdout)
        .lines()
        .any(|line| line.trim_start().starts_with(&prefix))
    {
        return Err("quit the Electron development copy before changing it".into());
    }
    Ok(())
}

fn swap(stage: &Stage, staged: &Path, dst: &Path) -> Result<(), String> {
    let old = stage.0.join("previous.app");
    if dst.exists() {
        std::fs::rename(dst, &old).map_err(|e| e.to_string())?;
    }
    if let Err(error) = std::fs::rename(staged, dst) {
        if old.exists() {
            if let Err(restore) = std::fs::rename(&old, dst) {
                let location = old.display().to_string();
                stage.1.set(false);
                return Err(format!("replacement failed: {error}; restore failed: {restore}; previous copy at {location}"));
            }
        }
        return Err(error.to_string());
    }
    Ok(())
}

pub fn transaction(
    app: &Path,
    change: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    stage_copy(app, app, change)
}

/// Stage a replacement from a separate source before swapping the destination.
pub(crate) fn stage_copy(
    src: &Path,
    dst: &Path,
    change: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let stage = Stage::new(dst)?;
    let staged = stage.0.join("Conductor Dev.app");
    copy(src, &staged)?;
    change(&staged)?;
    ensure_stopped(dst)?;
    swap(&stage, &staged, dst)
}

pub fn build(opts: &devapp::Options) -> Result<(), String> {
    build_inner(opts, false)
}

/// Prepare and verify the replacement, including its panel, before swapping.
pub fn rebuild(opts: &devapp::Options) -> Result<(), String> {
    build_inner(opts, true)
}

fn build_inner(opts: &devapp::Options, with_panel: bool) -> Result<(), String> {
    let src = opts.src.canonicalize().map_err(|e| e.to_string())?;
    if devapp::bundle_id(&src).as_deref() != Some("com.conductor.app") {
        return Err("Electron source must be the original production Conductor".into());
    }
    if opts.id != crate::DEV_ID && opts.id != identity::COPY_ID {
        return Err(format!(
            "Electron copies use the supported identifier {}",
            identity::COPY_ID
        ));
    }
    if opts.dst.is_symlink()
        || opts.dst == src
        || opts
            .dst
            .canonicalize()
            .is_ok_and(|p| p.starts_with(&src) || src.starts_with(&p))
        || opts
            .dst
            .parent()
            .and_then(|p| p.canonicalize().ok())
            .is_some_and(|p| p.starts_with(&src))
    {
        return Err("refusing to copy Conductor onto itself or a symlink".into());
    }
    if opts.dst.exists()
        && (!opts.force
            || !matches!(
                devapp::bundle_id(&opts.dst).as_deref(),
                Some(crate::DEV_ID | identity::COPY_ID)
            ))
    {
        return Err("destination exists; --force may replace only a non-production copy".into());
    }
    ensure_stopped(&opts.dst)?;
    sign::verify(&src)?;
    runner::verify(&src)?;
    let mut archive = open_checked(&src)?;
    let source_hash = archive.original_hash()?;
    let shared = opts.mode == mode::DataMode::Shared;
    if shared {
        shared_layout::prepare(&src)?;
    }
    let main = identity::rewrite(&archive.text(MAIN)?)?;
    let main = if shared {
        shared_layout::rewrite(&main, &src)?
    } else {
        main
    };
    let main = format!("{main}\nconst __hatsSourceAsarHash = {source_hash:?};\n");
    archive.replace(MAIN, main.as_bytes())?;
    let stage = Stage::new(&opts.dst)?;
    let staged = stage.0.join("Conductor Dev.app");
    copy(&src, &staged)?;
    let plist = staged.join("Contents/Info.plist");
    devapp::plist_set(&plist, "CFBundleIdentifier", identity::COPY_ID)?;
    /* Electron's native startup looks up helpers using the original bundle
     * name before main.cjs runs. Keep both vendor name fields and the helper
     * executable names intact; the isolated identifier and .app path distinguish
     * the copy. */
    sign::verify_electron_helpers(&staged)?;
    devapp::claim_scheme(&staged)?;
    let frameworks = staged.join("Contents/Frameworks");
    for entry in std::fs::read_dir(frameworks).map_err(|e| e.to_string())? {
        let helper = entry.map_err(|e| e.to_string())?.path();
        if helper.extension().is_some_and(|s| s == "app") {
            let id = devapp::bundle_id(&helper).ok_or("missing Electron helper identifier")?;
            let suffix = id
                .strip_prefix("com.conductor.app.")
                .ok_or("unknown helper identifier")?;
            devapp::plist_set(
                &helper.join("Contents/Info.plist"),
                "CFBundleIdentifier",
                &format!("{}.{suffix}", identity::COPY_ID),
            )?;
        }
    }
    let backup = if with_panel {
        let path = super::backup_path(&opts.dst, &archive)?;
        let (bytes, _) = archive.encode()?;
        super::install_panel(&mut archive)?;
        Some((path, bytes))
    } else {
        None
    };
    save(&staged, &archive)?;
    if !shared {
        native_keychain::rewrite(&staged)?;
    }
    sign::resign_electron_bundle(&staged, shared)?;
    let checked = open_checked(&staged)?;
    checked.verify(MAIN)?;
    mode::verify(&staged, &checked.text(MAIN)?)?;
    if let Some((path, bytes)) = backup {
        super::verify(&staged)?;
        crate::lock::write_atomic_bytes(&path, &bytes)?;
    }
    ensure_stopped(&opts.dst)?;
    if shared {
        shared_layout::prepare(&src)?;
    } else {
        runner::repair_isolated_cache(&staged)?;
    }
    swap(&stage, &staged, &opts.dst)?;
    devapp::register(&opts.dst);
    println!("Electron development copy: {}", opts.dst.display());
    println!("Application identifier: {}", identity::COPY_ID);
    println!("Data mode: {}", opts.mode.name());
    if shared {
        println!("Shared mode uses your existing live Conductor data. Quit stock before opening the copy.");
        println!("Back up your data first. Changes made in shared mode also affect stock.");
    }
    Ok(())
}
