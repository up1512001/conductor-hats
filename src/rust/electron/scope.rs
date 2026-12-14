//! Select the native data source without crossing application databases.

use std::path::PathBuf;

use super::identity;

/// The native server identifies the data source for CLI calls and agents.
/// A terminal mobile listener also carries the exact database it adopted.
pub fn native_identifier() -> Option<&'static str> {
    match std::env::var("CONDUCTOR_APP_IDENTIFIER").as_deref() {
        Ok(identity::COPY_ID) => Some(identity::COPY_ID),
        Ok("com.conductor.app") => Some("com.conductor.app"),
        _ => None,
    }
}

pub fn scoped_identifier() -> Option<&'static str> {
    native_identifier().or_else(|| {
        let db = std::env::var_os("CONDUCTOR_DB").map(PathBuf::from)?;
        [identity::COPY_ID, "com.conductor.app"]
            .into_iter()
            .find(|id| db == data_dir(id).join("conductor.db"))
    })
}

fn data_dir(id: &str) -> PathBuf {
    crate::paths::home()
        .join("Library/Application Support")
        .join(id)
}

pub fn copy_database() -> Option<PathBuf> {
    scoped_identifier().map(|id| data_dir(id).join("conductor.db"))
}

pub fn isolated_scope() -> bool {
    scoped_identifier() == Some(identity::COPY_ID)
}
