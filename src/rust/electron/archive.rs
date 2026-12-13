//! Read and rewrite packed Electron archives without extracting vendor files.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{json, Value};

const LIMIT: usize = 64 * 1024 * 1024;
const BLOCK_SIZE: usize = 4 * 1024 * 1024;

pub struct Archive {
    header: Value,
    original_header: Vec<u8>,
    body: Vec<u8>,
}

fn number(bytes: &[u8], at: usize) -> Result<usize, String> {
    let raw: [u8; 4] = bytes
        .get(at..at + 4)
        .ok_or("truncated ASAR pickle")?
        .try_into()
        .map_err(|_| "invalid ASAR pickle")?;
    Ok(u32::from_le_bytes(raw) as usize)
}

pub fn sha256(bytes: &[u8]) -> Result<String, String> {
    let mut child = Command::new("/usr/bin/shasum")
        .args(["-a", "256"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("shasum: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("shasum has no stdin")?;
    stdin.write_all(bytes).map_err(|e| e.to_string())?;
    drop(stdin);
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8(out.stdout).map_err(|e| e.to_string())?;
    let hash = text.split_whitespace().next().unwrap_or_default();
    if !out.status.success() || hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("could not calculate SHA-256".into());
    }
    Ok(hash.to_string())
}

fn integrity(bytes: &[u8]) -> Result<Value, String> {
    let blocks = if bytes.is_empty() {
        vec![sha256(bytes)?]
    } else {
        bytes
            .chunks(BLOCK_SIZE)
            .map(sha256)
            .collect::<Result<Vec<_>, _>>()?
    };
    Ok(json!({
        "algorithm": "SHA256",
        "hash": sha256(bytes)?,
        "blockSize": BLOCK_SIZE,
        "blocks": blocks,
    }))
}

fn file<'a>(header: &'a Value, key: &str) -> Option<&'a Value> {
    let mut item = header;
    for part in key.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return None;
        }
        item = item.get("files")?.get(part)?;
    }
    Some(item)
}

