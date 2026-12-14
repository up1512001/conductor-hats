//! Read-only compatibility views for legacy repositories and Electron projects.
//!
//! The official 0.105.0 schema has a local workspace primary key and a separate
//! cloud id. Session references can be resolved through either exact id, but
//! only if they identify one workspace. Never choose an arbitrary repository
//! from a multi-repository project. The views exist only within a SELECT.

use std::collections::HashSet;
use std::path::Path;

fn columns(db: &Path, table: &str, mode: &str) -> Option<HashSet<String>> {
    Some(
        crate::places::raw_query(
            db,
            &format!("select name from pragma_table_info('{table}')"),
            mode,
        )?
        .into_iter()
        .collect(),
    )
}

fn field(cols: &HashSet<String>, name: &str, alias: &str) -> String {
    if cols.contains(name) {
        format!("{alias}.{name}")
    } else {
        "null".into()
    }
}

fn group_view(db: &Path, mode: &str, project: bool) -> Option<String> {
    let repos = columns(db, "repos", mode)?;
    if !project {
        let name = field(&repos, "name", "r");
        let path = field(&repos, "root_path", "r");
        return Some(if repos.contains("id") {
            format!("hats_groups as (select r.id, {name} as name, {path} as root_path from main.repos r)")
        } else {
            "hats_groups as (select null as id, null as name, null as root_path where 0)".into()
        });
    }
    let projects = columns(db, "projects", mode)?;
    let links = columns(db, "project_repositories", mode)?;
    let project_id = if projects.contains("id") {
        "p.id"
    } else if projects.contains("local_id") {
        "p.local_id"
    } else {
        return None;
    };
    let name = field(&projects, "name", "p");
    let display = field(&projects, "display_name", "p");
    let repo_id = if links.contains("repository_id") {
        "pr.repository_id"
    } else if links.contains("repo_id") {
        "pr.repo_id"
    } else {
        return None;
    };
    if !links.contains("project_id") || !repos.contains("id") || !repos.contains("root_path") {
        return None;
    }
    Some(format!(
        "hats_groups as (select {project_id} as id, \
         coalesce(nullif({display},''),nullif({name},''),{project_id}) as name, \
         (select case when count(distinct {repo_id})=1 then min(r.root_path) end \
          from main.project_repositories pr left join main.repos r on r.id={repo_id} \
          where pr.project_id={project_id}) as root_path from main.projects p)"
    ))
}

/// Add only the views the trusted query references. No writes to main or temp.
pub fn prepare(db: &Path, sql: &str, mode: &str) -> Option<String> {
    if !sql.contains("hats_workspaces")
        && !sql.contains("hats_workspace_links")
        && !sql.contains("hats_sessions")
        && !sql.contains("hats_groups")
        && !sql.contains("hats_checkouts")
        && !sql.contains("hats_paths")
    {
        return Some(sql.to_string());
    }
    let cols = columns(db, "workspaces", mode)?;
    let project = cols.contains("local_id") && cols.contains("project_id");
    let local_id = if project { "w.local_id" } else { "w.id" };
    let cloud_id = if project { "w.id" } else { "null" };
    let group = field(
        &cols,
        if project {
            "project_id"
        } else {
            "repository_id"
        },
        "w",
    );
    let kind = if project { "project" } else { "repository" };
    let mut views = vec![format!(
        "hats_workspaces as (select w.*, {local_id} as hats_id, \
         {cloud_id} as hats_cloud_id, {group} as hats_group_id, \
         '{kind}' as hats_group_kind from main.workspaces w)"
    )];
    if sql.contains("hats_workspace_links")
        || sql.contains("hats_sessions")
        || sql.contains("hats_checkouts")
        || sql.contains("hats_paths")
    {
        views.push(
            "hats_workspace_links as (select source_id, min(workspace_id) as workspace_id \
             from (select hats_id as source_id, hats_id as workspace_id from hats_workspaces \
               union select hats_cloud_id, hats_id from hats_workspaces where hats_cloud_id is not null) \
             where source_id is not null and workspace_id is not null \
             group by source_id having count(*)=1)".into(),
        );
    }
    if sql.contains("hats_sessions") {
        views.push(
            "hats_sessions as (select s.*, s.rowid as hats_rowid, l.workspace_id as hats_workspace_id \
             from main.sessions s left join hats_workspace_links l on l.source_id=s.workspace_id)".into(),
        );
    }
    if sql.contains("hats_groups") {
        views.push(group_view(db, mode, project)?);
    }
    if sql.contains("hats_checkouts") || sql.contains("hats_paths") {
        let checkouts = if project {
            columns(db, "workspace_checkouts", mode)?
        } else {
            HashSet::new()
        };
        if checkouts.contains("workspace_id") && checkouts.contains("path") {
            views.push(
                "hats_checkouts as (select w.hats_id, w.workspace_path, c.path \
                 from main.workspace_checkouts c \
                 join hats_workspace_links l on l.source_id=c.workspace_id \
                 join hats_workspaces w on w.hats_id=l.workspace_id \
                 where w.state != 'archived' and c.path is not null)"
                    .into(),
            );
        } else {
            views.push(
                "hats_checkouts as (select null as hats_id, null as workspace_path, \
                 null as path where 0)"
                    .into(),
            );
        }
    }
    if sql.contains("hats_paths") {
        views.push(
            "hats_paths as (select w.*, coalesce(nullif(w.workspace_path,''), \
             (select case when count(distinct c.path)=1 then min(c.path) end \
              from hats_checkouts c where c.hats_id=w.hats_id and c.path!='')) \
             as hats_path from hats_workspaces w)"
                .into(),
        );
    }
    Some(format!("with {} {sql}", views.join(", ")))
}

