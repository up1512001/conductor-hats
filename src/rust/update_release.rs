//! Resolve an explicit GitHub release and verify the ARM64 binary before use.

use std::io::Read;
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
        "--retry",
        "2",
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
    if release.tag_name != version.tag || release.draft || release.prerelease != version.prerelease
    {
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
        if !matches
            .next()
            .is_some_and(|a| a.size > 0 && a.size <= limit)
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
        output(Command::new("gh").args(["api", "--hostname", "github.com", &endpoint])).map_err(
            |e| format!("cannot read release metadata; check connection or gh auth login: {e}"),
        )
    })?;
    if data.stdout.len() > 1024 * 1024 {
        return Err("release metadata exceeds the size limit".into());
    }
    let release = serde_json::from_slice(&data.stdout)
        .map_err(|e| format!("invalid release metadata: {e}"))?;
    select(release, request)
}

fn fetch(repo: &str, tag: &str, dir: &Path) -> Result<(), String> {
    let base = format!("https://github.com/{repo}/releases/download/{tag}");
    let gh_repo = format!("github.com/{repo}");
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
                        "release",
                        "download",
                        tag,
                        "--repo",
                        &gh_repo,
                        "--pattern",
                        ARCHIVE,
                        "--pattern",
                        CHECKSUM,
                        "--clobber",
                        "--dir",
                    ])
                    .arg(dir),
            )
            .map_err(|e| {
                format!("cannot download {tag}; check release assets or gh auth login: {e}")
            })?;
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
    let calculated = output(
        Command::new("/usr/bin/shasum")
            .args(["-a", "256"])
            .arg(archive),
    )?;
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
    let prefix = format!("{name} ");
    let version = text
        .trim()
        .strip_prefix(prefix.as_str())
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
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o700)
        .open(&binary)
        .map_err(|e| e.to_string())?;
    let mut child = Command::new("/usr/bin/tar")
        .arg("-xOf")
        .arg(archive)
        .arg(MEMBER)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().ok_or("missing tar output")?;
    let copied = std::io::copy(&mut stdout.take(MAX_ARCHIVE + 1), &mut file);
    if !matches!(&copied, Ok(n) if *n <= MAX_ARCHIVE) {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if copied.map_err(|e| e.to_string())? > MAX_ARCHIVE {
        return Err("extracted Hats binary exceeds the size limit".into());
    }
    if !status.success() {
        return Err("release archive does not contain the Hats binary".into());
    }
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    checked_size(&binary, MAX_ARCHIVE)?;
    let macho = crate::macho::MachO::open(&binary)?;
    if macho.data.get(4..8) != Some([0x0c, 0, 0, 1].as_slice())
        || macho.data.get(12..16) != Some([2, 0, 0, 0].as_slice())
    {
        return Err("downloaded Hats binary is not an ARM64 executable".into());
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
#[path = "update_release_tests.rs"]
mod tests;
