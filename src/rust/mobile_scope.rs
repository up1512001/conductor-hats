//! Private record of which Conductor app a phone is allowed to mirror.

use std::path::PathBuf;

use crate::{auth, paths, source};

fn path() -> PathBuf {
    paths::accounts_root().join("serve-source")
}

pub fn current() -> Option<source::Source> {
    source::from_key(&paths::first_line(&path())?)
}

pub fn bind(source: &source::Source) -> Result<bool, String> {
    let changed = current().as_ref() != Some(source);
    auth::write_private(&path(), &source.key())?;
    Ok(changed)
}

pub fn matches(source: &source::Source) -> bool {
    paths::first_line(&path()).as_deref() == Some(&source.key()) && source.live()
}

/// A shared session is valid only for its original patched native process.
pub fn listener_valid(source: &source::Source) -> bool {
    !source.shared() || matches(source)
}

/// Confines this process to the Conductor copy the phone is paired with.
///
/// The queue lives under hats' own root and is shared by every Conductor copy on
/// the machine, while `places` reads all of them unless told otherwise. A queue
/// command run without that confinement can therefore resolve a chat in the
/// release app, count a delivery against its database, or hand the panel in one
/// copy an item belonging to the other. Adopting the recorded binding first
/// makes every one of those a lookup that simply finds nothing.
///
/// Not for the pairing commands: those choose which copy to bind, so they have
/// to be able to see a copy that is not the bound one.
pub fn adopt() -> Result<source::Source, String> {
    if std::env::var_os("CONDUCTOR_DB").is_some() {
        if paths::first_line(&path()).is_some_and(|key| key.starts_with("shared:"))
            && crate::electron::scoped_identifier() == Some("com.conductor.app")
            && crate::electron::native_identifier().is_none()
        {
            let bound = current().ok_or("shared-mode pairing expired; pair again from Hats")?;
            std::env::set_var("CONDUCTOR_HATS_SHARED_DATA", "1");
            return Ok(bound);
        }
        let selected = source::active()
            .ok_or("CONDUCTOR_DB does not identify a readable Conductor database")?;
        /* The Electron panel always supplies an explicit database. Unlike an
         * explicit terminal fixture, it must still respect the active pairing. */
        if (crate::electron::native_identifier().is_some() || selected.shared())
            && !matches(&selected)
        {
            return Err("mobile access is not paired with this Electron copy".into());
        }
        return Ok(selected);
    }
    let bound = current().ok_or_else(|| {
        String::from(
            "mobile access is not paired with a Conductor app; create a pairing code first",
        )
    })?;
    std::env::set_var("CONDUCTOR_DB", bound.database());
    if bound.shared() {
        std::env::set_var("CONDUCTOR_HATS_SHARED_DATA", "1");
    }
    Ok(bound)
}

pub fn clear() {
    let _ = std::fs::remove_file(path());
}
