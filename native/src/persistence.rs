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
/// A host-authorized atomic change. Resources are consumed one verified chunk at a time.
#[derive(Default)]
pub struct Delta<'a> {
    pub objects: &'a [Value],
    pub resources: Vec<(&'a str, &'a mut dyn std::io::Read)>,
    pub embedded: Vec<(&'a Package, &'a str)>,
    pub dependencies: Option<Value>,
    pub metadata: Option<Value>,
    pub entrypoints: Option<Value>,
}
impl Package {
    /// Create a neutral empty document using the ordinary v2 container.
    pub fn create_blank(path: &Path, id: &str, profile: &str) -> Result<String> {
        Self::create(path, id, profile, "new-document", Delta::default())
    }

    /// Copy the complete committed v2 database (including all branch heads and history).
    /// The caller chooses a new destination; existing destinations are never overwritten.
    pub fn duplicate(&self, destination: &Path, expected: &str) -> Result<String> {
        if self.1.is_some() {
            return Err("E_COMPATIBILITY: migrate historical package before Save As".into());
        }
        let source = self.0.path().ok_or("E_IO")?;
        let tmp = tempfile::NamedTempFile::new_in(
            destination.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )?;
        let connection = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.execute_batch("PRAGMA trusted_schema=OFF;")?;
        connection.execute(
            "VACUUM INTO ?1",
            [tmp.path().to_str().ok_or("E_IO: destination encoding")?],
        )?;
        drop(connection);
        {
            let copy = Self::open(tmp.path())?;
            if copy.head("main")? != expected {
                return Err("E_CONFLICT: main head changed before Save As".into());
            }
            copy.manifest(expected)?;
        }
        tmp.persist_noclobber(destination)?;
        Ok(expected.to_owned())
    }

    /// Publish an independently edited copy to a host-authorized native file.
    /// This is a SQLite transaction, never a truncating file copy. Only a
    /// descendant of the exact destination head may be published.
    pub fn publish_from(&self,source:&Package,base:&str,revision:&str,
        cancel:&std::sync::atomic::AtomicBool)->Result<String>{
        use std::{collections::BTreeSet,sync::atomic::Ordering};
        let check=||->Result<()>{
            if cancel.load(Ordering::Relaxed){Err("E_CANCELLED".into())}else{Ok(())}
        };
        check()?;
        if self.1.is_some()||source.1.is_some(){return Err("E_COMPATIBILITY: migrate before publication".into());}
        if source.head("main")?!=revision{return Err("E_CONFLICT: source revision changed".into());}
        let before=self.manifest(base)?;
        let incoming=source.manifest(revision)?;
        let same_identity=|m:&Value|m["id"]==before["id"]&&m["profile"]==before["profile"];
        if !same_identity(&incoming)||source.manifest(base)?!=before{return Err("E_CONFLICT: publication identity or base".into());}
        // Prove ancestry independently of any declared reason or provenance.
        let mut at=revision.to_owned();let mut lineage=BTreeSet::new();let mut compared=0usize;
        while at!=base{
            check()?;
            if !lineage.insert(at.clone())||lineage.len()>100000{return Err("E_LIMIT: publication ancestry".into());}
            let m=source.manifest(&at)?;
            if !same_identity(&m){return Err("E_CONFLICT: publication lineage identity".into());}
            let parent=m["parent"].as_str().ok_or("E_CONFLICT: not a descendant")?.to_owned();
            let previous=source.manifest(&parent)?;
            if !same_identity(&previous){return Err("E_CONFLICT: publication lineage identity".into());}
            // Validate every imported root transition, not just the final state.
            for (id,hash) in previous["objects"].as_object().ok_or("E_SCHEMA")?{
                check()?;
                compared=compared.checked_add(1).filter(|n|*n<=4_000_000).ok_or("E_LIMIT: publication history comparisons")?;
                if m["objects"].get(id)==Some(hash){continue;}
                let old=source.object(&parent,id)?;
                if old["authority"]!="editable"{return Err(format!("E_AUTHORITY: protected publication object {id}").into());}
                let next=source.object(&at,id)?;
                for field in ["id","type","authority","schema"]{
                    if old.get(field)!=next.get(field){return Err(format!("E_AUTHORITY: changed {field} for {id}").into());}
                }
            }
            at=parent;
        }
        let mut db=self.writer()?;
        let tx=db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::guard(&tx,"main",Some(base))?;
        let mut pending=vec![revision.to_owned()];let mut visited=BTreeSet::new();
        while let Some(pin)=pending.pop(){
            check()?;
            if pin==base||!visited.insert(pin.clone()){continue;}
            if visited.len()>100000{return Err("E_LIMIT: publication graph".into());}
            let m=source.manifest(&pin)?;
            for id in m["objects"].as_object().ok_or("E_SCHEMA")?.keys(){
                check()?;
                let object=source.object(&pin,id)?;
                Self::block_into(&tx,canonical(&object)?.as_bytes())?;
            }
            for resource in m["resources"].as_object().ok_or("E_SCHEMA")?.values(){
                let size=resource["size"].as_u64().ok_or("E_INDEX")?;
                for (i,key) in resource["chunks"].as_array().ok_or("E_INDEX")?.iter().enumerate(){
                    check()?;
                    let raw=source.block(key.as_str().ok_or("E_INDEX")?,crate::CHUNK)?;
                    if raw.len() as u64!=(size-i as u64*crate::CHUNK as u64).min(crate::CHUNK as u64){return Err("E_INTEGRITY: resource extent".into());}
                    Self::block_into(&tx,&raw)?;
                }
            }
            if let Some(parent)=m["parent"].as_str(){
                let previous=source.manifest(parent)?;
                if previous["id"]!=m["id"]||previous["profile"]!=m["profile"]{return Err("E_INTEGRITY: parent identity".into());}
                pending.push(parent.to_owned());
            }
            for (id,key) in m["embedded"].as_object().ok_or("E_SCHEMA")?{
                let child=key.as_str().ok_or("E_INDEX")?;
                if source.manifest(child)?["id"]!=*id{return Err("E_INTEGRITY: embedded identity".into());}
                pending.push(child.to_owned());
            }
            tx.execute("INSERT OR IGNORE INTO snapshots VALUES(?,?)",params![pin,canonical(&m)?.into_bytes()])?;
        }
        check()?;
        if source.head("main")?!=revision{return Err("E_CONFLICT: source revision changed during publication".into());}
        tx.execute("UPDATE heads SET hash=? WHERE name='main'",[revision])?;
        tx.commit()?;
        Ok(revision.to_owned())
    }
    pub fn create_compiled(
        path: &Path,
        id: &str,
        profile: &str,
        objects: &[Value],
        entries: &[String],
        deps: Value,
    ) -> Result<String> {
        Self::create(
            path,
            id,
            profile,
            "edit",
            Delta {
                objects,
                dependencies: Some(deps),
                entrypoints: Some(json!(entries)),
                ..Default::default()
            },
        )
    }
    pub fn create(
        path: &Path,
        id: &str,
        profile: &str,
        reason: &str,
        delta: Delta<'_>,
    ) -> Result<String> {
        Self::create_checked(path,id,profile,reason,delta,|_,_|Ok(()))
    }

