//! The native learning-cycle Work ABI admits at most 64 MiB of control state.
//! This is an outer representation limit, not a reservation. The Java heap
//! and the actual native lease must both admit the exact journal separately.
//! Tensor/sample bytes never become inline JSON to exploit a larger envelope.
use super::{learning_memory, JNIEnv, Result, PROGRESS, REQUEST};

#[derive(Clone, Copy)]
pub(super) struct JournalBudget {
    pub request: usize,
    pub progress: usize,
}
impl JournalBudget {
    pub const LEGACY: Self = Self { request: REQUEST, progress: PROGRESS };
    pub fn from_memory(bytes: u64) -> Self {
        // At most two requests, two input receipts and one output can cross
        // a paired/refined boundary together. Leave headroom for signatures,
        // heap objects, JNI copies and independently metered native parsing.
        let progress = (bytes / 32).clamp(PROGRESS as u64, 64 << 20) as usize;
        Self { request: progress / 2, progress }
    }
    /// One digest slot costs at least 64 UTF-8 bytes. Permit the index and
    /// verification passes over an admitted receipt; tiny graphs retain the
    /// standard branch ceiling. Every branch still spends independent work.
    /// This is used only when creating a standalone acquisition budget, never
    /// to widen an existing task, signed opening or child session.
    pub fn branches(self) -> u64 {
        super::Limits::default().branches.max(2 * (self.progress as u64 / 64))
    }
    pub fn jni(env: &mut JNIEnv, lease: u64) -> Result<Self> {
        let vm = env.call_static_method("java/lang/Runtime", "getRuntime",
            "()Ljava/lang/Runtime;", &[])?.l()?;
        let heap = u64::try_from(env.call_method(&vm, "maxMemory", "()J", &[])?.j()?)?;
        if heap == 0 { return Err("E_RESOURCE_EXHAUSTED: unavailable managed heap".into()) }
        Ok(Self::from_memory(learning_memory(lease).min(heap)))
    }
    /// Reserve raw inputs and the largest permitted output while decoded
    /// graphs are live. Callers independently account their fixed control
    /// space (paths, proof material, registry, witness and plan). All array
    /// lengths are checked before copying across JNI.
    pub fn available(self, resident: u64, sizes: &[usize], floor: u64) -> Result<u64> {
        let mut wire = self.progress as u64;
        for size in sizes {
            wire = wire.checked_add(u64::try_from(*size)?).ok_or("E_LIMIT: journal wire sum")?;
        }
        let cost = wire.checked_mul(2).and_then(|n|n.checked_add(64 << 10))
            .ok_or("E_LIMIT: journal transfer workspace")?;
        resident.checked_sub(floor.max(cost)).filter(|n| *n >= 65536)
            .ok_or_else(||"E_RESOURCE_EXHAUSTED: authenticated journal transfer workspace".into())
    }
}
