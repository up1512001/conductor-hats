//! Resolve an explicit GitHub release and verify the ARM64 binary before use.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde::Deserialize;

use super::{Request, Version};

const ARCHIVE: &str = "hats-aarch64-apple-darwin.tar.gz";
const CHECKSUM: &str = "hats-aarch64-apple-darwin.tar.gz.sha256";
const MEMBER: &str = "hats-aarch64-apple-darwin/hats";
const MAX_ARCHIVE: u64 = 64 * 1024 * 1024;
const MAX_CHECKSUM: u64 = 4096;

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

fn output(cmd: &mut Command) -> Result<Output, String> {
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "{}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out)
}

fn curl(limit: u64) -> Command {
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args([
        "-q",
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "10",
        "--max-time",
        "180",
        "--max-filesize",
        &limit.to_string(),
    ]);
    cmd
}

fn select(release: Release, request: &Request) -> Result<Version, String> {
    let version = Version::parse(&release.tag_name)?;
    if release.tag_name != version.tag || release.draft {
        return Err("release is a draft or has an unsupported version tag".into());
    }
    match request {
        Request::Latest if release.prerelease || version.prerelease => {
            return Err("latest stable endpoint returned a prerelease".into());
        }
        Request::Exact(want) if &version != want => {
            return Err("GitHub returned a different version than requested".into());
        }
        _ => {}
    }
    for (name, limit) in [(ARCHIVE, MAX_ARCHIVE), (CHECKSUM, MAX_CHECKSUM)] {
        let mut matches = release.assets.iter().filter(|a| a.name == name);
        if !matches.next().is_some_and(|a| a.size > 0 && a.size <= limit)
            || matches.next().is_some()
        {
            return Err(format!(
                "release {} lacks a valid {name}; nothing installed",
                version.tag
            ));
        }
    }
    Ok(version)
}

pub(super) fn resolve(repo: &str, request: &Request) -> Result<Version, String> {
    let endpoint = match request {
        Request::Latest => format!("repos/{repo}/releases/latest"),
        Request::Exact(version) => format!("repos/{repo}/releases/tags/{}", version.tag),
    };
    let url = format!("https://api.github.com/{endpoint}");
    let data = output(curl(1024 * 1024).arg(&url)).or_else(|_| {
        output(Command::new("gh").args(["api", &endpoint]))
            .map_err(|e| format!("cannot read release metadata; check connection or gh auth login: {e}"))
    })?;
    let release = serde_json::from_slice(&data.stdout)
        .map_err(|e| format!("invalid release metadata: {e}"))?;
    select(release, request)
}

fn fetch(repo: &str, tag: &str, dir: &Path) -> Result<(), String> {
    let base = format!("https://github.com/{repo}/releases/download/{tag}");
    for (name, limit) in [(ARCHIVE, MAX_ARCHIVE), (CHECKSUM, MAX_CHECKSUM)] {
        let path = dir.join(name);
        if output(
            curl(limit)
                .arg("--output")
                .arg(&path)
                .arg(format!("{base}/{name}")),
        )
        .is_err()
        {
            output(
                Command::new("gh")
                    .args([
                        "release", "download", tag, "--repo", repo, "--pattern", ARCHIVE,
                        "--pattern", CHECKSUM, "--clobber", "--dir",
                    ])
                    .arg(dir),
            )
            .map_err(|e| format!("cannot download {tag}; check release assets or gh auth login: {e}"))?;
            break;
        }
    }
    Ok(())
}

fn checked_size(path: &Path, limit: u64) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > limit {
        return Err(format!("invalid release file: {}", path.display()));
    }
    Ok(())
}

fn checksum_record(body: &str) -> Result<&str, String> {
    let mut fields = body.split_whitespace();
    let hash = fields.next().unwrap_or_default();
    let name = fields.next().unwrap_or_default();
    if hash.len() != 64
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
        || name.strip_prefix('*').unwrap_or(name) != ARCHIVE
        || fields.next().is_some()
    {
        return Err("invalid SHA-256 checksum record".into());
    }
    Ok(hash)
}

fn verify_checksum(archive: &Path) -> Result<(), String> {
    let checksum = archive.with_file_name(CHECKSUM);
    checked_size(archive, MAX_ARCHIVE)?;
    checked_size(&checksum, MAX_CHECKSUM)?;
    let body = std::fs::read_to_string(checksum).map_err(|e| e.to_string())?;
    let expected = checksum_record(&body)?;
    let calculated = output(Command::new("/usr/bin/shasum").args(["-a", "256"]).arg(archive))?;
    let text = String::from_utf8_lossy(&calculated.stdout);
    let actual = text.split_whitespace().next().unwrap_or_default();
    if !actual.eq_ignore_ascii_case(expected) {
        return Err("release checksum mismatch; nothing installed".into());
    }
    Ok(())
}

pub(super) fn binary_version(path: &Path) -> Result<Version, String> {
    let out = output(Command::new(path).arg("version"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid binary name")?;
    let version = text
        .trim()
        .strip_prefix(&format!("{name} "))
        .ok_or("binary did not report a Hats version")?;
    Version::parse(version)
}

pub(super) fn unpack_verified(
    archive: &Path,
    version: &Version,
    dir: &Path,
) -> Result<PathBuf, String> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    verify_checksum(archive)?;
    let binary = dir.join("hats");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o700)
        .open(&binary)
        .map_err(|e| e.to_string())?;
    let result = Command::new("/usr/bin/tar")
        .arg("-xOf")
        .arg(archive)
        .arg(MEMBER)
        .stdout(Stdio::from(file))
        .output()
        .map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err("release archive does not contain the Hats binary".into());
    }
    checked_size(&binary, MAX_ARCHIVE)?;
    let macho = crate::macho::MachO::open(&binary)?;
    if macho.data.get(4..8) != Some(&[0x0c, 0x00, 0x00, 0x01]) {
        return Err("downloaded Hats binary is not ARM64".into());
    }
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    if binary_version(&binary)? != *version {
        return Err("downloaded Hats binary does not match the requested release".into());
    }
    Ok(binary)
}

pub(super) fn download(repo: &str, version: &Version, dir: &Path) -> Result<PathBuf, String> {
    fetch(repo, &version.tag, dir)?;
    unpack_verified(&dir.join(ARCHIVE), version, dir)
}

#[cfg(test)]
mod tests {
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
    }

    #[test]
    fn checksum_rejects_other_files_and_multiple_records() {
        let hash = "a".repeat(64);
        assert_eq!(checksum_record(&format!("{hash}  {ARCHIVE}\n")).unwrap(), hash);
        assert!(checksum_record(&format!("{hash}  ../other\n")).is_err());
        assert!(checksum_record(&format!("{hash}  {ARCHIVE}\n{hash}  other\n")).is_err());
        assert!(checksum_record(&format!("abc  {ARCHIVE}\n")).is_err());
    }

    #[test]
    fn refuses_tampered_archive_before_extraction() {
        let dir = super::super::install::Scratch::new(&std::env::temp_dir()).unwrap();
        let archive = dir.path().join(ARCHIVE);
        std::fs::write(&archive, b"tampered").unwrap();
        std::fs::write(dir.path().join(CHECKSUM), format!("{}  {ARCHIVE}\n", "0".repeat(64)))
            .unwrap();
        let version = Version::parse("0.8.0-beta").unwrap();
        assert!(unpack_verified(&archive, &version, dir.path()).is_err());
        assert!(!dir.path().join("hats").exists());
    }
}
