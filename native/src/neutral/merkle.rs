//! Persistent, hash-addressed AVL maps. An update creates O(log N) native nodes
//! and leaves prior roots readable. Admission verifies order, counts, heights,
//! balance and every visited digest before exact range/completeness claims.
use super::{cbor::{self, Limits, Value}, closure::ChunkRef, identity::Digest, ChunkKind, ChunkRead, ChunkWrite};
use crate::Result;
use std::{cmp::Ordering, collections::{BTreeMap, BTreeSet}, sync::atomic::{AtomicBool, Ordering as AtomicOrdering}};

const MAX_KEY: usize = 4096;
const MAX_HEIGHT: usize = 128;

#[derive(Clone, Debug)]
struct Node {
    key: Vec<u8>, value: Digest, left: Option<Digest>, right: Option<Digest>,
    height: u32, count: u64, min: Vec<u8>, max: Vec<u8>,
}
fn optional(value: Option<Digest>) -> Value { value.map_or(Value::Null, Digest::value) }
fn read_optional(value: &Value) -> Result<Option<Digest>> { if *value == Value::Null { Ok(None) } else { Ok(Some(Digest::from_value(value)?)) } }
impl Node {
    fn bytes(&self) -> Result<Vec<u8>> {
        cbor::encode(&Value::Array(vec![Value::Unsigned(1), Value::Bytes(self.key.clone()), self.value.value(),
            optional(self.left), optional(self.right), Value::Unsigned(u64::from(self.height)), Value::Unsigned(self.count),
            Value::Bytes(self.min.clone()), Value::Bytes(self.max.clone())]), Limits { bytes: 16 << 10, items: 32, depth: 4 })
    }
    fn parse(bytes: &[u8]) -> Result<Self> {
        let value = cbor::decode(bytes, Limits { bytes: 16 << 10, items: 32, depth: 4 })?;
        let a = value.array()?;
        if a.len() != 9 || a[0].unsigned()? != 1 { return Err("E_MERKLE: node schema".into()); }
        let node = Self { key: a[1].bytes()?.to_vec(), value: Digest::from_value(&a[2])?, left: read_optional(&a[3])?, right: read_optional(&a[4])?,
            height: u32::try_from(a[5].unsigned()?)?, count: a[6].unsigned()?, min: a[7].bytes()?.to_vec(), max: a[8].bytes()?.to_vec() };
        if node.key.is_empty() || node.key.len() > MAX_KEY || node.min.is_empty() || node.min.len() > MAX_KEY || node.max.len() > MAX_KEY ||
            node.min > node.key || node.max < node.key || node.count == 0 || node.height == 0 || node.height as usize > MAX_HEIGHT {
            return Err("E_MERKLE: node bounds".into());
        }
        Ok(node)
    }
}

fn load(store: &impl ChunkRead, digest: Digest) -> Result<Node> {
    let chunk = store.get(digest)?;
    if chunk.kind != ChunkKind::MERKLE || chunk.digest() != digest { return Err("E_INTEGRITY: Merkle node".into()); }
    Node::parse(&chunk.bytes)
}
fn child(store: &impl ChunkRead, digest: Option<Digest>) -> Result<Option<Node>> { digest.map(|digest| load(store, digest)).transpose() }
fn height(node: &Option<Node>) -> u32 { node.as_ref().map_or(0, |node| node.height) }
fn count(node: &Option<Node>) -> u64 { node.as_ref().map_or(0, |node| node.count) }

fn construct(store: &impl ChunkRead, key: Vec<u8>, value: Digest, left: Option<Digest>, right: Option<Digest>) -> Result<Node> {
    let l = child(store, left)?; let r = child(store, right)?;
    if l.as_ref().is_some_and(|node| node.max >= key) || r.as_ref().is_some_and(|node| node.min <= key) {
        return Err("E_MERKLE: child order".into());
    }
    let h = height(&l).max(height(&r)).checked_add(1).filter(|n| *n as usize <= MAX_HEIGHT).ok_or("E_LIMIT: Merkle height")?;
    let n = count(&l).checked_add(count(&r)).and_then(|n| n.checked_add(1)).ok_or("E_LIMIT: Merkle count")?;
    Ok(Node { min: l.map_or_else(|| key.clone(), |node| node.min), max: r.map_or_else(|| key.clone(), |node| node.max), key, value, left, right, height: h, count: n })
}
fn save(store: &mut impl ChunkWrite, node: &Node) -> Result<Digest> { store.put(ChunkKind::MERKLE, &node.bytes()?) }

