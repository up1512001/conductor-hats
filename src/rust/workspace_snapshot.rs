//! Offline, read-only inventory of local workspace and repository metadata.
//!
//! A manifest is not a database clone. It deliberately omits credentials,
//! account identity, chat history, scripts, settings blobs and remote URLs.
//! It is a reference for reopening repositories, not an importable database.

use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

const STOCK: &str = "Library/Application Support/com.conductor.app";
const MANIFEST: &str = "
with local_workspaces as (
    select local_id, project_id, directory_name, workspace_name,
           workspace_path, state, branch, intended_target_branch
    from workspaces where workspace_path is not null and workspace_path != ''
      and hosting_server_url is null and organization_id is null
      and (project_id is null or exists (
          select 1 from projects p where p.id = workspaces.project_id
          and p.organization_id is null))
), local_repos as (
    select id, name, display_name, root_path, default_branch
    from repos where root_path is not null and root_path != ''
      and organization_id is null
), local_checkouts as (
    select c.workspace_id, c.repository_id, c.path, c.position, c.branch
    from workspace_checkouts c
    join local_workspaces w on w.local_id = c.workspace_id
    join local_repos r on r.id = c.repository_id
    where c.path is not null and c.path != ''
), local_links as (
    select pr.project_id, pr.repository_id, pr.position
    from project_repositories pr join local_repos r on r.id = pr.repository_id
    join projects p on p.id = pr.project_id where p.organization_id is null
)
select json_object(
    'format', 'hats-workspace-metadata-v1',
    'projects', json((select json_group_array(json_object(
        'id', p.id, 'name', p.display_name, 'kind', p.kind,
        'storage_name', p.storage_name, 'display_order', p.display_order))
        from projects p where p.organization_id is null and
        (p.id in (select project_id from local_workspaces)
        or p.id in (select project_id from local_links)))),
    'repositories', json((select json_group_array(json_object(
        'id', id, 'name', name, 'display_name', display_name,
        'root_path', root_path, 'default_branch', default_branch)) from local_repos)),
    'project_repositories', json((select json_group_array(json_object(
        'project_id', project_id, 'repository_id', repository_id,
        'position', position)) from local_links)),
    'workspaces', json((select json_group_array(json_object(
        'local_id', local_id, 'project_id', project_id,
        'directory_name', directory_name, 'name', workspace_name,
        'path', workspace_path, 'state', state, 'branch', branch,
        'intended_target_branch', intended_target_branch)) from local_workspaces)),
    'checkouts', json((select json_group_array(json_object(
        'workspace_id', workspace_id, 'repository_id', repository_id,
        'path', path, 'position', position, 'branch', branch)) from local_checkouts))
);";

/// Refuse linked directories, databases and journal files.
fn unlinked(db: &Path) -> Result<(), String> {
    let parent = db.parent().ok_or("database has no parent")?;
    if parent.canonicalize().ok().as_deref() != Some(parent) {
        return Err("stock Conductor data directory is missing or linked".into());
    }
    let meta = std::fs::symlink_metadata(db).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err("stock database must be a regular, unlinked file".into());
    }
    Ok(())
}

/// Require the native owner to have quit. A read transaction remains
/// consistent even if a process starts after this check.
pub(crate) fn offline(db: &Path) -> Result<(), String> {
    unlinked(db)?;
    let mut command = Command::new("/usr/sbin/lsof");
    command.arg("-t").arg(db);
    for extension in ["db-wal", "db-shm", "db-journal"] {
        let sidecar = db.with_extension(extension);
        match std::fs::symlink_metadata(&sidecar) {
            Ok(meta) if meta.is_file() && meta.nlink() == 1 => {
                command.arg(sidecar);
            }
            Ok(_) => return Err("stock database has an unsafe journal file".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    let out = command.output().map_err(|e| e.to_string())?;
    if out.status.code() != Some(1) || !out.stdout.is_empty() || !out.stderr.is_empty() {
        return Err("quit Conductor and its native server before taking a snapshot".into());
    }
    Ok(())
}

/// One SQLite read transaction yields a consistent allowlisted metadata view.
pub(crate) fn read_metadata(db: &Path) -> Result<serde_json::Value, String> {
    offline(db)?;
    let result = Command::new("/usr/bin/sqlite3")
        .args(["-batch", "-bail", "-readonly", "-init", "/dev/null"])
        .arg(db)
        .arg(format!("pragma query_only=on; begin; {MANIFEST} commit;"))
        .output()
        .map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err("unsupported or unreadable Electron workspace schema; no snapshot made".into());
    }
    offline(db)?;
    serde_json::from_slice(&result.stdout).map_err(|_| "invalid snapshot metadata".into())
}

/// Publish a private, complete file without replacing any existing path.
fn publish(home: &Path, name: &str, value: &serde_json::Value) -> Result<PathBuf, String> {
    let dir = home.join(".conductor-hats-snapshots");
    match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.to_string()),
    }
    let meta = std::fs::symlink_metadata(&dir).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.mode() & 0o077 != 0 {
        return Err("snapshot directory must be private and not linked".into());
    }
    let target = dir.join(format!("{name}.json"));
    let tmp = dir.join(format!(".{}.tmp", crate::auth::random_hex(16)?));
    let body = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let result = (|| -> std::io::Result<()> {
        file.write_all(&body)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        std::fs::hard_link(&tmp, &target)
    })();
    let _ = std::fs::remove_file(&tmp);
    result.map_err(|e| format!("snapshot not published: {e}"))?;
    if let Ok(handle) = std::fs::File::open(&dir) {
        let _ = handle.sync_all();
    }
    Ok(target)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let [name] = args else {
        return Err("usage: hats workspace-snapshot <name>".into());
    };
    crate::id::profile(name)?;
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err("workspace snapshots support Apple Silicon macOS only".into());
    }
    let home = crate::paths::home()
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let db = home.join(STOCK).join("conductor.db");
    let metadata = read_metadata(&db)?;
    let path = publish(&home, name, &metadata)?;
    println!("Private workspace metadata snapshot: {}", path.display());
    println!("Not a Conductor database; reopen repositories through the normal app UI.");
    Ok(())
}
