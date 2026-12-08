//! Independent read-only v2 kernel. Addresses are snapshot hashes, never filenames.
pub mod compiler;
pub mod neutral;
pub mod operative;
pub mod derivatives;
pub mod knowledge_native;
mod canonical_series;
mod canonical_catalog;
pub mod native_session;
pub(crate) mod native_open;
pub(crate) mod native_storage;
pub mod native_construct;
pub mod native_transactions;
pub mod native_tasks;
pub mod native_evolution;
pub mod native_kernels;
pub mod native_acceleration;
pub mod native_acceleration_android;
pub(crate) mod native_acceleration_qualification;
pub mod native_program;
pub(crate) mod native_independent_metrics;
pub mod owned_inference;
pub(crate) mod owned_backward;
pub mod owned_training;
pub(crate) mod owned_graph;
pub mod owned_decode;
pub mod owned_codec;
mod owned_gif;
pub mod owned_video;
pub(crate) mod owned_json;
pub mod owned_signal;
pub mod owned_mechanics;
pub mod owned_transport;
pub mod owned_inverse_transport;
pub mod owned_surface;
pub mod owned_poisson;
mod owned_skin;
mod owned_element;
mod owned_image_stream;
pub mod native_geometry;
pub mod neutral_view;
pub mod component;
pub mod component_binary;
pub mod execution_budget;
mod knowledge;
mod receipt_codec;
mod external_model;
pub mod scene_asset;
mod compute;
mod search;
pub mod executor;
pub mod persistence;
pub mod profiles;
mod linear_proof;
mod simulation;
mod model_graph;
use rusqlite::{limits::Limit, Connection, OpenFlags};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    io::{Read, Write},
    path::Path,
};
pub type Result<T> = std::result::Result<T, Box<dyn Error>>;
const CHUNK: usize = 1 << 20;
const META: usize = 32 * CHUNK;
const TABLES: [(&str, &str); 3] = [
    ("blocks", "CREATE TABLE blocks(hash TEXT PRIMARY KEY, codec TEXT NOT NULL, size INTEGER NOT NULL, payload BLOB NOT NULL) WITHOUT ROWID"),
    ("heads", "CREATE TABLE heads(name TEXT PRIMARY KEY, hash TEXT NOT NULL) WITHOUT ROWID"),
    ("snapshots", "CREATE TABLE snapshots(hash TEXT PRIMARY KEY, manifest BLOB NOT NULL) WITHOUT ROWID"),
];

