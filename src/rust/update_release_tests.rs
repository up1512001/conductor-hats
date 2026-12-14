//! Release selection and archive validation regressions.

use super::*;

fn fixture(tag: &str, prerelease: bool, assets: bool) -> Release {
    Release {
        tag_name: tag.into(),
        draft: false,
        prerelease,
        assets: if assets {
            vec![
                Asset {
                    name: ARCHIVE.into(),
                    size: 1024,
                },
                Asset {
                    name: CHECKSUM.into(),
                    size: 128,
                },
            ]
        } else {
            Vec::new()
        },
    }
}

#[test]
fn latest_requires_stable_release_with_both_assets() {
    assert!(select(fixture("v0.8.0", false, true), &Request::Latest).is_ok());
    assert!(select(fixture("v0.8.0", false, false), &Request::Latest).is_err());
    assert!(select(fixture("v0.8.0-beta", true, true), &Request::Latest).is_err());
}

#[test]
fn exact_version_accepts_beta_but_not_another_tag_or_draft() {
    let request = Request::Exact(Version::parse("0.8.0-beta").unwrap());
    assert!(select(fixture("v0.8.0-beta", true, true), &request).is_ok());
    assert!(select(fixture("v0.8.0", false, true), &request).is_err());
    let mut draft = fixture("v0.8.0-beta", true, true);
    draft.draft = true;
    assert!(select(draft, &request).is_err());
    assert!(select(fixture("v0.8.0-beta", false, true), &request).is_err());
}

#[test]
fn rejects_missing_duplicate_and_oversized_assets() {
    let mut release = fixture("v0.8.0", false, true);
    release.assets.pop();
    assert!(select(release, &Request::Latest).is_err());
    let mut release = fixture("v0.8.0", false, true);
    release.assets.push(Asset {
        name: ARCHIVE.into(),
        size: 1,
    });
    assert!(select(release, &Request::Latest).is_err());
    let mut release = fixture("v0.8.0", false, true);
    release.assets[0].size = MAX_ARCHIVE + 1;
    assert!(select(release, &Request::Latest).is_err());
}

#[test]
fn checksum_rejects_other_files_and_multiple_records() {
    let hash = "a".repeat(64);
    assert_eq!(
        checksum_record(&format!("{hash}  {ARCHIVE}\n")).unwrap(),
        hash
    );
    assert!(checksum_record(&format!("{hash}  ../other\n")).is_err());
    assert!(checksum_record(&format!("{hash}  {ARCHIVE}\n{hash}  other\n")).is_err());
    assert!(checksum_record(&format!("abc  {ARCHIVE}\n")).is_err());
}

#[test]
fn refuses_tampered_archive_before_extraction() {
    let dir = super::super::install::Scratch::new(&std::env::temp_dir()).unwrap();
    let archive = dir.path().join(ARCHIVE);
    std::fs::write(&archive, b"tampered").unwrap();
    std::fs::write(
        dir.path().join(CHECKSUM),
        format!("{}  {ARCHIVE}\n", "0".repeat(64)),
    )
    .unwrap();
    let version = Version::parse("0.8.0-beta").unwrap();
    assert!(unpack_verified(&archive, &version, dir.path()).is_err());
    assert!(!dir.path().join("hats").exists());
}