fn rotate_left(store: &mut impl ChunkWrite, node: Node) -> Result<Digest> {
    let right = load(store, node.right.ok_or("E_MERKLE: left rotation")?)?;
    let old = construct(store, node.key, node.value, node.left, right.left)?;
    let left = save(store, &old)?;
    let new = construct(store, right.key, right.value, Some(left), right.right)?;
    save(store, &new)
}
fn rotate_right(store: &mut impl ChunkWrite, node: Node) -> Result<Digest> {
    let left = load(store, node.left.ok_or("E_MERKLE: right rotation")?)?;
    let old = construct(store, node.key, node.value, left.right, node.right)?;
    let right = save(store, &old)?;
    let new = construct(store, left.key, left.value, left.left, Some(right))?;
    save(store, &new)
}
fn balance(store: &mut impl ChunkWrite, mut node: Node) -> Result<Digest> {
    let left = child(store, node.left)?; let right = child(store, node.right)?;
    let delta = i64::from(height(&left)) - i64::from(height(&right));
    if delta.abs() > 2 { return Err("E_MERKLE: unadmitted unbalanced tree".into()); }
    if delta > 1 {
        let left = left.ok_or("E_MERKLE: balance left")?;
        if height(&child(store, left.right)?) > height(&child(store, left.left)?) {
            node.left = Some(rotate_left(store, left)?);
            node = construct(store, node.key, node.value, node.left, node.right)?;
        }
        rotate_right(store, node)
    } else if delta < -1 {
        let right = right.ok_or("E_MERKLE: balance right")?;
        if height(&child(store, right.left)?) > height(&child(store, right.right)?) {
            node.right = Some(rotate_right(store, right)?);
            node = construct(store, node.key, node.value, node.left, node.right)?;
        }
        rotate_left(store, node)
    } else { save(store, &node) }
}

