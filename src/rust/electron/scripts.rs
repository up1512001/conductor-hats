//! Diagnostic JavaScript injection into a selected packaged renderer asset.

use std::path::Path;

use super::{bundle, copy_only, install_panel, pristine_for_patch, save, HTML};
use crate::{args::Args, devapp, patch, sign};

pub const MARKER: &str = "<!-- hats-electron-diagnostic -->";

pub fn patch_scripts(args: &Args) -> Result<(), String> {
    let app = &args.app;
    copy_only(app)?;
    bundle::ensure_stopped(app)?;
    let mut archive = pristine_for_patch(app)?;
    if args.with_panel {
        install_panel(&mut archive)?;
    }
    let html = archive.text(HTML)?;
    let entry = patch::pick_entry(&html)?;
    for (asset, prepend, path) in &args.scripts {
        let key = asset.as_deref().unwrap_or(&entry);
        let key = if key.starts_with("frontend/") {
            key.to_string()
        } else {
            format!("frontend/{}", key.trim_start_matches('/'))
        };
        if !key.ends_with(".js") && !key.ends_with(".mjs") {
            return Err("Electron diagnostics can only edit renderer JavaScript".into());
        }
        let original = archive.text(&key)?;
        let script =
            std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let next = if *prepend {
            format!("{script}\n;\n{original}")
        } else {
            format!("{original}\n;\n{script}")
        };
        archive.replace(&key, next.as_bytes())?;
    }
    archive.replace(
        HTML,
        html.replace("</head>", &format!("{MARKER}\n</head>"))
            .as_bytes(),
    )?;
    bundle::transaction(app, |staged: &Path| {
        save(staged, &archive)?;
        sign::resign_electron_outer(staged)?;
        if args.with_panel {
            super::verify(staged)?;
        }
        Ok(())
    })?;
    devapp::register(app);
    println!("    Electron diagnostic script installed");
    Ok(())
}
