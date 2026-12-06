//! Checkpoint 19 append container: 32-byte header, 56-byte record prefix,
//! 112-byte commit trailer. Readers never invoke file code during inspection.
//! A durable footer publishes staged immutable records. A torn append leaves
//! the last complete authorized commit available through bounded recovery.
use super::{cbor::{self, Limits as CborLimits, Value}, closure::{self, ChunkRef}, identity::{Digest, Genesis, SignedManifest}, Chunk, ChunkKind, ChunkRead, ChunkWrite};
use crate::Result;
use std::{collections::{BTreeMap, BTreeSet}, fs::{File, OpenOptions}, io::{Cursor, Read, Seek, SeekFrom, Write}, path::Path,
    sync::{Mutex, atomic::{AtomicBool, Ordering}}};

pub const HEADER_BYTES: u64 = 32;
pub const RECORD_BYTES: u64 = 56;
pub const TRAILER_BYTES: u64 = 112;
pub const MAGIC: &[u8; 8] = b"ASTERION";
pub const TRAILER_MAGIC: &[u8; 8] = b"ASTRCMT1";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Codec { Raw, Zstd(i32) }
impl Codec { fn code(self) -> u16 { match self { Self::Raw => 0, Self::Zstd(_) => 1 } } }

#[derive(Clone, Copy, Debug)]
pub struct ReadLimits {
    pub raw_record_bytes: u64,
    pub stored_record_bytes: u64,
    pub live_decode_bytes: u64,
    pub directory_bytes: u64,
    pub directory_entries: usize,
    pub recovery_scan_bytes: u64,
    pub recovery_candidates: usize,
    pub zstd_window_log: u32,
    pub closure_bytes: u64,
}
impl Default for ReadLimits {
    fn default() -> Self {
        Self { raw_record_bytes: 64 << 20, stored_record_bytes: 64 << 20, live_decode_bytes: 192 << 20,
            directory_bytes: 64 << 20, directory_entries: 1_000_000, recovery_scan_bytes: 8 << 20,
            recovery_candidates: 256, zstd_window_log: 25, closure_bytes: 64u64 << 30 }
    }
}
impl ReadLimits {
    fn validate(self) -> Result<()> {
        if self.raw_record_bytes == 0 || self.stored_record_bytes == 0 || self.directory_bytes == 0 ||
            self.directory_entries == 0 || self.recovery_candidates == 0 || !(10..=30).contains(&self.zstd_window_log) {
            return Err("E_LIMIT: invalid container read grant".into());
        }
        Ok(())
    }
    fn cbor(self) -> Result<CborLimits> {
        Ok(CborLimits { bytes: usize::try_from(self.directory_bytes)?,
            items: self.directory_entries.checked_mul(8).and_then(|n| n.checked_add(1)).ok_or("E_LIMIT: directory terms")?, depth: 8 })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Location { pub offset: u64, pub length: u64, pub kind: ChunkKind, pub raw_bytes: u64 }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Commit {
    pub trailer_offset: u64,
    pub locator_offset: u64,
    pub locator_length: u64,
    pub locator_digest: Digest,
    pub manifest_digest: Digest,
    pub previous_trailer: Option<u64>,
    pub committed_end: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityState { VerifiedOriginOnly, Authorized }

#[derive(Clone, Debug)]
pub struct Recovery {
    pub physical_bytes: u64,
    pub ignored_tail_bytes: u64,
    pub rejected_footer_candidates: usize,
    pub scan_bytes: u64,
}

pub struct Reader {
    file: Mutex<File>,
    limits: ReadLimits,
    directory: BTreeMap<Digest, Location>,
    manifest: SignedManifest,
    revision: Digest,
    commit: Commit,
    authority: AuthorityState,
    recovery: Recovery,
}

fn crc32c(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 { crc = (crc >> 1) ^ (0x82f6_3b78u32 & (0u32.wrapping_sub(crc & 1))); }
    }
    !crc
}
fn read_at(file: &mut File, offset: u64, bytes: &mut [u8]) -> Result<()> {
    file.seek(SeekFrom::Start(offset))?; file.read_exact(bytes)?; Ok(())
}
fn header(file: &mut File) -> Result<()> {
    let mut bytes = [0; HEADER_BYTES as usize]; read_at(file, 0, &mut bytes)?;
    if &bytes[..8] != MAGIC || u16::from_le_bytes(bytes[8..10].try_into()?) != 1 ||
        u16::from_le_bytes(bytes[10..12].try_into()?) != 0 || u32::from_le_bytes(bytes[12..16].try_into()?) != 0 ||
        u32::from_le_bytes(bytes[16..20].try_into()?) != HEADER_BYTES as u32 || bytes[20..].iter().any(|b| *b != 0) {
        return Err("E_UNSUPPORTED: neutral container header/profile".into());
    }
    Ok(())
}
pub fn is_neutral_header(bytes: &[u8]) -> bool {
    // The historical indexed-JSON file shares the eight-byte magic, but has
    // its accepted big-endian version prefix and JSON starting at byte 16.
    // The neutral header-width discriminator admits unknown neutral versions
    // to the explicit compatibility check without stealing legacy dispatch.
    bytes.len() >= 20 && &bytes[..8] == MAGIC && bytes[8..12] != [0,1,0,0] &&
        bytes[16..20] == [32,0,0,0]
}
fn header_bytes() -> [u8; HEADER_BYTES as usize] {
    let mut bytes = [0; HEADER_BYTES as usize]; bytes[..8].copy_from_slice(MAGIC);
    bytes[8..10].copy_from_slice(&1u16.to_le_bytes()); bytes[16..20].copy_from_slice(&(HEADER_BYTES as u32).to_le_bytes()); bytes
}
fn footer(file: &mut File, offset: u64, file_length: u64, limits: ReadLimits) -> Result<Commit> {
    if offset < HEADER_BYTES || offset.checked_add(TRAILER_BYTES).is_none_or(|end| end > file_length) { return Err("E_CONTAINER: trailer bounds".into()); }
    let mut bytes = [0; TRAILER_BYTES as usize]; read_at(file, offset, &mut bytes)?;
    if &bytes[..8] != TRAILER_MAGIC || bytes[108..].iter().any(|b| *b != 0) ||
        crc32c(&bytes[..104]) != u32::from_le_bytes(bytes[104..108].try_into()?) {
        return Err("E_CONTAINER: trailer magic, reserved bytes or CRC32C".into());
    }
    let locator_offset = u64::from_le_bytes(bytes[8..16].try_into()?);
    let locator_length = u64::from_le_bytes(bytes[16..24].try_into()?);
    let previous = u64::from_le_bytes(bytes[88..96].try_into()?);
    let committed_end = u64::from_le_bytes(bytes[96..104].try_into()?);
    if committed_end != offset.checked_add(TRAILER_BYTES).ok_or("E_CONTAINER: commit extent")? ||
        locator_offset < HEADER_BYTES || locator_length < RECORD_BYTES ||
        locator_length > limits.directory_bytes.checked_add(RECORD_BYTES).ok_or("E_LIMIT: directory bound")? ||
        locator_offset.checked_add(locator_length).is_none_or(|end| end > offset) ||
        (previous != u64::MAX && (previous < HEADER_BYTES || previous.checked_add(TRAILER_BYTES).is_none_or(|end| end > offset))) {
        return Err("E_CONTAINER: trailer ranges or previous pointer".into());
    }
    Ok(Commit { trailer_offset: offset, locator_offset, locator_length,
        locator_digest: Digest(bytes[24..56].try_into()?), manifest_digest: Digest(bytes[56..88].try_into()?),
        previous_trailer: (previous != u64::MAX).then_some(previous), committed_end })
}
fn footer_bytes(commit: &Commit) -> [u8; TRAILER_BYTES as usize] {
    let mut bytes = [0; TRAILER_BYTES as usize]; bytes[..8].copy_from_slice(TRAILER_MAGIC);
    bytes[8..16].copy_from_slice(&commit.locator_offset.to_le_bytes()); bytes[16..24].copy_from_slice(&commit.locator_length.to_le_bytes());
    bytes[24..56].copy_from_slice(&commit.locator_digest.0); bytes[56..88].copy_from_slice(&commit.manifest_digest.0);
    bytes[88..96].copy_from_slice(&commit.previous_trailer.unwrap_or(u64::MAX).to_le_bytes()); bytes[96..104].copy_from_slice(&commit.committed_end.to_le_bytes());
    let checksum = crc32c(&bytes[..104]); bytes[104..108].copy_from_slice(&checksum.to_le_bytes()); bytes
}

fn record(file: &mut File, digest: Digest, location: Location, bound: u64, limits: ReadLimits, locator: bool) -> Result<Chunk> {
    if location.offset < HEADER_BYTES || location.length < RECORD_BYTES || location.offset.checked_add(location.length).is_none_or(|end| end > bound) {
        return Err("E_CONTAINER: record bounds".into());
    }
    let mut prefix = [0; RECORD_BYTES as usize]; read_at(file, location.offset, &mut prefix)?;
    let kind = ChunkKind(u16::from_le_bytes(prefix[..2].try_into()?));
    let codec = u16::from_le_bytes(prefix[2..4].try_into()?);
    let flags = u32::from_le_bytes(prefix[4..8].try_into()?);
    let raw = u64::from_le_bytes(prefix[8..16].try_into()?); let stored = u64::from_le_bytes(prefix[16..24].try_into()?);
    let prefix_digest = Digest(prefix[24..56].try_into()?);
    let raw_limit = if locator { limits.directory_bytes } else { limits.raw_record_bytes };
    let stored_limit = if locator { limits.directory_bytes } else { limits.stored_record_bytes };
    if flags != 0 || kind != location.kind || prefix_digest != digest || raw != location.raw_bytes ||
        raw > raw_limit || stored > stored_limit || stored.checked_add(RECORD_BYTES) != Some(location.length) || codec > 1 ||
        (codec == 0 && raw != stored) || (locator && (kind != ChunkKind::LOCATOR || codec != 0)) {
        return Err("E_CONTAINER: record framing or unsupported codec".into());
    }
    let working = raw.checked_add(stored).and_then(|n| n.checked_add(if codec == 1 { 1u64 << limits.zstd_window_log } else { 0 }))
        .filter(|n| *n <= limits.live_decode_bytes).ok_or("E_LIMIT: native decode working set")?;
    let _ = working;
    let mut compressed = Vec::new(); compressed.try_reserve_exact(usize::try_from(stored)?)?; compressed.resize(usize::try_from(stored)?, 0);
    file.read_exact(&mut compressed)?;
    let bytes = if codec == 0 { compressed } else {
        if !compressed.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) { return Err("E_CONTAINER: ordinary independent Zstandard frame required".into()); }
        let mut decoder = zstd::stream::read::Decoder::with_buffer(Cursor::new(compressed.as_slice()))?.single_frame();
        decoder.window_log_max(limits.zstd_window_log)?;
        let mut decoded = Vec::new(); decoded.try_reserve_exact(usize::try_from(raw)?)?;
        decoded.resize(usize::try_from(raw)?, 0);
        decoder.read_exact(&mut decoded)?;
        let mut excess = [0; 1];
        if decoder.read(&mut excess)? != 0 || decoder.finish().position() != stored { return Err("E_INTEGRITY: Zstandard length, extra frames or trailing bytes".into()); }
        decoded
    };
    if bytes.len() as u64 != raw || Digest::chunk(kind, &bytes) != digest { return Err("E_INTEGRITY: native payload digest".into()); }
    Ok(Chunk { kind, bytes })
}

fn directory(file: &mut File, commit: &Commit, limits: ReadLimits) -> Result<BTreeMap<Digest, Location>> {
    let length = commit.locator_length.checked_sub(RECORD_BYTES).ok_or("E_CONTAINER: locator extent")?;
    let chunk = record(file, commit.locator_digest, Location { offset: commit.locator_offset, length: commit.locator_length,
        kind: ChunkKind::LOCATOR, raw_bytes: length }, commit.trailer_offset, limits, true)?;
    let value = cbor::decode(&chunk.bytes, limits.cbor()?)?;
    let Value::Map(entries) = value else { return Err("E_CONTAINER: locator map".into()); };
    if entries.len() > limits.directory_entries { return Err("E_LIMIT: locator entries".into()); }
    let mut output = BTreeMap::new(); let mut ranges = Vec::new(); ranges.try_reserve_exact(entries.len())?;
    for (key, value) in entries {
        let digest = Digest(key.bytes()?.try_into()?); let a = value.array()?;
        if a.len() != 4 { return Err("E_CONTAINER: locator entry".into()); }
        let entry = Location { offset: a[0].unsigned()?, length: a[1].unsigned()?, kind: ChunkKind(u16::try_from(a[2].unsigned()?)?), raw_bytes: a[3].unsigned()? };
        let end = entry.offset.checked_add(entry.length).ok_or("E_CONTAINER: locator arithmetic")?;
        if entry.offset < HEADER_BYTES || entry.length < RECORD_BYTES || end > commit.locator_offset || entry.kind == ChunkKind::LOCATOR ||
            entry.raw_bytes > limits.raw_record_bytes || entry.length - RECORD_BYTES > limits.stored_record_bytes || output.insert(digest, entry).is_some() {
            return Err("E_CONTAINER: invalid or duplicate locator entry".into());
        }
        ranges.push((entry.offset, end));
    }
    ranges.sort_unstable();
    if ranges.windows(2).any(|p| p[0].1 > p[1].0) { return Err("E_CONTAINER: overlapping records".into()); }
    Ok(output)
}

fn candidate(file: &mut File, offset: u64, physical: u64, limits: ReadLimits,
    authorize: &dyn Fn(&SignedManifest) -> Result<()>, required: Option<Digest>) -> Result<(Commit, BTreeMap<Digest, Location>, SignedManifest, Digest)> {
    let commit = footer(file, offset, physical, limits)?;
    let directory = directory(file, &commit, limits)?;
    let location = *directory.get(&commit.manifest_digest).ok_or("E_CONTAINER: committed manifest absent")?;
    if location.kind != ChunkKind::MANIFEST { return Err("E_CONTAINER: manifest record kind".into()); }
    let chunk = record(file, commit.manifest_digest, location, commit.locator_offset, limits, false)?;
    let manifest = SignedManifest::from_bytes(&chunk.bytes)?;
    let revision = manifest.manifest.digest()?;
    if required.is_some_and(|required| required != revision) { return Err("E_CONFLICT: requested revision differs".into()); }
    let genesis_location = *directory.get(&manifest.manifest.genesis).ok_or("E_UNAVAILABLE: namespace genesis bytes")?;
    if genesis_location.kind != ChunkKind::AUTHORITY { return Err("E_AUTHORITY: genesis chunk kind".into()); }
    let genesis_chunk = record(file, manifest.manifest.genesis, genesis_location, commit.locator_offset, limits, false)?;
    let genesis = Genesis::from_bytes(&genesis_chunk.bytes)?;
    if genesis.namespace != manifest.manifest.namespace { return Err("E_AUTHORITY: genesis namespace differs".into()); }
    authorize(&manifest)?;
    Ok((commit, directory, manifest, revision))
}

impl Reader {
    pub fn open(path: impl AsRef<Path>, limits: ReadLimits, authorize: impl Fn(&SignedManifest) -> Result<()>) -> Result<Self> {
        Self::from_file(File::open(path)?, limits, &authorize, AuthorityState::Authorized, None)
    }
    pub fn open_revision(path: impl AsRef<Path>, limits: ReadLimits, revision: Digest, authorize: impl Fn(&SignedManifest) -> Result<()>) -> Result<Self> {
        Self::from_file(File::open(path)?, limits, &authorize, AuthorityState::Authorized, Some(revision))
    }
    /// Origin verification permits read-only inspection. It does not grant
    /// invocation, trusted publication, training, or access to another file.
    pub fn inspect(path: impl AsRef<Path>, limits: ReadLimits) -> Result<Self> {
        Self::from_file(File::open(path)?, limits, &SignedManifest::verify_origin, AuthorityState::VerifiedOriginOnly, None)
    }
    fn from_file(mut file: File, limits: ReadLimits, authorize: &dyn Fn(&SignedManifest) -> Result<()>,
        authority: AuthorityState, required: Option<Digest>) -> Result<Self> {
        limits.validate()?; header(&mut file)?;
        let physical = file.metadata()?.len();
        if physical < HEADER_BYTES + TRAILER_BYTES { return Err("E_CONTAINER: no complete commit".into()); }
        let tail = physical - TRAILER_BYTES;
        let mut rejected = 0usize; let mut scanned = 0u64; let mut selected = None;
        if let Ok(result) = candidate(&mut file, tail, physical, limits, authorize, required) { selected = Some(result); } else { rejected += 1; }
        if selected.is_none() {
            let lower = physical.saturating_sub(limits.recovery_scan_bytes).max(HEADER_BYTES);
            let mut end = physical;
            'scan: while end > lower {
                let start = end.saturating_sub(64 << 10).max(lower);
                let mut bytes = vec![0; usize::try_from(end - start)?]; read_at(&mut file, start, &mut bytes)?;
                scanned = scanned.checked_add(end - start).ok_or("E_LIMIT: recovery byte count")?;
                if bytes.len() >= 8 {
                    for at in (0..=bytes.len() - 8).rev() {
                        if &bytes[at..at + 8] != TRAILER_MAGIC { continue; }
                        let offset = start + at as u64;
                        if offset == tail || offset.checked_add(TRAILER_BYTES).is_none_or(|n| n > physical) { continue; }
                        if rejected >= limits.recovery_candidates { return Err("E_LIMIT: recovery footer candidates; explicit larger repair grant required".into()); }
                        match candidate(&mut file, offset, physical, limits, authorize, required) {
                            Ok(result) => { selected = Some(result); break 'scan; },
                            Err(_) => rejected += 1,
                        }
                    }
                }
                if start == lower { break; }
                end = start + 7;
            }
        }
        let (commit, directory, manifest, revision) = selected.ok_or("E_CONTAINER: no authorized complete commit within recovery grant")?;
        let recovery = Recovery { physical_bytes: physical, ignored_tail_bytes: physical - commit.committed_end,
            rejected_footer_candidates: rejected, scan_bytes: scanned };
        Ok(Self { file: Mutex::new(file), limits, directory, manifest, revision, commit, authority, recovery })
    }
    pub fn manifest(&self) -> &SignedManifest { &self.manifest }
    pub fn revision(&self) -> Digest { self.revision }
    pub fn commit(&self) -> &Commit { &self.commit }
    pub fn authority(&self) -> AuthorityState { self.authority }
    pub fn recovery(&self) -> &Recovery { &self.recovery }
    pub fn inventory(&self) -> &BTreeMap<Digest, Location> { &self.directory }
    pub fn reference(&self, digest: Digest) -> Result<ChunkRef> {
        let entry = self.directory.get(&digest).ok_or("E_UNAVAILABLE: native chunk")?;
        Ok(ChunkRef { digest, kind: entry.kind, raw_bytes: entry.raw_bytes })
    }
    pub fn slice(&self, reference: ChunkRef, start: u64, end: u64) -> Result<Vec<u8>> {
        if start > end || end > reference.raw_bytes { return Err("E_RANGE: native byte slice".into()); }
        let chunk = self.get(reference.digest)?; reference.verify(&chunk)?;
        Ok(chunk.bytes[usize::try_from(start)?..usize::try_from(end)?].to_vec())
    }
    pub fn verify_closure(&self, include_replay: bool, cancel: &AtomicBool) -> Result<closure::Materialization> {
        closure::plan(self, &self.manifest.manifest.required_roots(include_replay), closure::Limits {
            chunks: self.limits.directory_entries, bytes: self.limits.closure_bytes, include_replay, ..closure::Limits::default()
        }, cancel)
    }
    /// Opaque unknown kinds may be verified and copied without claiming that
    /// their contracts or executable closure are understood by this runtime.
    pub fn copy_opaque(&self, digest: Digest, sink: &mut impl ChunkWrite) -> Result<Digest> {
        let chunk = self.get(digest)?; sink.put(chunk.kind, &chunk.bytes)
    }
}
impl ChunkRead for Reader {
    fn get(&self, digest: Digest) -> Result<Chunk> {
        let location = *self.directory.get(&digest).ok_or_else(|| format!("E_UNAVAILABLE: native chunk {digest}"))?;
        let mut file = self.file.lock().map_err(|_| "E_INTERNAL: native reader mutex")?;
        record(&mut file, digest, location, self.commit.locator_offset, self.limits, false)
    }
}

struct BoundedBytes { bytes: Vec<u8>, limit: usize }
impl Write for BoundedBytes {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.bytes.len().checked_add(bytes.len()).is_none_or(|n| n > self.limit) {
            return Err(std::io::Error::other("E_LIMIT: compressed record bytes"));
        }
        self.bytes.try_reserve(bytes.len()).map_err(std::io::Error::other)?;
        self.bytes.extend_from_slice(bytes); Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
}

pub struct Writer {
    file: Mutex<File>,
    limits: ReadLimits,
    directory: BTreeMap<Digest, Location>,
    previous: Option<Commit>,
    head: Option<SignedManifest>,
    end: u64,
    stage_start: u64,
    publication_uncertain: bool,
}
impl Writer {
    pub fn create(path: impl AsRef<Path>, limits: ReadLimits) -> Result<Self> {
        limits.validate()?;
        let mut file = OpenOptions::new().read(true).write(true).create_new(true).open(path)?;
        fs2::FileExt::try_lock_exclusive(&file)?;
        file.write_all(&header_bytes())?; file.sync_all()?;
        Ok(Self { file: Mutex::new(file), limits, directory: BTreeMap::new(), previous: None, head: None, end: HEADER_BYTES, stage_start: HEADER_BYTES, publication_uncertain: false })
    }
    pub fn append(path: impl AsRef<Path>, limits: ReadLimits, expected: Digest, authorize: impl Fn(&SignedManifest) -> Result<()>) -> Result<Self> {
        limits.validate()?;
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        fs2::FileExt::try_lock_exclusive(&file)?;
        let reader = Reader::from_file(file.try_clone()?, limits, &authorize, AuthorityState::Authorized, None)?;
        if reader.revision != expected { return Err("E_CONFLICT: native append head differs".into()); }
        let end = file.metadata()?.len();
        Ok(Self { file: Mutex::new(file), limits, directory: reader.directory, previous: Some(reader.commit), head: Some(reader.manifest), end, stage_start: end, publication_uncertain: false })
    }
    pub fn staged_bytes(&self) -> u64 { self.end - self.stage_start }
    pub fn head(&self) -> Option<&SignedManifest> { self.head.as_ref() }
    fn write_record(&mut self, kind: ChunkKind, bytes: &[u8], codec: Codec, is_locator: bool) -> Result<(Digest, Location)> {
        if self.publication_uncertain { return Err("E_RECOVERY: reopen the writer after an interrupted publication".into()); }
        let raw_limit = if is_locator { self.limits.directory_bytes } else { self.limits.raw_record_bytes };
        if bytes.len() as u64 > raw_limit { return Err("E_LIMIT: native raw record bytes".into()); }
        if is_locator && codec != Codec::Raw { return Err("E_CONTAINER: locator must use raw codec".into()); }
        let digest = Digest::chunk(kind, bytes);
        let stored_limit = if is_locator { self.limits.directory_bytes } else { self.limits.stored_record_bytes };
        let compressed = match codec {
            Codec::Raw => None,
            Codec::Zstd(level) => {
                if !(-7..=22).contains(&level) { return Err("E_CONTAINER: Zstandard level".into()); }
                if (bytes.len() as u64).checked_add(stored_limit).and_then(|n| n.checked_add(1u64 << self.limits.zstd_window_log))
                    .is_none_or(|n| n > self.limits.live_decode_bytes) { return Err("E_LIMIT: compression working set".into()); }
                let output = BoundedBytes { bytes: Vec::new(), limit: usize::try_from(stored_limit)? };
                let mut encoder = zstd::stream::write::Encoder::new(output, level)?;
                encoder.window_log(self.limits.zstd_window_log)?;
                encoder.include_checksum(true)?;
                encoder.write_all(bytes)?;
                Some(encoder.finish()?.bytes)
            },
        };
        let stored = compressed.as_deref().unwrap_or(bytes);
        if stored.len() as u64 > stored_limit { return Err("E_LIMIT: native stored record bytes".into()); }
        let length = RECORD_BYTES.checked_add(stored.len() as u64).ok_or("E_LIMIT: native record extent")?;
        let end = self.end.checked_add(length).ok_or("E_LIMIT: native file extent")?;
        let mut prefix = [0; RECORD_BYTES as usize];
        prefix[..2].copy_from_slice(&kind.0.to_le_bytes()); prefix[2..4].copy_from_slice(&codec.code().to_le_bytes());
        prefix[8..16].copy_from_slice(&(bytes.len() as u64).to_le_bytes()); prefix[16..24].copy_from_slice(&(stored.len() as u64).to_le_bytes()); prefix[24..].copy_from_slice(&digest.0);
        let mut file = self.file.lock().map_err(|_| "E_INTERNAL: native writer mutex")?;
        if file.metadata()?.len() != self.end { return Err("E_CONFLICT: native physical tail changed under writer".into()); }
        file.seek(SeekFrom::Start(self.end))?; file.write_all(&prefix)?; file.write_all(stored)?;
        let location = Location { offset: self.end, length, kind, raw_bytes: bytes.len() as u64 }; self.end = end;
        Ok((digest, location))
    }
    pub fn put_chunk(&mut self, kind: ChunkKind, bytes: &[u8], codec: Codec) -> Result<ChunkRef> {
        if kind == ChunkKind::LOCATOR { return Err("E_SCOPE: locator is private physical metadata".into()); }
        let digest = Digest::chunk(kind, bytes);
        if let Some(location) = self.directory.get(&digest) {
            if location.kind != kind || location.raw_bytes != bytes.len() as u64 { return Err("E_INTEGRITY: chunk collision".into()); }
            // Existing bytes are verified before they are reused by a new commit.
            let existing = self.get(digest)?;
            if existing.bytes != bytes { return Err("E_INTEGRITY: digest collision".into()); }
            return Ok(ChunkRef { digest, kind, raw_bytes: bytes.len() as u64 });
        }
        if self.directory.len() >= self.limits.directory_entries { return Err("E_LIMIT: native chunk directory".into()); }
        let (_, location) = self.write_record(kind, bytes, codec, false)?;
        self.directory.insert(digest, location);
        Ok(ChunkRef { digest, kind, raw_bytes: bytes.len() as u64 })
    }
    /// Cancel only this writer's uncommitted suffix. Already published trailers
    /// and any preexisting torn tail remain untouched. Reopening is safe after
    /// a failed or interrupted write even if this explicit cleanup is omitted.
    pub fn discard_staged(&mut self) -> Result<()> {
        if self.publication_uncertain { return Err("E_RECOVERY: reconcile the footer before discarding a possibly committed revision".into()); }
        let file = self.file.lock().map_err(|_| "E_INTERNAL: native writer mutex")?;
        if file.metadata()?.len() < self.stage_start { return Err("E_CONFLICT: native tail truncated externally".into()); }
        file.set_len(self.stage_start)?; file.sync_all()?;
        self.directory.retain(|_, entry| entry.offset < self.stage_start);
        self.end = self.stage_start; Ok(())
    }
    /// The caller supplies authority and cancellation policy. Payload/locator
    /// flush precedes the final footer write; only that footer promotes a head.
    pub fn commit(&mut self, manifest: SignedManifest, authorize: impl Fn(&SignedManifest) -> Result<()>, cancel: &AtomicBool) -> Result<Commit> {
        if self.publication_uncertain { return Err("E_RECOVERY: reopen the writer after an interrupted publication".into()); }
        if cancel.load(Ordering::Acquire) { return Err("E_CANCELLED: native publication".into()); }
        manifest.verify_origin()?; authorize(&manifest)?;
        if let Some(previous) = &self.head {
            if manifest.manifest.namespace != previous.manifest.namespace || manifest.manifest.genesis != previous.manifest.genesis ||
                !manifest.manifest.parents.contains(&previous.manifest.digest()?) {
                return Err("E_CONFLICT: revision does not extend expected namespace head".into());
            }
        }
        let genesis_chunk = self.get(manifest.manifest.genesis)?;
        if genesis_chunk.kind != ChunkKind::AUTHORITY { return Err("E_AUTHORITY: genesis type".into()); }
        if Genesis::from_bytes(&genesis_chunk.bytes)?.namespace != manifest.manifest.namespace { return Err("E_AUTHORITY: genesis namespace".into()); }
        for root in manifest.manifest.semantic_roots.values() {
            super::merkle::MerkleMap { root: Some(*root) }.verify(self, self.limits.directory_entries, cancel)?;
        }
        closure::plan(self, &manifest.manifest.required_roots(false), closure::Limits {
            chunks: self.limits.directory_entries, bytes: self.limits.closure_bytes, ..closure::Limits::default()
        }, cancel)?;
        let signed_bytes = manifest.bytes()?;
        let manifest_ref = self.put_chunk(ChunkKind::MANIFEST, &signed_bytes, Codec::Raw)?;
        let locator = Value::Map(self.directory.iter().map(|(digest, location)| (Value::Bytes(digest.0.to_vec()), Value::Array(vec![
            Value::Unsigned(location.offset), Value::Unsigned(location.length), Value::Unsigned(u64::from(location.kind.0)), Value::Unsigned(location.raw_bytes)
        ]))).collect());
        let locator_bytes = cbor::encode(&locator, self.limits.cbor()?)?;
        let (locator_digest, location) = self.write_record(ChunkKind::LOCATOR, &locator_bytes, Codec::Raw, true)?;
        let commit = Commit { trailer_offset: self.end, locator_offset: location.offset, locator_length: location.length, locator_digest,
            manifest_digest: manifest_ref.digest, previous_trailer: self.previous.as_ref().map(|c| c.trailer_offset),
            committed_end: self.end.checked_add(TRAILER_BYTES).ok_or("E_LIMIT: native commit extent")? };
        let mut file = self.file.lock().map_err(|_| "E_INTERNAL: native writer mutex")?;
        if file.metadata()?.len() != self.end { return Err("E_CONFLICT: native staged tail changed".into()); }
        file.sync_all()?;
        if cancel.load(Ordering::Acquire) { return Err("E_CANCELLED: native publication promotion revoked".into()); }
        // Recheck authorizer after expensive closure validation: a revoked
        // publication grant cannot be promoted just because it was once valid.
        authorize(&manifest)?;
        file.seek(SeekFrom::Start(commit.trailer_offset))?;
        self.publication_uncertain = true;
        file.write_all(&footer_bytes(&commit))?; file.sync_all()?;
        self.end = commit.committed_end; self.stage_start = self.end; self.previous = Some(commit.clone()); self.head = Some(manifest);
        self.publication_uncertain = false;
        Ok(commit)
    }
    pub fn materialize(source: &Reader, destination: impl AsRef<Path>, limits: ReadLimits, include_replay: bool,
        authorize: impl Fn(&SignedManifest) -> Result<()>, cancel: &AtomicBool) -> Result<Commit> {
        limits.validate()?;
        authorize(source.manifest())?;
        let plan = source.verify_closure(include_replay, cancel)?;
        let path = destination.as_ref();
        if path.exists() { return Err("E_COLLISION: native materialization destination exists".into()); }
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let staging = tempfile::NamedTempFile::new_in(parent)?;
        // create_new is kept for ordinary writers. Export owns this already
        // created temporary file and initializes it under the same lock.
        let mut file = staging.reopen()?; fs2::FileExt::try_lock_exclusive(&file)?;
        file.write_all(&header_bytes())?; file.sync_all()?;
        let mut sink = Self { file: Mutex::new(file), limits, directory: BTreeMap::new(), previous: None, head: None, end: HEADER_BYTES, stage_start: HEADER_BYTES, publication_uncertain: false };
        closure::materialize(source, &mut sink, &plan, cancel)?;
        let commit = sink.commit(source.manifest().clone(), &authorize, cancel)?;
        drop(sink);
        if cancel.load(Ordering::Acquire) { return Err("E_CANCELLED: native export promotion revoked".into()); }
        staging.persist_noclobber(path)?;
        Ok(commit)
    }
}
impl ChunkRead for Writer {
    fn get(&self, digest: Digest) -> Result<Chunk> {
        let location = *self.directory.get(&digest).ok_or_else(|| format!("E_UNAVAILABLE: native staged chunk {digest}"))?;
        let mut file = self.file.lock().map_err(|_| "E_INTERNAL: native writer mutex")?;
        record(&mut file, digest, location, self.end, self.limits, false)
    }
}
impl ChunkWrite for Writer {
    fn put(&mut self, kind: ChunkKind, bytes: &[u8]) -> Result<Digest> { Ok(self.put_chunk(kind, bytes, Codec::Raw)?.digest) }
}

/// Verify only explicitly requested native regions/chunks. Dead role selection
/// does not touch unselected media, parameter tensors or independent files.
pub fn selective_read(reader: &Reader, references: &BTreeSet<Digest>, byte_budget: u64, cancel: &AtomicBool) -> Result<BTreeMap<Digest, Chunk>> {
    let mut remaining = byte_budget; let mut output = BTreeMap::new();
    for digest in references {
        if cancel.load(Ordering::Acquire) { return Err("E_CANCELLED: selective consumption".into()); }
        let reference = reader.reference(*digest)?;
        remaining = remaining.checked_sub(reference.raw_bytes).ok_or("E_LIMIT: selective native byte budget")?;
        output.insert(*digest, reader.get(*digest)?);
    }
    Ok(output)
}