/// A checkout can be outside its workspace's root. It may inherit that
/// workspace's route only when one active owner can be proved from the database.
pub enum CheckoutOwner {
    Unknown,
    Unique(std::path::PathBuf),
    Ambiguous,
}

pub fn checkout_owner(dir: &Path) -> CheckoutOwner {
    let dir = crate::paths::normalize(dir);
    if !dir.is_absolute() || dir == Path::new("/") {
        return CheckoutOwner::Unknown;
    }
    let mut owners = HashSet::new();
    for db in crate::places::databases() {
        for row in crate::places::query(
            &db,
            "select json_array(w.hats_id,w.hats_path,c.path) from hats_checkouts c \
             join hats_paths w on w.hats_id=c.hats_id",
        ) {
            let Ok([id, root, checkout]) = serde_json::from_str::<[String; 3]>(&row) else {
                continue;
            };
            let checkout = crate::paths::normalize(Path::new(&checkout));
            let root = crate::paths::normalize(Path::new(&root));
            if checkout.is_absolute()
                && checkout != Path::new("/")
                && root.is_absolute()
                && root != Path::new("/")
                && dir.starts_with(&checkout)
            {
                owners.insert((db.clone(), id, root));
            }
        }
    }
    if owners.len() > 1 {
        CheckoutOwner::Ambiguous
    } else if let Some((_, _, root)) = owners.into_iter().next() {
        CheckoutOwner::Unique(root)
    } else {
        CheckoutOwner::Unknown
    }
}

/// Use the same canonical workspace for reading and changing a route.
pub fn route_root(dir: &Path) -> Result<std::path::PathBuf, String> {
    match checkout_owner(dir) {
        CheckoutOwner::Unknown => Ok(dir.to_path_buf()),
        CheckoutOwner::Unique(root) => Ok(root),
        CheckoutOwner::Ambiguous => {
            Err("checkout belongs to multiple workspaces; open the intended workspace first".into())
        }
    }
}

/// Check the production SELECTs against an existing database, even if empty.
pub fn check() -> Result<(), String> {
    let dbs = crate::places::databases();
    if dbs.len() != 1 {
        return Err("database-check requires exactly one readable Conductor database".into());
    }
    let db = &dbs[0];
    for (label, sql) in [
        (
            "workspace/project identity",
            "select hats_id, hats_group_id, hats_group_kind from hats_workspaces limit 0".into(),
        ),
        (
            "project repositories",
            "select id, name, root_path from hats_groups limit 0".into(),
        ),
        (
            "workspace aliases",
            "select source_id, workspace_id from hats_workspace_links limit 0".into(),
        ),
        (
            "workspace checkouts",
            "select hats_id, workspace_path, path from hats_checkouts limit 0".into(),
        ),
        (
            "addressable workspaces",
            "select hats_id,hats_path from hats_paths limit 0".into(),
        ),
        ("chat list", crate::chats::CHATS_DETAIL.to_string()),
        ("tab workspace", crate::chat_target::WORKSPACES.to_string()),
        (
            "provider tabs",
            crate::chat_target::visible_sessions(db, "hats-schema-check"),
        ),
        (
            "chat route",
            crate::conductor_session::select("'hats-schema-check'"),
        ),
        (
            "agent settings",
            "select model, permission_mode, codex_thinking_level, claude_effort_level, fast_mode, hats_rowid from hats_sessions limit 0".into(),
        ),
        (
            "message history",
            "select id, role, content, sent_at, created_at, model, session_id, cancelled_at from session_messages limit 0".into(),
        ),
    ] {
        let prepared = prepare(db, &sql, "mode=ro")
            .ok_or_else(|| format!("Unrecognized Conductor database layout: {label}"))?;
        let result = std::process::Command::new("sqlite3")
            .arg("-readonly")
            .arg(db)
            .arg(format!("EXPLAIN QUERY PLAN {prepared}"))
            .output()
            .map_err(|error| format!("Checking Conductor database schema: {error}"))?;
        if !result.status.success() {
            return Err(format!(
                "Conductor database schema check failed: {label}: {}",
                String::from_utf8_lossy(&result.stderr).trim()
            ));
        }
        println!("    {label}: OK");
    }
    Ok(())
}
