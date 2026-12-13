//! Bind shared-mode phone access to one running patched native server.
//!
//! The stock database path alone is not sufficient: the unmodified app can
//! reopen that same file after Hats quits. Never grant its subsequent session
//! to a phone paired with a previous shared-mode launch.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Owner {
    pid: u32,
    started: String,
    executable: PathBuf,
}

fn ps(pid: u32, field: &str) -> Option<String> {
    let out = Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", field])
        .output()
        .ok()?;
    let value = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !value.is_empty()).then_some(value)
}

pub(crate) fn selected() -> bool {
    std::env::var("CONDUCTOR_HATS_SHARED_DATA").as_deref() == Ok("1")
}

pub(crate) fn owner(db: &Path) -> Option<Owner> {
    if !crate::electron::readable_database(db) {
        return None;
    }
    let out = Command::new("/usr/sbin/lsof")
        .arg("-t")
        .arg(db)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let mut owners = Vec::new();
    for pid in String::from_utf8(out.stdout).ok()?.lines() {
        let Ok(pid) = pid.parse::<u32>() else {
            return None;
        };
        let Some(command) = ps(pid, "comm=") else {
            continue;
        };
        let executable = PathBuf::from(command);
        if executable.file_name().and_then(|name| name.to_str())
            != Some("conductor-native-server")
        {
            continue;
        }
        let app = executable
            .parent()?
            .parent()?
            .parent()?;
        if crate::devapp::bundle_id(app).as_deref() != Some("com.conductor.app.hats") {
            return None;
        }
        owners.push(Owner {
            pid,
            started: ps(pid, "lstart=")?,
            executable,
        });
    }
    if owners.len() == 1 {
        owners.pop()
    } else {
        None
    }
}
