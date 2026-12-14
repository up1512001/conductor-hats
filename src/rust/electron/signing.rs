//! Re-sign Electron code inside out, retaining its existing entitlements and flags.

use std::path::{Path, PathBuf};
use super::{is_mach_o, run, Scratch};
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

const LIBRARY_VALIDATION: &str = "com.apple.security.cs.disable-library-validation";
const JIT: &str = "com.apple.security.cs.allow-jit";

fn entitlements_xml(app: &Path) -> Result<Vec<u8>, String> {
    run(
        "codesign",
        &["-d", "--entitlements", "-", "--xml", &app.to_string_lossy()],
    )
}

fn entitlement_enabled(xml: &[u8], key: &str) -> bool {
    let compact: String = String::from_utf8_lossy(xml)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    compact.contains(&format!("<key>{key}</key><true/>"))
        || compact.contains(&format!("<key>{key}</key><true></true>"))
}

/// Preserve hardened runtime and every existing entitlement, adding only
/// the library-loading exception needed by locally ad-hoc signed Electron apps.
fn sign_process(app: &Path) -> Result<(), String> {
    let original = entitlements_xml(app)?;
    if entitlement_enabled(&original, LIBRARY_VALIDATION) {
        return sign_existing(app);
    }
    let scratch = Scratch::new()?;
    let plist = scratch.0.join("electron.plist");
    let empty = b"<?xml version=\"1.0\"?><plist version=\"1.0\"><dict/></plist>";
    let bytes = if original.is_empty() {
        empty.as_slice()
    } else {
        original.as_slice()
    };
    std::fs::write(&plist, bytes).map_err(|e| e.to_string())?;
    let file = plist.to_string_lossy();
    let _ = run(
        "/usr/libexec/PlistBuddy",
        &["-c", &format!("Delete :{LIBRARY_VALIDATION}"), &file],
    );
    run(
        "/usr/libexec/PlistBuddy",
        &["-c", &format!("Add :{LIBRARY_VALIDATION} bool true"), &file],
    )?;
    run(
        "codesign",
        &[
            "--force",
            "--sign",
            "-",
            "--preserve-metadata=flags",
            "--entitlements",
            &file,
            &app.to_string_lossy(),
        ],
    )?;
    Ok(())
}

fn verify_process(app: &Path, jit: bool) -> Result<(), String> {
    let xml = entitlements_xml(app)?;
    if !entitlement_enabled(&xml, LIBRARY_VALIDATION) {
        return Err(format!(
            "{} is missing its ad-hoc library validation exception; run hats repatch",
            app.display()
        ));
    }
    if jit && !entitlement_enabled(&xml, JIT) {
        return Err(format!(
            "{} is missing its original JIT entitlement",
            app.display()
        ));
    }
    Ok(())
}

/// Direct framework helper apps are independent Electron loading processes.
fn helper_apps(app: &Path) -> Result<Vec<PathBuf>, String> {
    let mut helpers = Vec::new();
    for entry in std::fs::read_dir(app.join("Contents/Frameworks")).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().is_some_and(|s| s == "app") {
            if !entry.file_type().map_err(|e| e.to_string())?.is_dir() {
                return Err(format!("unsafe Electron helper: {}", path.display()));
            }
            helpers.push(path);
        }
    }
    helpers.sort();
    Ok(helpers)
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
    verify_process(app, true)?;
    for helper in helper_apps(app)? {
        let renderer = helper
            .file_stem()
            .is_some_and(|s| s.to_string_lossy().ends_with(" (Renderer)"));
        verify_process(&helper, renderer)?;
    }
    Ok(())
}

/// Re-sign only the outer copy and helpers that need the ad-hoc exception.
/// The framework and native executable signatures are left alone here.
pub fn resign_electron_outer(app: &Path) -> Result<(), String> {
    if devapp::bundle_id(app).as_deref() != Some("com.conductor.app.hats") {
        return Err("refusing to re-sign a non-Hats Electron application".into());
    }
    verify_electron_helpers(app)?;
    for helper in helper_apps(app)? {
        if !entitlement_enabled(&entitlements_xml(&helper)?, LIBRARY_VALIDATION) {
            sign_process(&helper)?;
        }
    }
    sign_process(app)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_boolean_true_not_just_the_entitlement_name() {
        let xml = |value: &str| {
            format!("<dict><key>{LIBRARY_VALIDATION}</key>\n{value}</dict>")
        };
        assert!(entitlement_enabled(
            xml("<true />").as_bytes(),
            LIBRARY_VALIDATION
        ));
        for value in ["<false/>", "<string>true</string>", "<integer>1</integer>"] {
            assert!(!entitlement_enabled(
                xml(value).as_bytes(),
                LIBRARY_VALIDATION
            ));
        }
        assert!(!entitlement_enabled(b"<dict/>", LIBRARY_VALIDATION));
    }
}
