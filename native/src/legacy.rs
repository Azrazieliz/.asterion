//! Read the original indexed header in place and verify its original whole-file pins.
use crate::{canonical, persistence::ident, session::string, Package, Result, META};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
};
pub(crate) struct Legacy {
    file: File,
    pub id: String,
    pub manifest: Value,
    extents: BTreeMap<String, (u64, u64)>,
    types: BTreeMap<String, String>,
}
fn digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}
impl Legacy {
    pub fn open(mut file: File, header: [u8; 16]) -> Result<Self> {
        if &header[..12] != b"ASTERION\0\x01\0\0" {
            return Err("E_HEADER: unsupported legacy version".into());
        }
        let n = u32::from_be_bytes(header[12..].try_into()?) as usize;
        if n > 8 << 20 {
            return Err("E_LIMIT: legacy manifest".into());
        }
        let mut raw = vec![0; n];
        file.read_exact(&mut raw)?;
        let m: Value = serde_json::from_slice(&raw)?;
        if canonical(&m)?.as_bytes() != raw || !ident(string(&m, "id")?) {
            return Err("E_ENCODING: legacy manifest".into());
        }
        let total = file.metadata()?.len();
        let mut hash = Sha256::new();
        hash.update(header);
        hash.update(&raw);
        std::io::copy(&mut file, &mut hash)?;
        let revision = format!("{:x}", hash.finalize());
        let prefix = 16 + n as u64;
        let mut pos = prefix;
        let mut extents = BTreeMap::new();
        let mut used = BTreeSet::new();
        let arr = |k: &str| {
            m[k].as_array()
                .filter(|v| v.len() <= 100000)
                .ok_or("E_INDEX: legacy array")
        };
        let mut prev = "";
        for e in arr("blocks")? {
            let key = string(e, "hash")?;
            let len = e["length"].as_u64().ok_or("E_INDEX")?;
            if key <= prev || !digest(key) || e["offset"].as_u64() != Some(pos - prefix) {
                return Err("E_INDEX: legacy extent".into());
            }
            prev = key;
            extents.insert(key.into(), (pos, len));
            pos = pos
                .checked_add(len)
                .filter(|p| *p <= total)
                .ok_or("E_INDEX")?;
        }
        if pos != total {
            return Err("E_INDEX: trailing legacy data".into());
        }
        let profile = string(&m, "profile")?;
        if !["asset", "state", "model", "intelligence", "knowledge"].contains(&profile)
            || !m["metadata"].is_object()
        {
            return Err("E_SCHEMA: legacy profile".into());
        }
        let mut index = json!({"version":1,"id":m["id"],"profile":if profile=="state"{"model"}else{profile},"legacyProfile":profile,"metadata":m["metadata"],"objects":{},"resources":{},"embedded":{},"dependencies":{},"entrypoints":m["entrypoints"],"parent":null,"legacyRevision":m["revision"]});
        let mut types = BTreeMap::new();
        for k in ["objects", "resources", "dependencies"] {
            let mut prev = "";
            for e in arr(k)? {
                let name = string(e, "id")?;
                let key = string(e, "hash")?;
                if !ident(name) || prev >= name || !digest(key) {
                    return Err("E_INDEX".into());
                }
                prev = name;
                if k == "dependencies" {
                    if m["id"] == name {
                        return Err("E_DEP: self import".into());
                    }
                    index[k][name] = json!(key);
                    continue;
                }
                let (_, len) = extents.get(key).ok_or("E_INDEX")?;
                used.insert(key);
                if k == "resources" {
                    index[k][name] = json!({"size":len,"hash":key});
                } else {
                    types.insert(name.into(), string(e, "type")?.into());
                    index[k][name] = json!(key);
                }
            }
        }
        let mut last = "";
        for e in arr("entrypoints")? {
            let id = e.as_str().ok_or("E_SCHEMA")?;
            if id <= last || types.get(id).map(String::as_str) != Some("core:operator") {
                return Err("E_SCHEMA: legacy entrypoint".into());
            }
            last = id;
        }
        if used.len() != extents.len() {
            return Err("E_INDEX: unreferenced block".into());
        }
        Ok(Self {
            file,
            id: revision,
            manifest: index,
            extents,
            types,
        })
    }
    pub fn object(&self, id: &str) -> Result<Value> {
        let key = self.manifest["objects"][id]
            .as_str()
            .ok_or("E_DEFINITION")?;
        let (off, n) = self.extents[key];
        if n > META as u64 {
            return Err("E_LIMIT: legacy object".into());
        }
        let mut b = vec![0; n as usize];
        let mut f = self.file.try_clone()?;
        f.seek(SeekFrom::Start(off))?;
        f.read_exact(&mut b)?;
        let o = Package::json(key, &b)?;
        if o["id"] != id || Some(string(&o, "type")?) != self.types.get(id).map(String::as_str) {
            return Err("E_INTEGRITY: legacy object".into());
        }
        Ok(o)
    }
    pub fn range(&self, id: &str, start: u64, end: u64, mut out: impl Write) -> Result<()> {
        let key = self.manifest["resources"][id]["hash"]
            .as_str()
            .ok_or("E_DEP: legacy resource")?;
        let (off, n) = self.extents[key];
        if start > end || end > n {
            return Err("E_RANGE".into());
        }
        let mut f = self.file.try_clone()?;
        f.seek(SeekFrom::Start(off))?;
        let mut tmp = tempfile::spooled_tempfile(1 << 20);
        let mut hash = Sha256::new();
        let mut buf = [0; 65536];
        let mut pos = 0;
        while pos < n {
            let next = (n - pos).min(buf.len() as u64) as usize;
            f.read_exact(&mut buf[..next])?;
            hash.update(&buf[..next]);
            let a = start.max(pos);
            let b = end.min(pos + next as u64);
            if a < b {
                tmp.write_all(&buf[(a - pos) as usize..(b - pos) as usize])?
            }
            pos += next as u64
        }
        if format!("{:x}", hash.finalize()) != key {
            return Err("E_INTEGRITY: legacy resource".into());
        }
        tmp.rewind()?;
        std::io::copy(&mut tmp, &mut out)?;
        Ok(())
    }
}
