//! Stage both installed binaries, preserving existing router links and settings.

use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::{reject_downgrade, release, Request, Version};

pub(super) struct Scratch {
    path: PathBuf,
    keep: bool,
}

impl Scratch {
    pub(super) fn new(parent: &Path) -> Result<Self, String> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        for attempt in 0..64 {
            let path = parent.join(format!(
                ".hats-update-{}-{nanos}-{attempt}",
                std::process::id()
            ));
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self { path, keep: false }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("{}: {e}", path.display())),
            }
        }
        Err("could not create a private update directory".into())
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn regular_file(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!(
            "refusing to replace non-regular file {}",
            path.display()
        ));
    }
    Ok(())
}

pub(super) fn targets() -> Result<Vec<PathBuf>, String> {
    let bin = crate::manage::install_bin();
    if bin.is_symlink() {
        return Err("reinstall Hats before updating an old symlinked router directory".into());
    }
    let deployed = bin.join("hats");
    regular_file(&deployed)?;
    let deployed = deployed.canonicalize().map_err(|e| e.to_string())?;
    let bindir = std::env::var_os("CONDUCTOR_HATS_BINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::paths::home().join(".local/bin"));
    let cli = bindir.join("hats");
    let mut paths = vec![deployed.clone()];
    match fs::symlink_metadata(&cli) {
        Ok(meta) => {
            let resolved = cli.canonicalize().map_err(|e| e.to_string())?;
            if resolved != deployed {
                if !meta.is_file() {
                    return Err("refusing to replace a custom symlinked Hats binary".into());
                }
                paths.push(resolved);
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", cli.display())),
    }
    let current = std::env::current_exe()
        .and_then(|p| p.canonicalize())
        .map_err(|e| e.to_string())?;
    if !paths.contains(&current) {
        return Err("run the installed CLI; set CONDUCTOR_HATS_BINDIR for custom installs".into());
    }
    Ok(paths)
}

struct Stage {
    target: PathBuf,
    scratch: Scratch,
}

impl Stage {
    fn prepare(source: &Path, target: &Path) -> Result<Self, String> {
        regular_file(target)?;
        let scratch = Scratch::new(target.parent().ok_or("missing installation directory")?)?;
        for (from, to) in [(source, "new"), (target, "old")] {
            let file = scratch.path().join(to);
            fs::copy(from, &file)
                .and_then(|_| fs::File::open(&file)?.sync_all())
                .map_err(|e| format!("staging {}: {e}", target.display()))?;
        }
        Ok(Self {
            target: target.into(),
            scratch,
        })
    }

    fn swap(&self) -> Result<(), String> {
        fs::rename(self.scratch.path().join("new"), &self.target)
            .map_err(|e| format!("updating {}: {e}", self.target.display()))
    }

    fn restore(&mut self) -> Result<(), String> {
        let backup = self.scratch.path().join("old");
        if let Err(e) = fs::rename(&backup, &self.target) {
            self.scratch.keep = true;
            return Err(format!(
                "restore {} from {}: {e}",
                self.target.display(),
                backup.display()
            ));
        }
        Ok(())
    }
}

fn commit(stages: &mut [Stage]) -> Result<(), String> {
    for i in 0..stages.len() {
        if let Err(problem) = stages[i].swap() {
            let mut failures = Vec::new();
            for stage in stages[..i].iter_mut().rev() {
                if let Err(error) = stage.restore() {
                    failures.push(error);
                }
            }
            if failures.is_empty() {
                return Err(format!("{problem}; previous installed copies restored"));
            }
            return Err(format!(
                "{problem}; rollback needs attention: {}",
                failures.join("; ")
            ));
        }
    }
    Ok(())
}

fn replace_files(source: &Path, paths: &[PathBuf]) -> Result<(), String> {
    let mut stages = paths
        .iter()
        .map(|target| Stage::prepare(source, target))
        .collect::<Result<Vec<_>, _>>()?;
    commit(&mut stages)
}

pub(super) fn replace(
    source: &Path,
    paths: &[PathBuf],
    target: &Version,
    request: &Request,
) -> Result<bool, String> {
    let _guard = crate::lock::Lock::acquire(&crate::manage::install_bin().join("hats"))?;
    if paths != targets()?.as_slice() {
        return Err("installation paths changed during download; retry the update".into());
    }
    apply(source, paths, target, request)
}

fn apply(
    source: &Path,
    paths: &[PathBuf],
    target: &Version,
    request: &Request,
) -> Result<bool, String> {
    let wanted = fs::read(source).map_err(|e| e.to_string())?;
    let mut changed = false;
    for path in paths {
        if *request == Request::Latest {
            let current = release::binary_version(path).map_err(|_| {
                format!(
                    "cannot read installed version at {}; select an exact version to repair it",
                    path.display()
                )
            })?;
            reject_downgrade(&current, target, request)?;
        }
        if fs::read(path).map_err(|e| e.to_string())? != wanted {
            changed = true;
        }
    }
    if changed {
        replace_files(source, paths)?;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Scratch, PathBuf, PathBuf, PathBuf) {
        let dir = Scratch::new(&std::env::temp_dir()).unwrap();
        let a = dir.path().join("installed");
        let b = dir.path().join("cli");
        let source = dir.path().join("download");
        fs::write(&a, b"old router").unwrap();
        fs::write(&b, b"old cli").unwrap();
        fs::write(&source, b"new binary").unwrap();
        (dir, a, b, source)
    }

    #[test]
    fn replaces_both_copies_without_touching_router_links_or_settings() {
        let (dir, a, b, source) = fixture();
        let router = dir.path().join("claude-router");
        let settings = dir.path().join("settings.toml");
        let profile = dir.path().join("profile");
        std::os::unix::fs::symlink(&a, &router).unwrap();
        fs::write(&settings, b"keep").unwrap();
        fs::write(&profile, b"keep").unwrap();
        replace_files(&source, &[a.clone(), b.clone()]).unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"new binary");
        assert_eq!(fs::read(&b).unwrap(), b"new binary");
        assert_eq!(fs::read_link(&router).unwrap(), a);
        assert_eq!(fs::read(&router).unwrap(), b"new binary");
        assert_eq!(fs::read(&settings).unwrap(), b"keep");
        assert_eq!(fs::read(&profile).unwrap(), b"keep");
    }

    #[test]
    fn rolls_back_first_copy_when_second_swap_fails() {
        let (_dir, a, b, source) = fixture();
        let mut stages = [
            Stage::prepare(&source, &a).unwrap(),
            Stage::prepare(&source, &b).unwrap(),
        ];
        fs::remove_file(stages[1].scratch.path().join("new")).unwrap();
        assert!(commit(&mut stages).is_err());
        assert_eq!(fs::read(&a).unwrap(), b"old router");
        assert_eq!(fs::read(&b).unwrap(), b"old cli");
    }

    #[test]
    fn refuses_symlink_and_directory_targets_before_writing() {
        let (dir, a, _b, source) = fixture();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&a, &link).unwrap();
        assert!(Stage::prepare(&source, &link).is_err());
        assert!(Stage::prepare(&source, dir.path()).is_err());
        assert_eq!(fs::read(&a).unwrap(), b"old router");
    }

    #[test]
    #[ignore = "requires the packaged ARM64 release"]
    fn packaged_binary_replaces_both_cli_copies() {
        let (dir, a, b, _) = fixture();
        let archive = PathBuf::from(std::env::var_os("HATS_UPDATE_TEST_ARCHIVE").unwrap());
        let version = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
        let binary = release::unpack_verified(&archive, &version, dir.path()).unwrap();
        let paths = [a.clone(), b.clone()];
        let exact = Request::Exact(Version::parse(env!("CARGO_PKG_VERSION")).unwrap());
        assert!(apply(&binary, &paths, &version, &exact).unwrap());
        assert_eq!(release::binary_version(&a).unwrap(), version);
        assert_eq!(release::binary_version(&b).unwrap(), version);
        assert!(!apply(&binary, &paths, &version, &exact).unwrap());
    }
}
