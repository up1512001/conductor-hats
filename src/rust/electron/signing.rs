//! Re-sign Electron code inside out, retaining its existing entitlements and flags.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::{is_mach_o, run};
use crate::devapp;

fn sign_existing(path: &Path) -> Result<(), String> {
    run(
        "codesign",
        &[
            "--force",
            "--sign",
            "-",
            "--preserve-metadata=entitlements,flags",
            &path.to_string_lossy(),
        ],
    )
    .map(|_| ())
    .map_err(|e| format!("{}: {e}", path.display()))
}

fn collect(
    root: &Path,
    files: &mut Vec<PathBuf>,
    bundles: &mut Vec<PathBuf>,
) -> Result<(), String> {
    for entry in std::fs::read_dir(root).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        let path = entry.path();
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            collect(&path, files, bundles)?;
            if path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| matches!(s, "app" | "framework" | "xpc" | "appex" | "bundle"))
                && (path.join("Contents/Info.plist").is_file()
                    || path.join("Resources/Info.plist").is_file())
            {
                bundles.push(path);
            }
        } else if kind.is_file() && is_mach_o(&path) {
            files.push(path);
        }
    }
    Ok(())
}

fn required_entitlements(app: &Path) -> Result<(), String> {
    let out = Command::new("codesign")
        .args(["-d", "--entitlements", "-", "--xml"])
        .arg(app)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success()
        || !String::from_utf8_lossy(&out.stdout).contains("com.apple.security.cs.allow-jit")
    {
        return Err(format!(
            "{} is missing its original JIT entitlement",
            app.display()
        ));
    }
    Ok(())
}

/// Match the actual helper names Electron's native startup resolves.
pub fn verify_electron_helpers(app: &Path) -> Result<(), String> {
    let plist = app.join("Contents/Info.plist");
    let name = devapp::plist_get(&plist, "CFBundleName").ok_or("missing bundle name")?;
    if name.is_empty() || name.contains('/') {
        return Err("invalid Electron bundle name".into());
    }
    for suffix in ["", " (Renderer)", " (GPU)", " (Plugin)"] {
        let helper_name = format!("{name} Helper{suffix}");
        let helper = app
            .join("Contents/Frameworks")
            .join(format!("{helper_name}.app"));
        if !helper.join("Contents/MacOS").join(&helper_name).is_file() {
            return Err(format!("Electron helper executable missing: {helper_name}"));
        }
    }
    Ok(())
}

pub fn verify_electron(app: &Path) -> Result<(), String> {
    verify_electron_helpers(app)?;
    run(
        "codesign",
        &["--verify", "--deep", "--strict", &app.to_string_lossy()],
    )?;
    required_entitlements(app)?;
    let renderer = app.join("Contents/Frameworks/Conductor Helper (Renderer).app");
    if !renderer.is_dir() {
        return Err("Electron renderer helper not found".into());
    }
    required_entitlements(&renderer)
}

/// The vendor's nested signatures are retained for a frontend-only edit.
pub fn resign_electron_outer(app: &Path) -> Result<(), String> {
    sign_existing(app)?;
    let _ = run("xattr", &["-cr", &app.to_string_lossy()]);
    verify_electron(app)
}

/// Re-sign the helpers after changing their identifiers; sign all nested code
/// before sealing the outer application. Never remove Keychain entries.
pub fn resign_electron_bundle(app: &Path, preserve_native: bool) -> Result<(), String> {
    let mut files = Vec::new();
    let mut bundles = Vec::new();
    for subdir in ["Contents/Frameworks", "Contents/Resources"] {
        collect(&app.join(subdir), &mut files, &mut bundles)?;
    }
    let native = app.join("Contents/Resources/conductor-native-server");
    for file in files {
        if preserve_native && file == native {
            crate::sign::verify(&file)?;
        } else {
            sign_existing(&file)?;
        }
    }
    bundles.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for bundle in bundles {
        sign_existing(&bundle)?;
    }
    resign_electron_outer(app)
}
