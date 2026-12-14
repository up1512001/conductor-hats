//! Isolate the pinned native server's settings and secrets service namespaces.
//!
//! The vendor's app identifier environment variable controls data paths, but
//! its encoded Keychain service templates have their own fixed identifier.
//! Change only the two verified templates in a staged isolated copy. Never
//! read, delete, copy, unlock or alter any Keychain item.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::archive::sha256;

pub(super) const VENDOR_HASH: &str =
    "2966b389a4fc1e396da677082cf196cdd42008e724fe896fe25dd11269b2687e";
const NATIVE: &str = "Contents/Resources/conductor-native-server";
const STOCK_SETTINGS: &[u8] = b"\x12com.conductor.app.\xc0\x09.settings\0";
const STOCK_SECRETS: &[u8] = b"\x12com.conductor.app.\xc0\x08.secrets\0";
const STOCK_TABLE: &[u8] =
    b"\x12com.conductor.app.\xc0\x09.settings\0\x12com.conductor.app.\xc0\x08.secrets\0";
const ISOLATED_TABLE: &[u8] =
    b"\x12com.conductor.hat.\xc0\x09.settings\0\x12com.conductor.hat.\xc0\x08.secrets\0";

fn count(data: &[u8], needle: &[u8]) -> usize {
    data.windows(needle.len())
        .filter(|window| *window == needle)
        .count()
}

fn isolated(data: &[u8]) -> bool {
    count(data, ISOLATED_TABLE) == 1
        && count(data, STOCK_SETTINGS) == 0
        && count(data, STOCK_SECRETS) == 0
}

fn rewrite_table(data: &mut [u8]) -> Result<(), String> {
    if STOCK_TABLE.len() != ISOLATED_TABLE.len()
        || count(data, STOCK_TABLE) != 1
        || count(data, STOCK_SETTINGS) != 1
        || count(data, STOCK_SECRETS) != 1
        || count(data, ISOLATED_TABLE) != 0
    {
        return Err("unrecognized native Keychain service layout".into());
    }
    let at = data
        .windows(STOCK_TABLE.len())
        .position(|window| window == STOCK_TABLE)
        .ok_or("missing native Keychain service layout")?;
    data[at..at + STOCK_TABLE.len()].copy_from_slice(ISOLATED_TABLE);
    Ok(())
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolates_both_services_without_changing_any_other_bytes() {
        let mut bytes = b"com.conductor.app\0prefix".to_vec();
        bytes.extend_from_slice(STOCK_TABLE);
        bytes.extend_from_slice(b"suffix\0com.conductor.app");
        let mut expected = b"com.conductor.app\0prefix".to_vec();
        expected.extend_from_slice(ISOLATED_TABLE);
        expected.extend_from_slice(b"suffix\0com.conductor.app");
        assert!(!isolated(&bytes));
        rewrite_table(&mut bytes).unwrap();
        assert_eq!(bytes, expected);
        assert!(isolated(&bytes));
        assert!(rewrite_table(&mut bytes).is_err());
    }

    #[test]
    fn refuses_unknown_duplicate_and_partial_layouts_without_writing() {
        let duplicate = [STOCK_TABLE, STOCK_TABLE].concat();
        let extra = [STOCK_TABLE, STOCK_SECRETS].concat();
        let mixed = [STOCK_SETTINGS, &ISOLATED_TABLE[STOCK_SETTINGS.len()..]].concat();
        for original in [b"unknown".to_vec(), duplicate, extra, mixed] {
            let mut data = original.clone();
            assert!(rewrite_table(&mut data).is_err());
            assert_eq!(data, original);
            assert!(!isolated(&data));
        }
    }
}
