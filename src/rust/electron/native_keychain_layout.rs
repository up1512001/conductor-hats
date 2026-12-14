//! Pure byte-layout checks for the isolated native service namespace.
//!
//! Shared by the macOS copy builder and portable regression tests; this
//! module performs no file I/O or Keychain operations.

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

pub(crate) fn isolated(data: &[u8]) -> bool {
    count(data, ISOLATED_TABLE) == 1
        && count(data, STOCK_SETTINGS) == 0
        && count(data, STOCK_SECRETS) == 0
}

pub(crate) fn rewrite_table(data: &mut [u8]) -> Result<(), String> {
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
