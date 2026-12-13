//! Refuse aliases of the Electron database and SQLite sidecars.

use std::os::unix::fs::MetadataExt;
use std::path::Path;

pub(crate) fn readable(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    let id = parent.file_name().and_then(|name| name.to_str());
    if !matches!(id, Some(super::identity::COPY_ID | "com.conductor.app")) {
        return path.is_file();
    }
    let Ok(home) = crate::paths::home().canonicalize() else {
        return false;
    };
    let expected = home.join("Library/Application Support").join(id.unwrap());
    if parent.canonicalize().ok().as_ref() != Some(&expected) {
        return false;
    }
    let Ok(relative) = expected.strip_prefix(&home) else {
        return false;
    };
    let mut current = home;
    for part in relative {
        current.push(part);
        if !std::fs::symlink_metadata(&current).is_ok_and(|meta| meta.is_dir()) {
            return false;
        }
    }
    if !std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && meta.nlink() == 1) {
        return false;
    }
    ["db-wal", "db-shm", "db-journal"]
        .iter()
        .all(|ext| match std::fs::symlink_metadata(path.with_extension(ext)) {
            Ok(meta) => meta.is_file() && meta.nlink() == 1,
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        })
}
