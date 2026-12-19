//! Data-only opening for ordinary Create. The host chooses local descriptors.
//! A selected file cannot grant machine authority, select an account, name a
//! host path, or import arbitrary code into another Executable.
use crate::{
    native_session::{decode_projection, native_value},
    neutral::{
        cbor, container::{ReadLimits, Reader, Writer},
        identity::{AuthorityScope, Export, Genesis, Profile, RevisionManifest, SignedManifest, TrustedKeys},
        merkle::MerkleMap, ChunkKind, ChunkRead, ChunkWrite, Digest, SemanticId,
    },
    Result,
};
use ed25519_dalek::SigningKey;
use serde_json::{json, Value};
use sha2::{Digest as Hash, Sha256};
use std::{
    collections::BTreeSet,
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

const FORMAT: &str = "asterion.knowledge-run/1";
const OPERATION: &str = "knowledge.compose";
const PROFILE: &str = "asterion.profile";
const MEMORY: u64 = 128 << 20;

fn open(path: &Path) -> Result<Reader> {
    let source = Reader::inspect(path, ReadLimits::default())?;
    if source.recovery().ignored_tail_bytes != 0 {
        return Err("Incomplete Knowledge revision. Restore the exact file.".into());
    }
    let signed = source.manifest();
    crate::native_construct::deny_clinical_publication(&signed.manifest)?;
    match signed.manifest.profile {
        Some(Profile::Knowledge(1..=6) | Profile::Executable(1..=9)) => (),
        _ => return Err("Choose ordinary Knowledge or a saved Executable".into()),
    }
    // Inspection authenticates an origin, without admitting it to the trust
    // store. Only a scoped publication matching this file's genesis is read.
    let origin = source.get(signed.manifest.genesis)?;
    if origin.kind != ChunkKind::AUTHORITY {
        return Err("Missing publication origin".into());
    }
    let genesis = Genesis::from_bytes(&origin.bytes)?;
    let mut keys = TrustedKeys::default();
    keys.keys.insert(genesis.namespace, BTreeSet::from([genesis.key]));
    keys.authorize(signed)?;
    Ok(source)
}

fn record(source: &Reader, table: &str, id: SemanticId, kind: ChunkKind) -> Result<Value> {
    let manifest = &source.manifest().manifest;
    if id.namespace != manifest.namespace { return Err("Foreign profile object".into()); }
    let cancel = AtomicBool::new(false);
    source.verify_semantic_index(table, source, ReadLimits::default().directory_entries,
                                 MEMORY as usize, &cancel)?;
    let map = MerkleMap { root: manifest.semantic_roots.get(table).copied() };
    let hash = map.get(source, &id.key())?.ok_or("Missing signed profile object")?;
    let chunk = source.get_bounded(hash, MEMORY, &cancel)?;
    if chunk.kind != kind { return Err("Profile record type mismatch".into()); }
    let row = decode_projection(&chunk.bytes, MEMORY)?;
    if row["id"] != id.to_string() { return Err("Profile record identity mismatch".into()); }
    Ok(row)
}

fn fields(source: &Reader) -> Result<Value> {
    let manifest = &source.manifest().manifest;
    let export = manifest.exports.get(PROFILE).ok_or("Missing derivative profile")?;
    let row = record(source, "objects", export.object, ChunkKind::OBJECT)?;
    if row["type"] != "asterion:profile" { return Err("Invalid derivative profile".into()); }
    let data = &row["payload"]["data"];
    let mut fields = data.get("knowledgeRun").or_else(|| data.get("production"))
        .or_else(|| data.get("instructions").filter(|v| v.is_object())).unwrap_or(data).clone();
    if !fields.is_object() { return Err("Missing Knowledge instructions".into()); }
    if fields.get("text").is_none() {
        if let Some(text) = data.get("text").or_else(||row["payload"].get("content")).and_then(Value::as_str) {
            fields["text"] = json!(text);
        }
    }
    if fields.get("originals").is_none() && data["originals"].is_array() {
        fields["originals"] = data["originals"].clone();
    }
    if let Some(study) = data.get("visualStudy") {
        if study["model"].is_object() && !fields["conditions"].is_array() {
            let mut rule = study.clone();
            rule["strength"] = json!(1);
            fields["conditions"] = json!([rule]);
        }
    }
    Ok(fields)
}

pub(crate) fn read_fields(path: &Path) -> Result<Value> {
    let source = open(path)?;
    let mut result = fields(&source)?;
    if let Some(Profile::Executable(n)) = source.manifest().manifest.profile {
        result["tool"] = json!(format!("E{n:02}"));
    }
    Ok(result)
}

pub(crate) fn inspect(path: &Path) -> Result<Value> {
    let source = open(path)?;
    let m = &source.manifest().manifest;
    let profile = m.profile.ok_or("Missing derivative")?;
    let data = fields(&source)?;
    let executable = matches!(profile, Profile::Executable(_));
    if executable && (data["schema"] != FORMAT || !m.exports.contains_key(OPERATION)) {
        return Err("This edition belongs to the existing signed workspace".into());
    }
    Ok(json!({"namespace":m.namespace.to_string(),"revision":source.revision().to_string(),
        "profile":profile.to_string(),"fields":data,"executable":executable}))
}

// Stream every referenced chunk in order, even when the original exceeds
// the size of one neutral record. No preview or URL fallback is permitted.
pub(crate) fn extract(path: &Path, index: usize, target: &Path) -> Result<()> {
    let source = open(path)?;
    let data = fields(&source)?;
    let original = &data["originals"][index];
    let refs = original["chunks"].as_array().ok_or("Missing embedded original")?;
    let mut output = File::create_new(target)?;
    let mut hash = Sha256::new();
    let mut length = 0u64;
    let cancel = AtomicBool::new(false);
    for entry in refs {
        let digest: Digest = entry["chunk"].as_str().ok_or("Missing input digest")?.parse()?;
        let reference = source.reference(digest)?;
        if reference.kind != ChunkKind::NATIVE || entry["kind"] != 6 ||
            entry["bytes"].as_u64() != Some(reference.raw_bytes) {
            return Err("Original chunk descriptor changed".into());
        }
        source.visit_native_metered(digest,MEMORY,&cancel,&|_,_|Ok(()),&mut |bytes|{
            output.write_all(bytes)?;
            hash.update(bytes);
            length = length.checked_add(bytes.len() as u64).ok_or("Invalid input size")?;
            Ok(())
        })?;
    }
    if length == 0 || original["bytes"].as_u64() != Some(length) ||
        original["sha256"] != format!("{:x}",hash.finalize()) {
        return Err("Embedded original does not match the Knowledge file".into());
    }
    output.sync_all()?;
    Ok(())
}

fn embed(writer: &mut Writer, originals: &[PathBuf]) -> Result<Value> {
    let mut block = vec![0u8; 1 << 20];
    let mut items = Vec::new();
    for path in originals {
        let mut input = File::open(path)?;
        let mut hash = Sha256::new();
        let mut chunks = Vec::new();
        let mut bytes = 0u64;
        loop {
            let n = input.read(&mut block)?;
            if n==0 {break;}
            hash.update(&block[..n]);
            let digest = writer.put(ChunkKind::NATIVE, &block[..n])?;
            chunks.push(json!({"chunk":digest.to_string(),"kind":6,"bytes":n}));
            bytes = bytes.checked_add(n as u64).ok_or("Original extent overflow")?;
        }
        if bytes==0 || bytes!=input.metadata()?.len() {return Err("Incomplete original".into());}
        items.push(json!({"sha256":format!("{:x}",hash.finalize()),"bytes":bytes,"chunks":chunks}));
    }
    Ok(Value::Array(items))
}

fn encoded(value: &Value) -> Result<Vec<u8>> {
    cbor::encode(&native_value(value)?, Default::default())
}

fn add_record(writer: &mut Writer, manifest: &mut RevisionManifest, id: SemanticId,
              mechanism: bool, ty: &str, payload: Value) -> Result<()> {
    let (table, name, kind) = if mechanism {("mechanisms","Mechanism",ChunkKind::MECHANISM)}
        else {("objects","Object",ChunkKind::OBJECT)};
    let row=json!({"id":id.to_string(),"kind":name,"type":ty,"payload":payload});
    let digest=writer.put(kind,&encoded(&row)?)?;
    let map=MerkleMap{root:manifest.semantic_roots.get(table).copied()};
    let next=map.insert(writer,&id.key(),digest)?;
    manifest.semantic_roots.insert(table.into(),next.root.ok_or("Absent record root")?);
    Ok(())
}

fn composition(defaults: &Value) -> Value {
    // A real, portable typed program. Call-time Knowledge takes precedence
    // over the edition's learned defaults. It has no effects or imports.
    json!({"schema":"asterion.program/1","numericPolicy":"strict-reference-v1",
        "body":{"op":"record","fields":{"instructions":{"op":"merge","replace":true,
           "args":[{"op":"const","value":defaults},{"op":"input","path":"/knowledge"}]}}}})
}

fn evaluate(program:&Value, knowledge:&Value) -> Result<Value> {
    let cancel=AtomicBool::new(false);
    let mut budget=crate::operative::Budget::new(crate::operative::Limits::signed_construction(),&cancel);
    let input=json!({"knowledge":knowledge});
    let mut deny=|_:u32,_:&Value,_:u64,_:u64| -> Result<(Value,u64)> {
        Err("A composition cannot invoke an external operation".into())
    };
    let mut result=crate::native_program::execute(program,&input,&mut budget,&mut deny)?;
    if !result["instructions"].is_object() {return Err("Invalid Executable result".into());}
    Ok(result["instructions"].take())
}

pub(crate) fn apply(path:&Path, tool:&str, knowledge:&Value) -> Result<Value> {
    let source=open(path)?;
    let m=&source.manifest().manifest;
    if m.profile!=Some(Profile::parse(tool)?) || !matches!(m.profile,Some(Profile::Executable(_))) {
        return Err("Saved Executable belongs to another tool".into());
    }
    let export=m.exports.get(OPERATION).ok_or("Missing composition mechanism")?;
    let mechanism=record(&source,"mechanisms",export.object,ChunkKind::MECHANISM)?;
    let id=mechanism["payload"]["program"].as_str().ok_or("Missing composition")?.parse()?;
    let program=record(&source,"objects",id,ChunkKind::OBJECT)?;
    let defaults=fields(&source)?;
    if defaults["schema"]!=FORMAT || program["type"]!="owned:native-program" ||
        program["payload"]!=composition(&defaults) {
        return Err("The selected program does not implement this Knowledge format".into());
    }
    evaluate(&program["payload"],knowledge)
}
