//! Isolate the pinned native server's settings and secrets service namespaces.
//!
//! The vendor's app identifier environment variable controls data paths, but
//! its encoded Keychain service templates have their own fixed identifier.
//! Change only the two verified templates in a staged isolated copy. Never
//! read, delete, copy, unlock or alter any Keychain item.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::archive::sha256;
use super::native_keychain_layout::{isolated, rewrite_table};

pub(super) const VENDOR_HASH: &str =
    "2966b389a4fc1e396da677082cf196cdd42008e724fe896fe25dd11269b2687e";
const NATIVE: &str = "Contents/Resources/conductor-native-server";

fn native_path(app: &Path) -> Result<PathBuf, String> {
    let native = app.join(NATIVE);
    let info = std::fs::symlink_metadata(&native).map_err(|e| e.to_string())?;
    let expected = app.canonicalize().map_err(|e| e.to_string())?.join(NATIVE);
    if !info.is_file()
        || info.nlink() != 1
        || native.canonicalize().map_err(|e| e.to_string())? != expected
    {
        return Err("unsafe native server file; refusing Keychain namespace changes".into());
    }
    Ok(native)
}

/// Apply the known same-length encoded substitutions before the copy is signed.
pub(super) fn rewrite(app: &Path) -> Result<(), String> {
    if crate::devapp::bundle_id(app).as_deref() != Some(super::identity::COPY_ID) {
        return Err("refusing to modify a non-Hats native server".into());
    }
    let native = native_path(app)?;
    crate::sign::verify(&native)?;
    let mut data = std::fs::read(&native).map_err(|e| e.to_string())?;
    if sha256(&data)? != VENDOR_HASH {
        return Err(
            "isolated Keychain support requires the pinned ARM64 Conductor 0.105.0 native server"
                .into(),
        );
    }
    rewrite_table(&mut data)?;
    if !isolated(&data) {
        return Err("native Keychain namespace verification failed before signing".into());
    }
    std::fs::write(&native, data).map_err(|e| e.to_string())
}

/// Reject old or partially isolated copies, including ones with valid signatures.
pub(super) fn verify(app: &Path) -> Result<(), String> {
    let native = native_path(app)?;
    let data = std::fs::read(&native).map_err(|e| e.to_string())?;
    if !isolated(&data) {
        return Err("isolated native Keychain namespace missing; quit the copy and run hats repatch --isolated (without --keep-app)".into());
    }
    crate::sign::verify(&native)
}
