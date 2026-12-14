//! Resolve provider-specific chat identities in the owning workspace.
//! The workspace terminal is shared by tabs; its path is not a tab ID.

use std::path::{Path, PathBuf};

use crate::{id, paths, places};

pub(crate) const WORKSPACES: &str = "select json_array(hats_id, workspace_path, \
     coalesce(active_session_id,'')) from hats_workspaces \
     where coalesce(state,'active') != 'archived' and workspace_path is not null";

pub(crate) enum Lookup {
    Chat(String),
    Empty,
    Ambiguous(usize),
    Unknown,
}

fn columns(db: &Path) -> Vec<String> {
    places::query(db, "select name from pragma_table_info('sessions')")
}

pub(crate) fn visible_sessions(db: &Path, workspace: &str) -> String {
    let cols = columns(db);
    let mut sql = format!(
        "select json_array(s.id, coalesce(nullif(s.claude_session_id,''),s.id), \
         coalesce(nullif(s.agent_type,''),'claude')) from hats_sessions s \
         where s.hats_workspace_id = '{workspace}'"
    );
    if cols.iter().any(|col| col == "is_hidden") {
        sql.push_str(" and coalesce(s.is_hidden,0)=0");
    }
    if cols.iter().any(|col| col == "closed_at") {
        sql.push_str(" and nullif(s.closed_at,'') is null");
    }
    sql
}

fn parsed(rows: Vec<String>) -> Vec<[String; 3]> {
    rows.into_iter()
        .filter_map(|row| serde_json::from_str::<[String; 3]>(&row).ok())
        .filter(|row| id::session(&row[0]).is_some() && id::session(&row[1]).is_some())
        .collect()
}

fn workspace_owners(dir: &Path) -> Vec<(PathBuf, String, String)> {
    let dir = paths::normalize(dir);
    if !dir.is_absolute() || dir == Path::new("/") {
        return Vec::new();
    }
    let mut found = Vec::new();
    for db in places::databases() {
        let mut rows = places::query(&db, WORKSPACES);
        rows.extend(places::query(
            &db,
            "select json_array(w.hats_id,c.path,coalesce(w.active_session_id,'')) \
             from hats_checkouts c join hats_workspaces w on w.hats_id=c.hats_id",
        ));
        for row in rows {
            let Ok([workspace, path, active]) = serde_json::from_str::<[String; 3]>(&row) else {
                continue;
            };
            let root = paths::normalize(Path::new(&path));
            if id::session(&workspace).is_some()
                && root.is_absolute()
                && root != Path::new("/")
                && dir.starts_with(&root)
            {
                let owner = (db.clone(), workspace, active);
                if !found.contains(&owner) {
                    found.push(owner);
                }
            }
        }
    }
    found
}

/// A persisted active pointer may describe another tab. If session ownership
/// is available, select only a unique visible chat of the requested provider.
/// Multiple matching tabs must be named explicitly, never selected by recency.
pub(crate) fn lookup(agent: &str, dir: &Path) -> Lookup {
    let owners = workspace_owners(dir);
    let [(db, workspace, active)] = owners.as_slice() else {
        return if owners.is_empty() {
            Lookup::Unknown
        } else {
            Lookup::Ambiguous(owners.len())
        };
    };
    let cols = columns(db);
    let rows = if cols.iter().any(|col| col == "workspace_id") {
        places::query(db, &visible_sessions(db, workspace))
    } else if id::session(active).is_some() {
        places::query(
            db,
            &format!(
                "select json_array(id, coalesce(nullif(claude_session_id,''),id), \
                 coalesce(nullif(agent_type,''),'claude')) from sessions where id='{active}'"
            ),
        )
    } else {
        Vec::new()
    };
    let candidates: Vec<_> = parsed(rows)
        .into_iter()
        .filter(|row| row[2] == agent)
        .collect();
    match candidates.as_slice() {
        [] => Lookup::Empty,
        [row] => Lookup::Chat(row[1].clone()),
        _ => Lookup::Ambiguous(candidates.len()),
    }
}

/// Validate an explicit UI or router session ID against its recorded provider.
/// Map the UI ID to the actual resumed agent ID. Unknown IDs are retained for
/// legacy callers with no session metadata.
pub(crate) fn named(agent: &str, session: &str) -> Result<Option<String>, String> {
    let found = canonical(agent, session)?;
    if found.is_none()
        && crate::electron::copy_database().is_some()
        && places::databases()
            .iter()
            .any(|db| columns(db).iter().any(|col| col == "id"))
    {
        return Err("no such session in the selected Conductor database".into());
    }
    Ok(found)
}

/// Existing aliases are resolved at agent launch too. New sessions may not
/// have a database row yet, so a missing row is not itself a launch error.
pub(crate) fn canonical(agent: &str, session: &str) -> Result<Option<String>, String> {
    let session = id::session(session).ok_or("invalid session id")?;
    let sql = format!(
        "select json_array(id, coalesce(nullif(claude_session_id,''),id), \
         coalesce(nullif(agent_type,''),'claude')) from sessions \
         where id='{session}' or claude_session_id='{session}'"
    );
    let mut matches = Vec::new();
    for db in places::databases() {
        for row in parsed(places::query(&db, &sql)) {
            matches.push((db.clone(), row));
        }
    }
    match matches.as_slice() {
        [] => Ok(None),
        [(db, row)] => {
            if row[2] != agent {
                return Err(format!("that tab belongs to {}, not {agent}", row[2]));
            }
            if db
                .parent()
                .and_then(Path::file_name)
                .and_then(|s| s.to_str())
                == Some("com.conductor.app.hats")
                && !crate::electron::isolated_scope()
            {
                return Err("select the isolated copy with CONDUCTOR_APP_IDENTIFIER=com.conductor.app.hats before changing its chat".into());
            }
            Ok(Some(row[1].clone()))
        }
        _ => Err("session id is ambiguous across tabs or Conductor copies".into()),
    }
}
