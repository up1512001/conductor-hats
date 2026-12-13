//! Dispatch frontend patching without mixing Tauri and Electron archive formats.

use std::path::{Path, PathBuf};

use crate::{args::Args, binary_in, devapp, edit, electron, guard, patch, sign, updater};

/// The pristine copy of the frontend, taken before anything is written to it.
/// The pristine binary every patch starts from.
///
/// Keyed by app name, so after Conductor updates it can hold an older build's
/// binary. Patching from that writes the old binary into the new bundle, beside
/// a sidecar and resources it was never built with, and the window paints
/// black. An unpatched binary is the pristine one by definition, so whenever the
/// copy carries no panel the backup is taken again from it.
fn ensure_backup(binary: &Path, app: &Path) -> Result<PathBuf, String> {
    let backup = patch::backup_path(app);
    if backup.is_file() && patch::carries_panel(binary) == Some(false) {
        std::fs::remove_file(&backup).map_err(|e| format!("{}: {e}", backup.display()))?;
        println!("    backup   retaken, the copy is unpatched");
    }
    if !backup.is_file() {
        if let Some(dir) = backup.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::copy(binary, &backup).map_err(|e| format!("taking a backup: {e}"))?;
        println!("    backup   {}", backup.display());
    }
    Ok(backup)
}

pub(crate) fn cmd_patch_app(app: &Path, i_know: bool) -> Result<(), String> {
    if electron::is_app(app) {
        return electron::patch(app);
    }
    let binary = binary_in(app);
    if !binary.is_file() {
        return Err(format!("no Conductor binary at {}", binary.display()));
    }
    guard(app, i_know)?;

    let backup = ensure_backup(&binary, app)?;
    for report in patch::inject(&binary, &backup)? {
        println!("    target   {}", report.key);
        println!(
            "    {} bytes plain, {} of {} used, {} bytes of headroom left over",
            report.plain, report.now, report.was, report.headroom
        );
    }

    if updater::live(&binary) && devapp::bundle_id(app).as_deref() != Some("com.conductor.app") {
        updater::disable(&binary)?;
    }
    devapp::claim_scheme(app)?;
    sign::resign(app)?;
    devapp::register(app);
    println!("    signature valid");
    Ok(())
}

/// Inject something other than the panel, for working out why a patched copy
/// paints nothing: a no-op script says whether the injection itself is at fault,
/// and a reporter injected into the entry module says what the frontend threw.
pub(crate) fn cmd_patch(args: &Args) -> Result<(), String> {
    let is_electron = electron::is_app(&args.app);
    if args.with_panel && (!is_electron || args.scripts.is_empty()) {
        return Err("--with-panel requires an Electron copy and --script".into());
    }
    if is_electron && !args.scripts.is_empty() {
        return electron::patch_scripts(args);
    }
    if args.scripts.is_empty() {
        return cmd_patch_app(&args.app, args.i_know);
    }
    let binary = binary_in(&args.app);
    if !binary.is_file() {
        return Err(format!("no Conductor binary at {}", binary.display()));
    }
    guard(&args.app, args.i_know)?;

    let mut edits = Vec::new();
    for (key, prepend, path) in &args.scripts {
        let script =
            std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        edits.push(edit::Edit {
            key: key.clone(),
            prepend: *prepend,
            checked: false,
            script,
        });
    }
    let backup = ensure_backup(&binary, &args.app)?;
    let reports = edit::apply(&binary, &backup, &edits)?;
    for (report, edit) in reports.iter().zip(&edits) {
        println!(
            "    {} {} -> {} bytes, {} headroom",
            if edit.prepend {
                "prepended to"
            } else {
                "appended to"
            },
            report.key,
            report.now,
            report.headroom
        );
    }

    sign::resign(&args.app)?;
    println!("    signature valid");
    Ok(())
}

pub(crate) fn cmd_revert(args: &Args) -> Result<(), String> {
    if electron::is_app(&args.app) {
        return electron::revert(&args.app);
    }
    let binary = binary_in(&args.app);
    let backup = patch::backup_path(&args.app);
    if !backup.is_file() {
        return Err(format!("no backup at {}", backup.display()));
    }
    std::fs::copy(&backup, &binary).map_err(|e| format!("restoring: {e}"))?;
    println!("restored {}", binary.display());
    sign::resign(&args.app)?;
    println!("signature valid");
    Ok(())
}
