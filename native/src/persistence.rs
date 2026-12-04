//! Append-only object snapshots, branch CAS and atomic initial compilation.
use super::{canonical, Package, Result, META, TABLES};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;
pub fn hash(raw: &[u8]) -> String {
    format!("{:x}", Sha256::digest(raw))
}
pub fn ident(s: &str) -> bool {
    s.len() <= 128
        && s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}
fn check_obj(o: &Value) -> Result<()> {
    if !o["id"].as_str().is_some_and(ident)
        || o["type"].as_str().and_then(|t| t.split_once(':')).is_none()
        || !o["refs"].is_array()
        || o.get("value").is_none()
    {
        return Err("E_TYPE: invalid object".into());
    }
    Ok(())
}
impl Package {
    pub fn create_compiled(
        path: &Path,
        id: &str,
        profile: &str,
        objects: &[Value],
        entries: &[String],
        deps: Value,
    ) -> Result<String> {
        if !ident(id) || !["intelligence", "knowledge", "asset", "model"].contains(&profile) {
            return Err("E_SCHEMA: profile or identity".into());
        }
        // Build next to the destination and atomically publish without replacing an existing file.
        let tmp = tempfile::NamedTempFile::new_in(
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )?;
        let mut db = Connection::open(tmp.path())?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch("PRAGMA application_id=1095980114; PRAGMA user_version=2;")?;
        for (_, sql) in TABLES {
            tx.execute(sql, [])?;
        }
        let mut m = json!({"version":2,"id":id,"profile":profile,"objects":{},"resources":{},"dependencies":deps,"embedded":{},
                         "entrypoints":entries,"metadata":{},"parent":null,"reason":"edit"});
        for o in objects {
            check_obj(o)?;
            let name = o["id"].as_str().ok_or("E_SCHEMA")?;
            if !m["objects"][name].is_null() {
                return Err("E_COLLISION: duplicate object".into());
            }
            Self::put_object(&tx, &mut m, o)?;
        }
        let rev = Self::record(&tx, "main", &m)?;
        tx.commit()?;
        drop(db);
        {
            let verified = Self::open(tmp.path())?;
            verified.manifest(&rev)?;
        }
        tmp.persist_noclobber(path)?;
        Ok(rev)
    }
    fn put_object(tx: &rusqlite::Transaction, m: &mut Value, o: &Value) -> Result<()> {
        check_obj(o)?;
        let data = canonical(o)?.into_bytes();
        if data.len() > META {
            return Err("E_LIMIT: object size".into());
        }
        let key = hash(&data);
        tx.execute(
            "INSERT OR IGNORE INTO blocks VALUES(?1,'raw',?2,?3)",
            params![key, data.len(), data],
        )?;
        m["objects"][o["id"].as_str().ok_or("E_SCHEMA")?] = json!(key);
        Ok(())
    }
    fn record(tx: &rusqlite::Transaction, branch: &str, m: &Value) -> Result<String> {
        let raw = canonical(m)?.into_bytes();
        if raw.len() > META {
            return Err("E_LIMIT".into());
        }
        let key = hash(&raw);
        tx.execute(
            "INSERT OR IGNORE INTO snapshots VALUES(?,?)",
            params![key, raw],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO heads VALUES(?,?)",
            params![branch, key],
        )?;
        Ok(key)
    }
    fn writer(&self) -> Result<Connection> {
        let path = self.0.path().ok_or("E_IO")?;
        let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        c.execute_batch("PRAGMA trusted_schema=OFF;")?;
        // Verify the exact schema of the same handle used for the write inside each transaction.
        Ok(c)
    }
    fn guard(tx: &rusqlite::Transaction, branch: &str, expected: Option<&str>) -> Result<()> {
        if !ident(branch) {
            return Err("E_SCHEMA: branch".into());
        }
        let schema = tx
            .prepare("SELECT name,sql FROM sqlite_master ORDER BY name")?
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if !schema
            .iter()
            .map(|(n, s)| (n.as_str(), s.as_str()))
            .eq(TABLES)
        {
            return Err("E_SCHEMA".into());
        }
        let actual: Option<String> = tx
            .query_row("SELECT hash FROM heads WHERE name=?", [branch], |r| {
                r.get(0)
            })
            .optional()?;
        if actual.as_deref() != expected {
            return Err("E_CONFLICT: branch head changed".into());
        }
        Ok(())
    }
    pub fn revise(
        &self,
        branch: &str,
        expected: &str,
        objects: &[Value],
        reason: &str,
    ) -> Result<String> {
        let mut db = self.writer()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::guard(&tx, branch, Some(expected))?;
        let mut m = self.manifest(expected)?;
        for o in objects {
            Self::put_object(&tx, &mut m, o)?;
        }
        m["parent"] = json!(expected);
        m["reason"] = json!(reason);
        let rev = Self::record(&tx, branch, &m)?;
        tx.commit()?;
        Ok(rev)
    }
    pub fn branch(&self, branch: &str, rev: &str) -> Result<()> {
        let mut db = self.writer()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::guard(&tx, branch, None)?;
        self.manifest(rev)?;
        tx.execute("INSERT INTO heads VALUES(?,?)", [branch, rev])?;
        tx.commit()?;
        Ok(())
    }
    pub fn rollback(&self, branch: &str, expected: &str, target: &str) -> Result<()> {
        let mut db = self.writer()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::guard(&tx, branch, Some(expected))?;
        let mut at = expected.to_owned();
        let mut depth = 0;
        while at != target {
            if depth > 100000 {
                return Err("E_LIMIT".into());
            }
            depth += 1;
            at = self.manifest(&at)?["parent"]
                .as_str()
                .ok_or("E_AUTHORITY: not an ancestor")?
                .to_owned();
        }
        tx.execute("UPDATE heads SET hash=? WHERE name=?", [target, branch])?;
        tx.commit()?;
        Ok(())
    }
}