fn file_mut<'a>(header: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    let mut item = header;
    for part in key.split('/') {
        item = item.get_mut("files")?.get_mut(part)?;
    }
    Some(item)
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::decode(&std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let header_size = number(bytes, 4)?;
        let payload_size = number(bytes, 8)?;
        let json_size = number(bytes, 12)?;
        if number(bytes, 0)? != 4
            || !(8..=LIMIT).contains(&header_size)
            || header_size % 4 != 0
            || payload_size != header_size - 4
            || json_size > header_size - 8
        {
            return Err("invalid ASAR header sizes".into());
        }
        let raw = bytes.get(16..16 + json_size).ok_or("truncated ASAR JSON")?;
        let header: Value = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
        if !header.get("files").is_some_and(Value::is_object) {
            return Err("ASAR has no file table".into());
        }
        Ok(Self {
            header,
            original_header: raw.to_vec(),
            body: bytes
                .get(8 + header_size..)
                .ok_or("truncated ASAR body")?
                .to_vec(),
        })
    }

    pub fn original_hash(&self) -> Result<String, String> {
        sha256(&self.original_header)
    }

    pub fn bytes(&self, key: &str) -> Result<&[u8], String> {
        let item = file(&self.header, key).ok_or_else(|| format!("no ASAR entry {key}"))?;
        if item.get("unpacked").and_then(Value::as_bool) == Some(true) || item.get("link").is_some()
        {
            return Err(format!("ASAR entry {key} is not a packed file"));
        }
        let offset = item
            .get("offset")
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or("invalid ASAR offset")?;
        let size = item
            .get("size")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or("invalid ASAR file size")?;
        let end = offset.checked_add(size).ok_or("ASAR offset overflow")?;
        self.body
            .get(offset..end)
            .ok_or_else(|| format!("ASAR entry {key} is outside archive"))
    }

    pub fn text(&self, key: &str) -> Result<String, String> {
        String::from_utf8(self.bytes(key)?.to_vec()).map_err(|e| format!("{key}: {e}"))
    }

    pub fn verify(&self, key: &str) -> Result<(), String> {
        let item = file(&self.header, key).ok_or("missing ASAR entry")?;
        let expected = item.get("integrity").ok_or("missing ASAR integrity")?;
        if integrity(self.bytes(key)?)? != *expected {
            return Err(format!("ASAR entry {key} failed SHA-256 verification"));
        }
        Ok(())
    }

    /// Repoint only the edited file, keeping all other offsets and bytes intact.
    pub fn replace(&mut self, key: &str, bytes: &[u8]) -> Result<(), String> {
        self.verify(key)?;
        let hash = integrity(bytes)?;
        let item = file_mut(&mut self.header, key).ok_or("missing ASAR entry")?;
        item["offset"] = json!(self.body.len().to_string());
        item["size"] = json!(bytes.len());
        item["integrity"] = hash;
        self.body.extend_from_slice(bytes);
        Ok(())
    }

    /// Add a packed file below an existing archive directory.
    pub fn insert(&mut self, key: &str, bytes: &[u8]) -> Result<(), String> {
        if file(&self.header, key).is_some() {
            return Err(format!("ASAR already contains {key}"));
        }
        let (dir, name) = key
            .rsplit_once('/')
            .ok_or("expected a directory and file name")?;
        if name.is_empty() || name == "." || name == ".." || file(&self.header, dir).is_none() {
            return Err("invalid ASAR insertion path".into());
        }
        let hash = integrity(bytes)?;
        let item = file_mut(&mut self.header, dir)
            .and_then(|entry| entry.get_mut("files"))
            .and_then(Value::as_object_mut)
            .ok_or("missing ASAR directory")?;
        item.insert(
            name.to_string(),
            json!({
                "size": bytes.len(),
                "offset": self.body.len().to_string(),
                "integrity": hash,
            }),
        );
        self.body.extend_from_slice(bytes);
        Ok(())
    }

    pub fn entries(&self) -> Vec<String> {
        fn walk(item: &Value, prefix: &str, out: &mut Vec<String>) {
            if let Some(files) = item.get("files").and_then(Value::as_object) {
                for (name, child) in files {
                    let key = if prefix.is_empty() {
                        name.clone()
                    } else {
                        format!("{prefix}/{name}")
                    };
                    walk(child, &key, out);
                }
            } else {
                out.push(prefix.to_string());
            }
        }
        let mut out = Vec::new();
        walk(&self.header, "", &mut out);
        out
    }

    pub fn encode(&self) -> Result<(Vec<u8>, String), String> {
        let raw = serde_json::to_vec(&self.header).map_err(|e| e.to_string())?;
        if raw.len() > LIMIT - 12 {
            return Err("ASAR JSON is too large".into());
        }
        let padded = (raw.len() + 3) & !3;
        let mut out = Vec::with_capacity(16 + padded + self.body.len());
        for value in [4, 8 + padded, 4 + padded, raw.len()] {
            out.extend_from_slice(&(value as u32).to_le_bytes());
        }
        out.extend_from_slice(&raw);
        out.resize(16 + padded, 0);
        out.extend_from_slice(&self.body);
        Ok((out, sha256(&raw)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_integrity_and_keeps_untouched_bytes() {
        let original = b"oldfileuntouched";
        let header = json!({"files": {
            "a": {"size": 7, "offset": "0", "integrity": integrity(b"oldfile").unwrap()},
            "b": {"size": 9, "offset": "7", "integrity": integrity(b"untouched").unwrap()}
        }});
        let mut archive = Archive {
            header,
            original_header: Vec::new(),
            body: original.to_vec(),
        };
        archive.replace("a", b"new panel").unwrap();
        let (bytes, hash) = archive.encode().unwrap();
        let read = Archive::decode(&bytes).unwrap();
        assert_eq!(read.original_hash().unwrap(), hash);
        assert_eq!(read.bytes("a").unwrap(), b"new panel");
        assert_eq!(read.bytes("b").unwrap(), b"untouched");
        read.verify("a").unwrap();
        read.verify("b").unwrap();
        assert!(read.bytes("../a").is_err());
    }

    #[test]
    fn inserts_files_and_rejects_corrupted_integrity() {
        let header = json!({"files": {"frontend": {"files": {
            "entry.js": {"size": 3, "offset": "0", "integrity": integrity(b"old").unwrap()}
        }}}});
        let mut archive = Archive {
            header,
            original_header: Vec::new(),
            body: b"old".to_vec(),
        };
        archive.insert("frontend/hats-panel.js", b"new").unwrap();
        assert!(archive.insert("frontend/hats-panel.js", b"other").is_err());
        assert!(archive.insert("frontend/../escape.js", b"x").is_err());
        let (mut bytes, _) = archive.encode().unwrap();
        let read = Archive::decode(&bytes).unwrap();
        read.verify("frontend/hats-panel.js").unwrap();
        assert_eq!(read.bytes("frontend/entry.js").unwrap(), b"old");
        *bytes.last_mut().unwrap() = b'x';
        let corrupted = Archive::decode(&bytes).unwrap();
        assert!(corrupted.verify("frontend/hats-panel.js").is_err());
        corrupted.verify("frontend/entry.js").unwrap();
    }

    #[test]
    fn rejects_malformed_headers() {
        assert!(Archive::decode(&[0; 16]).is_err());
        assert!(Archive::decode(&[0; 3]).is_err());
    }
}
