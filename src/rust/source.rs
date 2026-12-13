//! One Conductor application database selected by a workspace it owns.

use std::path::{Path, PathBuf};

use crate::{id, places, shared_mobile};

#[derive(Clone, Eq, PartialEq)]
pub struct Source {
    database: PathBuf,
    label: String,
    owner: Option<shared_mobile::Owner>,
}

fn label(path: &Path) -> String {
    match path
        .parent()
        .and_then(Path::file_name)
        .and_then(|value| value.to_str())
        .unwrap_or("")
    {
        "com.conductor.app" => "Conductor".into(),
        "com.conductor.dev" | "com.conductor.dep" | "com.conductor.app.hats" => {
            "Conductor Dev".into()
        }
        _ => "Conductor (local)".into(),
    }
}

fn from_database(database: PathBuf) -> Option<Source> {
    let owner = if shared_mobile::selected() {
        if database.parent()?.file_name()?.to_str()? != "com.conductor.app" {
            return None;
        }
        Some(shared_mobile::owner(&database)?)
    } else {
        None
    };
    Some(Source {
        label: if owner.is_some() {
            "Conductor Dev (shared)".into()
        } else {
            label(&database)
        },
        database,
        owner,
    })
}

pub fn for_workspace(workspace: &str) -> Result<Source, String> {
    let workspace = id::session(workspace)
        .filter(|value| value.len() <= 36)
        .ok_or("open a workspace before configuring mobile access")?;
    let sql = format!("select 1 from hats_workspace_links where source_id='{workspace}' limit 1");
    let mut owners = places::databases()
        .into_iter()
        .filter(|database| !places::query(database, &sql).is_empty());
    let owner = owners
        .next()
        .ok_or("the open workspace does not belong to a readable Conductor database")?;
    if owners.next().is_some() {
        return Err("the open workspace belongs to more than one Conductor app".into());
    }
    from_database(owner).ok_or_else(|| "shared-mode native server is not running".into())
}

pub fn active() -> Option<Source> {
    let configured = std::env::var_os("CONDUCTOR_DB").map(PathBuf::from)?;
    places::databases()
        .into_iter()
        .find(|database| database == &configured)
        .and_then(from_database)
}

pub fn from_key(key: &str) -> Option<Source> {
    if let Some(raw) = key.strip_prefix("shared:") {
        let (database, owner): (PathBuf, shared_mobile::Owner) =
            serde_json::from_str(raw).ok()?;
        if !places::databases().contains(&database)
            || shared_mobile::owner(&database).as_ref() != Some(&owner)
        {
            return None;
        }
        return Some(Source {
            label: "Conductor Dev (shared)".into(),
            database,
            owner: Some(owner),
        });
    }
    if shared_mobile::selected() {
        return None;
    }
    places::databases()
        .into_iter()
        .find(|database| database.to_string_lossy() == key)
        .and_then(from_database)
}

impl Source {
    pub fn key(&self) -> String {
        match &self.owner {
            Some(owner) => format!(
                "shared:{}",
                serde_json::to_string(&(&self.database, owner)).expect("serializable source")
            ),
            None => self.database.to_string_lossy().to_string(),
        }
    }

    pub fn shared(&self) -> bool {
        self.owner.is_some()
    }

    pub fn live(&self) -> bool {
        self.owner.as_ref().is_none_or(|owner| {
            shared_mobile::owner(&self.database).as_ref() == Some(owner)
        })
    }

    pub fn database(&self) -> &Path {
        &self.database
    }

    pub fn label(&self) -> &str {
        &self.label
    }
}