pub fn canonical(v: &Value) -> Result<String> {
    Ok(match v {
        Value::Array(a) => format!(
            "[{}]",
            a.iter()
                .map(canonical)
                .collect::<Result<Vec<_>>>()?
                .join(",")
        ),
        Value::Object(o) => {
            let mut keys: Vec<_> = o.keys().collect();
            keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            let parts = keys
                .into_iter()
                .map(|k| {
                    Ok(format!(
                        "{}:{}",
                        canonical(&Value::String(k.clone()))?,
                        canonical(&o[k])?
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            format!("{{{}}}", parts.join(","))
        }
        Value::String(_) => {
            let mut s = String::new();
            for c in serde_json::to_string(v)?.chars() {
                if c < '\u{7f}' {
                    s.push(c)
                } else {
                    for unit in c.encode_utf16(&mut [0; 2]) {
                        s.push_str(&format!("\\u{unit:04x}"));
                    }
                }
            }
            s
        }
        Value::Number(n) => {
            let i = n.as_i64().ok_or("E_TYPE")?;
            if i.unsigned_abs() > 9_007_199_254_740_991 {
                return Err("E_TYPE".into());
            }
            i.to_string()
        }
        _ => v.to_string(),
    })
}

mod legacy;
mod legacy_metadata;
mod schema;
pub struct Package(Connection, Option<legacy::Legacy>);
impl Package {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let mut file = std::fs::File::open(&path)?;
        let mut header = [0u8; 16];
        file.read_exact(&mut header)?;
        if &header[..8] == b"ASTERION" {
            return Ok(Self(
                Connection::open_in_memory()?,
                Some(legacy::Legacy::open(file, header)?),
            ));
        }
        drop(file);
        let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let _ = c.set_limit(Limit::SQLITE_LIMIT_LENGTH, (META + CHUNK) as i32);
        c.execute_batch(
            "PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; PRAGMA mmap_size=0; PRAGMA cache_size=-2048;",
        )?;
        let pragma = |s| c.query_row(s, [], |r| r.get::<_, i64>(0));
        if pragma("PRAGMA application_id")? != 0x41535452 || pragma("PRAGMA user_version")? != 2 {
            return Err("E_HEADER".into());
        }
        let mut stmt=c.prepare("SELECT CASE WHEN length(name)<=128 THEN name END,CASE WHEN length(sql)<=8192 THEN sql END FROM sqlite_master ORDER BY name LIMIT 4")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if !rows
            .iter()
            .map(|(n, s)| (n.as_str(), s.as_str()))
            .eq(TABLES)
        {
            return Err("E_SCHEMA".into());
        }
        drop(stmt);
        Ok(Self(c, None))
    }
    pub fn head(&self, branch: &str) -> Result<String> {
        if let Some(l) = &self.1 {
            if branch == "main" {
                return Ok(l.id.clone());
            }
            return Err("E_DEP: historical branch".into());
        }
        Ok(self
            .0
            .query_row("SELECT hash FROM heads WHERE name=?", [branch], |r| {
                r.get(0)
            })?)
    }
    pub fn manifest(&self, rev: &str) -> Result<Value> {
        if let Some(l) = &self.1 {
            if rev == l.id {
                return Ok(l.manifest.clone());
            }
            return Err("E_INTEGRITY: historical pin".into());
        }
        let raw: Vec<u8> = self.0.query_row(
            "SELECT manifest FROM snapshots WHERE hash=? AND length(manifest)<=33554432",
            [rev],
            |r| r.get(0),
        )?;
        let m = Self::json(rev, &raw)?;
        schema::manifest(&m)?;
        Ok(m)
    }
    fn json(key:&str,data:&[u8])->Result<Value>{
        legacy_metadata::parse(data,Some(key),crate::operative::Limits::default().memory_bytes)
    }
    fn block(&self, key: &str, max: usize) -> Result<Vec<u8>> {
        let (codec,size,data):(String,usize,Vec<u8>)=self.0.query_row(
            "SELECT codec,size,payload FROM blocks WHERE hash=?1 AND size BETWEEN 0 AND ?2 AND length(payload)<=?2",
            rusqlite::params![key,max],|r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        let raw = match codec.as_str() {
            "raw" => data,
            "zlib" => {
                let mut buf=Vec::new();buf.try_reserve_exact(size)?;
                if buf.capacity()>size{return Err("E_RESOURCE_EXHAUSTED: exact compatibility codec buffer".into());}
                buf.resize(size,0);
                let mut d=flate2::read::ZlibDecoder::new(data.as_slice());
                d.read_exact(&mut buf)?;
                let mut extra=[0u8;1];
                if d.read(&mut extra)?!=0||d.total_in()!=data.len()as u64 {
                    return Err("E_INTEGRITY".into());
                }
                buf
            }
            _ => return Err("E_COMPONENT".into()),
        };
        if raw.len() != size || format!("{:x}", Sha256::digest(&raw)) != key {
            return Err("E_INTEGRITY".into());
        }
        Ok(raw)
    }
    pub fn object(&self, rev: &str, id: &str) -> Result<Value> {
        if let Some(l) = &self.1 {
            if rev == l.id {
                return l.object(id);
            }
            return Err("E_INTEGRITY: historical pin".into());
        }
        let m = self.manifest(rev)?;
        let key = m["objects"][id].as_str().ok_or("E_DEFINITION")?;
        let free=legacy_metadata::free_after(&m)?;
        // Stored and inflated buffers may coexist. Keep them inside the
        // workspace left by the actual manifest before asking SQLite to read.
        let maximum=usize::try_from(free/4)?.min(META);
        let obj=legacy_metadata::parse(&self.block(key,maximum)?,Some(key),free)?;
        if obj["id"].as_str() != Some(id) {
            return Err("E_INTEGRITY".into());
        }
        schema::object(&obj)?;
        Ok(obj)
    }
    pub fn range(
        &self,
        rev: &str,
        id: &str,
        start: u64,
        end: u64,
        mut sink: impl Write,
    ) -> Result<()> {
        let m = self.manifest(rev)?;
        if let Some(l) = &self.1 {
            return l.range(id, start, end, sink);
        }
        let r = &m["resources"][id];
        let size = r["size"].as_u64().ok_or("E_DEP")?;
        if start > end || end > size {
            return Err("E_RANGE".into());
        }
        let mut at = start;
        while at < end {
            let i = at / CHUNK as u64;
            let block = self.block(
                r["chunks"][usize::try_from(i)?].as_str().ok_or("E_INDEX")?,
                CHUNK,
            )?;
            if block.len() as u64 != (size - i * CHUNK as u64).min(CHUNK as u64) {
                return Err("E_INTEGRITY".into());
            }
            let offset = (at % CHUNK as u64) as usize;
            let length = (end - at).min((block.len() - offset) as u64) as usize;
            sink.write_all(&block[offset..offset + length])?;
            at += length as u64;
        }
        Ok(())
    }
}
mod android;
pub mod evolution;
pub mod host;
mod inspection;
pub mod media;
pub mod migrate;
#[cfg(feature = "desktop")]
pub mod playback;
pub mod scene;
mod semantic;
mod trust;
mod collaboration;
mod platform;
mod template;
pub mod session;