    /// Validate the complete candidate before making its file visible.
    pub(crate) fn create_checked(
        path: &Path,
        id: &str,
        profile: &str,
        reason: &str,
        delta: Delta<'_>,
        validate: impl FnOnce(&Package, &str) -> Result<()>,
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
        let mut m = json!({"version":2,"id":id,"profile":profile,"objects":{},"resources":{},"dependencies":{},"embedded":{},"entrypoints":[],"metadata":{},"parent":null,"reason":reason});
        Self::apply_delta(&tx, &mut m, delta)?;
        let rev = Self::record(&tx, "main", &m)?;
        tx.commit()?;
        drop(db);
        {
            let verified = Self::open(tmp.path())?;
            verified.manifest(&rev)?;
            validate(&verified,&rev)?;
        }
        tmp.persist_noclobber(path)?;
        Ok(rev)
    }
    fn put_object(tx: &rusqlite::Transaction, m: &mut Value, o: &Value) -> Result<()> {
        crate::schema::object(o)?;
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
    fn block_into(tx: &rusqlite::Transaction, data: &[u8]) -> Result<String> {
        use std::io::Write;
        let key = hash(data);
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
        encoder.write_all(data)?;
        let compressed = encoder.finish()?;
        let (codec, encoded) = if compressed.len() < data.len() {
            ("zlib", compressed.as_slice())
        } else {
            ("raw", data)
        };
        tx.execute(
            "INSERT OR IGNORE INTO blocks VALUES(?,?,?,?)",
            params![key, codec, data.len(), encoded],
        )?;
        Ok(key)
    }
    fn apply_delta(tx: &rusqlite::Transaction, m: &mut Value, delta: Delta<'_>) -> Result<()> {
        use std::collections::BTreeSet;
        use std::io::Read;
        let mut seen = BTreeSet::new();
        for o in delta.objects {
            if !seen.insert(o["id"].as_str().ok_or("E_SCHEMA")?) {
                return Err("E_COLLISION: duplicate object".into());
            }
            Self::put_object(tx, m, o)?;
        }
        let mut names = BTreeSet::new();
        for (name, stream) in delta.resources {
            if !ident(name) || !names.insert(name) {
                return Err("E_COLLISION: resource name".into());
            }
            let mut chunks = vec![];
            let mut size = 0u64;
            let mut raw = Vec::with_capacity(crate::CHUNK);
            loop {
                raw.clear();
                stream.take(crate::CHUNK as u64).read_to_end(&mut raw)?;
                if raw.is_empty() {
                    break;
                }
                size = size
                    .checked_add(raw.len() as u64)
                    .filter(|n| *n <= 9_007_199_254_740_991)
                    .ok_or("E_LIMIT")?;
                chunks.push(Self::block_into(tx, &raw)?);
            }
            m["resources"][name] = json!({"chunks":chunks,"size":size});
        }
        for (source, pin) in delta.embedded {
            if source.1.is_some() {
                return Err("E_COMPATIBILITY: migrate historical snapshot before embedding".into());
            }
            let child = source.manifest(pin)?;
            let id = child["id"].as_str().ok_or("E_TYPE")?;
            if m["id"] == id {
                return Err("E_DEP: self-embedding".into());
            }
            let mut pending = vec![pin.to_owned()];
            let mut visited = BTreeSet::new();
            while let Some(rev) = pending.pop() {
                if !visited.insert(rev.clone()) {
                    continue;
                }
                let manifest = source.manifest(&rev)?;
                for id in manifest["objects"].as_object().ok_or("E_SCHEMA")?.keys() {
                    let obj = source.object(&rev, id)?;
                    let raw = canonical(&obj)?.into_bytes();
                    Self::block_into(tx, &raw)?;
                }
                for desc in manifest["resources"]
                    .as_object()
                    .ok_or("E_SCHEMA")?
                    .values()
                {
                    for k in desc["chunks"].as_array().ok_or("E_INDEX")? {
                        let raw = source.block(k.as_str().ok_or("E_INDEX")?, crate::CHUNK)?;
                        Self::block_into(tx, &raw)?;
                    }
                }
                if let Some(parent) = manifest["parent"].as_str() {
                    if source.manifest(parent)?["id"] != manifest["id"] {
                        return Err("E_INTEGRITY: parent identity".into());
                    }
                    pending.push(parent.into())
                }
                for (id, k) in manifest["embedded"].as_object().ok_or("E_SCHEMA")? {
                    let key = k.as_str().ok_or("E_INDEX")?;
                    if source.manifest(key)?["id"] != *id {
                        return Err("E_INTEGRITY: nested identity".into());
                    }
                    pending.push(key.into())
                }
                tx.execute(
                    "INSERT OR IGNORE INTO snapshots VALUES(?,?)",
                    params![rev, canonical(&manifest)?.into_bytes()],
                )?;
            }
            m["embedded"][id] = json!(pin);
        }
        for (key, value) in [
            ("dependencies", delta.dependencies),
            ("metadata", delta.metadata),
            ("entrypoints", delta.entrypoints),
        ] {
            if let Some(v) = value {
                m[key] = v;
            }
        }
        crate::schema::manifest(m)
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
        if self.1.is_some() {
            return Err("E_COMPATIBILITY: migrate legacy package before editing".into());
        }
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
        self.commit(
            branch,
            expected,
            reason,
            Delta {
                objects,
                ..Default::default()
            },
        )
    }
    pub fn commit(
        &self,
        branch: &str,
        expected: &str,
        reason: &str,
        delta: Delta<'_>,
    ) -> Result<String> {
        let mut db = self.writer()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::guard(&tx, branch, Some(expected))?;
        let mut m = self.manifest(expected)?;
        Self::apply_delta(&tx, &mut m, delta)?;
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
    /// Restore a known direct child without losing immutable revision history.
    pub fn redo(&self, branch: &str, expected: &str, target: &str) -> Result<()> {
        let mut db = self.writer()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::guard(&tx, branch, Some(expected))?;
        let parent = self.manifest(expected)?;
        let child = self.manifest(target)?;
        if child["parent"] != expected || child["id"] != parent["id"]
            || child["profile"] != parent["profile"]
        {
            return Err("E_AUTHORITY: redo target is not a direct child".into());
        }
        tx.execute("UPDATE heads SET hash=? WHERE name=?", [target, branch])?;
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