fn put(store: &mut impl ChunkWrite, root: Option<Digest>, key: &[u8], value: Digest, depth: usize) -> Result<Digest> {
    if depth > MAX_HEIGHT { return Err("E_LIMIT: Merkle mutation depth".into()); }
    let Some(root) = root else {
        let node = construct(store, key.to_vec(), value, None, None)?;
        return save(store, &node);
    };
    let node = load(store, root)?;
    let (left, right, value) = match key.cmp(&node.key) {
        Ordering::Less => (Some(put(store, node.left, key, value, depth + 1)?), node.right, node.value),
        Ordering::Greater => (node.left, Some(put(store, node.right, key, value, depth + 1)?), node.value),
        Ordering::Equal => { if value == node.value { return Ok(root); } (node.left, node.right, value) },
    };
    let node = construct(store, node.key, value, left, right)?;
    balance(store, node)
}
fn minimum(store: &impl ChunkRead, mut root: Digest, depth: usize) -> Result<Node> {
    for _ in depth..=MAX_HEIGHT {
        let node = load(store, root)?;
        if let Some(left) = node.left { root = left; } else { return Ok(node); }
    }
    Err("E_LIMIT: Merkle minimum depth".into())
}
fn remove(store: &mut impl ChunkWrite, root: Option<Digest>, key: &[u8], depth: usize) -> Result<Option<Digest>> {
    if depth > MAX_HEIGHT { return Err("E_LIMIT: Merkle mutation depth".into()); }
    let Some(root) = root else { return Ok(None); };
    let node = load(store, root)?;
    let updated = match key.cmp(&node.key) {
        Ordering::Less => {
            let left = remove(store, node.left, key, depth + 1)?;
            if left == node.left { return Ok(Some(root)); }
            construct(store, node.key, node.value, left, node.right)?
        },
        Ordering::Greater => {
            let right = remove(store, node.right, key, depth + 1)?;
            if right == node.right { return Ok(Some(root)); }
            construct(store, node.key, node.value, node.left, right)?
        },
        Ordering::Equal => {
            match (node.left, node.right) {
                (None, _) => return Ok(node.right), (_, None) => return Ok(node.left),
                (_, Some(right)) => {
                    let successor = minimum(store, right, depth + 1)?;
                    let remainder = remove(store, Some(right), &successor.key, depth + 1)?;
                    construct(store, successor.key, successor.value, node.left, remainder)?
                },
            }
        },
    };
    Ok(Some(balance(store, updated)?))
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MerkleMap { pub root: Option<Digest> }

#[derive(Clone, Debug)]
pub struct Verification { pub root: Option<Digest>, pub entries: u64, pub height: u32, pub nodes_read: usize }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RangeCursor { pub root: Option<Digest>, pub after: Vec<u8>, pub end_exclusive: Option<Vec<u8>> }

#[derive(Clone, Debug)]
pub struct RangePage { pub entries: Vec<(Vec<u8>, Digest)>, pub next: Option<RangeCursor>, pub nodes_read: usize }

impl MerkleMap {
    pub fn get(&self, store: &impl ChunkRead, key: &[u8]) -> Result<Option<Digest>> {
        let mut current = self.root;
        let mut low: Option<Vec<u8>> = None; let mut high: Option<Vec<u8>> = None;
        for _ in 0..=MAX_HEIGHT {
            let Some(root) = current else { return Ok(None); };
            let node = load(store, root)?;
            if low.as_ref().is_some_and(|bound| node.min <= *bound) || high.as_ref().is_some_and(|bound| node.max >= *bound) {
                return Err("E_MERKLE: search path order".into());
            }
            match key.cmp(&node.key) {
                Ordering::Less => { high = Some(node.key); current = node.left; },
                Ordering::Greater => { low = Some(node.key); current = node.right; },
                Ordering::Equal => return Ok(Some(node.value)),
            }
        }
        Err("E_LIMIT: Merkle lookup depth".into())
    }
    pub fn insert(&self, store: &mut impl ChunkWrite, key: &[u8], value: Digest) -> Result<Self> {
        if key.is_empty() || key.len() > MAX_KEY { return Err("E_MERKLE: key extent".into()); }
        Ok(Self { root: Some(put(store, self.root, key, value, 0)?) })
    }
    pub fn remove(&self, store: &mut impl ChunkWrite, key: &[u8]) -> Result<Self> {
        if key.is_empty() || key.len() > MAX_KEY { return Err("E_MERKLE: key extent".into()); }
        Ok(Self { root: remove(store, self.root, key, 0)? })
    }
    /// Ordered mutation input makes work deterministic and disallows accidental
    /// last-writer-wins behavior for duplicate keys in one patch.
    pub fn update(&self, store: &mut impl ChunkWrite, changes: &BTreeMap<Vec<u8>, Option<Digest>>, cancel: &AtomicBool) -> Result<Self> {
        let mut map = *self;
        for (key, value) in changes {
            if cancel.load(AtomicOrdering::Acquire) { return Err("E_CANCELLED: Merkle update".into()); }
            map = match value { Some(value) => map.insert(store, key, *value)?, None => map.remove(store, key)? };
        }
        Ok(map)
    }
    pub fn verify(&self, store: &impl ChunkRead, max_nodes: usize, cancel: &AtomicBool) -> Result<Verification> {
        self.verify_bounded(store,max_nodes,16<<20,cancel)
    }
    /// Full imported-index admission retains only the current path and its
    /// checked child summaries. A collection-sized map does not allocate a
    /// second in-memory map merely to establish exact absence/range semantics.
    pub fn verify_bounded(&self,store:&impl ChunkRead,max_nodes:usize,max_memory:usize,cancel:&AtomicBool)->Result<Verification>{
        self.verify_keys(store,max_nodes,max_memory,cancel,&|_|Ok(()))
    }
    /// A native typed table may impose a stronger key contract in addition to
    /// canonical AVL order; its cached admission must include that contract.
    pub fn verify_keys(&self,store:&impl ChunkRead,max_nodes:usize,max_memory:usize,cancel:&AtomicBool,check_key:&impl Fn(&[u8])->Result<()>)->Result<Verification>{
        fn size(node:&Node)->usize{std::mem::size_of::<Node>()+node.key.capacity()+node.min.capacity()+node.max.capacity()}
        fn walk(store:&impl ChunkRead,digest:Digest,depth:usize,active:&mut BTreeSet<Digest>,reads:&mut usize,
            live:&mut usize,max_nodes:usize,max_memory:usize,cancel:&AtomicBool,check_key:&impl Fn(&[u8])->Result<()>)->Result<Node>{
            if cancel.load(AtomicOrdering::Acquire){return Err("E_CANCELLED: Merkle admission".into());}
            if depth>MAX_HEIGHT{return Err("E_LIMIT: Merkle admission depth".into());}
            *reads=reads.checked_add(1).filter(|n|*n<=max_nodes).ok_or("E_LIMIT: Merkle admission node budget")?;
            // A node body is capped at 16 KiB. This reservation also covers its
            // temporary CBOR value and node-key copies during decoding.
            if live.checked_add(64<<10).is_none_or(|n|n>max_memory){return Err("E_LIMIT: Merkle admission live memory".into());}
            if !active.insert(digest){return Err("E_MERKLE: cyclic index".into());}
            let chunk=store.get_bounded(digest,(max_memory-*live)as u64,cancel)?;
            if chunk.kind!=ChunkKind::MERKLE||chunk.digest()!=digest{return Err("E_INTEGRITY: Merkle admission node".into());}
            let node=Node::parse(&chunk.bytes)?;drop(chunk);check_key(&node.key)?;*live=live.checked_add(size(&node)+128).ok_or("E_LIMIT: Merkle retained path")?;
            let l=node.left.map(|child|walk(store,child,depth+1,active,reads,live,max_nodes,max_memory,cancel,check_key)).transpose()?;
            let r=node.right.map(|child|walk(store,child,depth+1,active,reads,live,max_nodes,max_memory,cancel,check_key)).transpose()?;
            let actual=count(&l).checked_add(count(&r)).and_then(|n|n.checked_add(1)).ok_or("E_LIMIT: Merkle count")?;
            if (i64::from(height(&l))-i64::from(height(&r))).abs()>1||node.height!=1+height(&l).max(height(&r))||node.count!=actual||
                l.as_ref().is_some_and(|left|left.max>=node.key)||r.as_ref().is_some_and(|right|right.min<=node.key)||
                node.min.as_slice()!=l.as_ref().map_or(node.key.as_slice(),|left|left.min.as_slice())||
                node.max.as_slice()!=r.as_ref().map_or(node.key.as_slice(),|right|right.max.as_slice()){
                return Err("E_MERKLE: invalid ordered balanced subtree".into());
            }
            *live=live.checked_sub(l.as_ref().map_or(0,size)+r.as_ref().map_or(0,size)+128).ok_or("E_INTERNAL: Merkle path liveness")?;
            active.remove(&digest);Ok(node)
        }
        let Some(root)=self.root else{return Ok(Verification{root:None,entries:0,height:0,nodes_read:0});};
        let mut reads=0;let node=walk(store,root,0,&mut BTreeSet::new(),&mut reads,&mut 0,max_nodes,max_memory,cancel,check_key)?;
        Ok(Verification{root:self.root,entries:node.count,height:node.height,nodes_read:reads})
    }
    /// A bounded in-order read. A continuation pins the exact immutable root,
    /// so pagination cannot silently switch to a newer table revision.
    pub fn range(&self, store: &impl ChunkRead, start_inclusive: &[u8], end_exclusive: Option<&[u8]>,
        cursor: Option<&RangeCursor>, limit: usize, max_nodes: usize, cancel: &AtomicBool) -> Result<RangePage> {
        if limit == 0 || limit > 100_000 { return Err("E_LIMIT: Merkle range page size".into()); }
        if let Some(cursor) = cursor {
            if cursor.root != self.root || cursor.end_exclusive.as_deref() != end_exclusive || cursor.after.as_slice() < start_inclusive {
                return Err("E_CONFLICT: Merkle range cursor scope".into());
            }
        }
        let lower = cursor.map_or(start_inclusive, |cursor| cursor.after.as_slice());
        let exclusive = cursor.is_some();
        let mut current = self.root; let mut stack: Vec<Node> = Vec::new(); let mut reads = 0usize;
        let mut entries = Vec::new(); let mut more = false;
        loop {
            if cancel.load(AtomicOrdering::Acquire) { return Err("E_CANCELLED: Merkle range".into()); }
            while let Some(digest) = current {
                reads = reads.checked_add(1).filter(|n| *n <= max_nodes).ok_or("E_LIMIT: Merkle range nodes")?;
                if stack.len() > MAX_HEIGHT { return Err("E_LIMIT: Merkle range depth".into()); }
                let node = load(store, digest)?;
                if node.key.as_slice() < lower || (exclusive && node.key.as_slice() == lower) { current = node.right; }
                else { current = node.left; stack.push(node); }
            }
            let Some(node) = stack.pop() else { break; };
            if end_exclusive.is_some_and(|end| node.key.as_slice() >= end) { break; }
            if entries.len() == limit { more = true; break; }
            current = node.right;
            entries.push((node.key, node.value));
        }
        let next = if more { Some(RangeCursor { root: self.root, after: entries.last().ok_or("E_MERKLE: empty continuation")?.0.clone(), end_exclusive: end_exclusive.map(<[u8]>::to_vec) }) } else { None };
        Ok(RangePage { entries, next, nodes_read: reads })
    }
}

pub(crate) fn dependencies(bytes: &[u8]) -> Result<Vec<(Digest, Option<ChunkRef>)>> {
    let node = Node::parse(bytes)?;
    let mut dependencies = vec![(node.value, None)];
    dependencies.extend(node.left.into_iter().chain(node.right).map(|d| (d, None)));
    Ok(dependencies)
}
