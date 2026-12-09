//! Rust-owned GPU mesh residency limits, upload reservations, and LRU policy.
//!
//! The Android adapter owns opaque GLES object handles and performs GL calls on
//! the context thread. This controller owns the allocation policy and byte
//! accounting so platform code cannot independently exceed the mobile budget.

use std::collections::HashMap;

use rustoria_world::ChunkPosition;

pub const MAX_GPU_MESH_BYTES: usize = 24 * 1024 * 1024;
pub const MAX_GPU_RESIDENT_CHUNKS: usize = MAX_GPU_MESH_BYTES / MAX_PACKED_MESH_BYTES_PER_CHUNK - 1;
pub const MAX_RETIRED_GPU_BUFFERS: usize = 96;
pub const MAX_PACKED_MESH_BYTES_PER_CHUNK: usize = 1_500_000;

const _: () =
    assert!((MAX_GPU_RESIDENT_CHUNKS + 1) * MAX_PACKED_MESH_BYTES_PER_CHUNK <= MAX_GPU_MESH_BYTES);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GpuMemoryStats {
    pub active_bytes: usize,
    pub reserved_bytes: usize,
    pub retired_bytes: usize,
    pub resident_buffers: usize,
    pub pending_uploads: usize,
    pub retired_buffers: usize,
}

#[derive(Clone, Copy, Debug)]
struct Allocation {
    bytes: usize,
    last_used_frame: u64,
}

/// Tracks GLES mesh allocations without storing platform-specific GL handles.
#[derive(Debug)]
pub struct GpuMemoryBudget {
    active: HashMap<ChunkPosition, Allocation>,
    pending: HashMap<ChunkPosition, usize>,
    active_bytes: usize,
    reserved_bytes: usize,
    retired_bytes: usize,
    retired_buffers: usize,
    auxiliary_bytes: usize,
}

impl Default for GpuMemoryBudget {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuMemoryBudget {
    pub fn new() -> Self {
        Self {
            active: HashMap::with_capacity(MAX_GPU_RESIDENT_CHUNKS),
            pending: HashMap::with_capacity(MAX_GPU_RESIDENT_CHUNKS),
            active_bytes: 0,
            reserved_bytes: 0,
            retired_bytes: 0,
            retired_buffers: 0,
            auxiliary_bytes: 0,
        }
    }

    /// Checks whether a complete replacement can be staged while the current
    /// allocation remains valid. Retired GL objects block new uploads until
    /// their deletion is confirmed by the context owner.
    pub fn can_reserve_upload(&self, position: ChunkPosition, bytes: usize) -> bool {
        if bytes == 0
            || bytes > MAX_PACKED_MESH_BYTES_PER_CHUNK
            || self.pending.contains_key(&position)
            || self.retired_buffers != 0
        {
            return false;
        }
        if !self.active.contains_key(&position)
            && self.active.len() + self.pending.len() >= MAX_GPU_RESIDENT_CHUNKS
        {
            return false;
        }
        self.active_bytes
            .saturating_add(self.reserved_bytes)
            .saturating_add(self.retired_bytes)
            .saturating_add(self.auxiliary_bytes)
            .saturating_add(bytes)
            <= MAX_GPU_MESH_BYTES
    }

    pub fn reserve_upload(&mut self, position: ChunkPosition, bytes: usize) -> bool {
        if !self.can_reserve_upload(position, bytes) {
            return false;
        }
        self.pending.insert(position, bytes);
        self.reserved_bytes = self.reserved_bytes.saturating_add(bytes);
        true
    }

    /// Charges a small fixed renderer allocation against the same global GPU budget.
    pub fn reserve_auxiliary(&mut self, bytes: usize) -> bool {
        if bytes == 0
            || self
                .active_bytes
                .saturating_add(self.reserved_bytes)
                .saturating_add(self.retired_bytes)
                .saturating_add(self.auxiliary_bytes)
                .saturating_add(bytes)
                > MAX_GPU_MESH_BYTES
        {
            return false;
        }
        self.auxiliary_bytes = self.auxiliary_bytes.saturating_add(bytes);
        true
    }

    /// Releases a fixed renderer allocation after its GLES buffer is deleted.
    pub fn release_auxiliary(&mut self, bytes: usize) -> bool {
        if bytes == 0 || bytes > self.auxiliary_bytes {
            return false;
        }
        self.auxiliary_bytes -= bytes;
        true
    }

    /// Commits a successfully uploaded and revision-acknowledged buffer.
    /// A replaced VBO moves to the retired ledger atomically with the swap.
    pub fn commit_upload(&mut self, position: ChunkPosition, frame: u64) -> Option<usize> {
        let bytes = *self.pending.get(&position)?;
        let previous_bytes = self
            .active
            .get(&position)
            .map_or(0, |allocation| allocation.bytes);
        if previous_bytes > MAX_PACKED_MESH_BYTES_PER_CHUNK
            || (previous_bytes > 0 && self.retired_buffers >= MAX_RETIRED_GPU_BUFFERS)
        {
            return None;
        }
        self.pending.remove(&position)?;
        self.reserved_bytes = self.reserved_bytes.saturating_sub(bytes);
        self.active.insert(
            position,
            Allocation {
                bytes,
                last_used_frame: frame,
            },
        );
        self.active_bytes = self
            .active_bytes
            .saturating_sub(previous_bytes)
            .saturating_add(bytes);
        if previous_bytes > 0 {
            let retired = self.add_retired_bytes(previous_bytes);
            debug_assert!(retired, "replacement retirement was preflighted");
        }
        Some(previous_bytes)
    }

    /// Cancels a staged upload. A failed GL delete remains charged as retired.
    pub fn cancel_upload(&mut self, position: ChunkPosition, staged_buffer_deleted: bool) -> bool {
        let Some(bytes) = self.pending.remove(&position) else {
            return false;
        };
        self.reserved_bytes = self.reserved_bytes.saturating_sub(bytes);
        if !staged_buffer_deleted {
            self.add_retired_bytes(bytes);
        }
        true
    }

    /// Releases an active allocation after GLES deletion. On failure, its bytes
    /// move to the retired pool and remain charged until a later successful retry.
    pub fn release_active(
        &mut self,
        position: ChunkPosition,
        buffer_deleted: bool,
    ) -> Option<usize> {
        let allocation = self.active.remove(&position)?;
        self.active_bytes = self.active_bytes.saturating_sub(allocation.bytes);
        if !buffer_deleted {
            self.add_retired_bytes(allocation.bytes);
        }
        Some(allocation.bytes)
    }

    pub fn add_retired_bytes(&mut self, bytes: usize) -> bool {
        if bytes == 0
            || bytes > MAX_PACKED_MESH_BYTES_PER_CHUNK
            || self.retired_buffers >= MAX_RETIRED_GPU_BUFFERS
        {
            return false;
        }
        self.retired_bytes = self.retired_bytes.saturating_add(bytes);
        self.retired_buffers += 1;
        true
    }

    pub fn release_retired_bytes(&mut self, bytes: usize) -> bool {
        if bytes == 0 || self.retired_buffers == 0 || bytes > self.retired_bytes {
            return false;
        }
        self.retired_bytes -= bytes;
        self.retired_buffers -= 1;
        true
    }

    pub fn mark_used(&mut self, position: ChunkPosition, frame: u64) -> bool {
        let Some(allocation) = self.active.get_mut(&position) else {
            return false;
        };
        allocation.last_used_frame = frame;
        true
    }

    /// Returns the least-recently-used active allocation, excluding a buffer
    /// that is currently being transactionally replaced.
    pub fn oldest_evictable(&self, protected: ChunkPosition) -> Option<ChunkPosition> {
        if self.retired_buffers != 0 {
            return None;
        }
        self.active
            .iter()
            .filter(|(position, _)| **position != protected)
            .min_by_key(|(_, allocation)| allocation.last_used_frame)
            .map(|(position, _)| *position)
    }

    pub fn stats(&self) -> GpuMemoryStats {
        GpuMemoryStats {
            active_bytes: self.active_bytes.saturating_add(self.auxiliary_bytes),
            reserved_bytes: self.reserved_bytes,
            retired_bytes: self.retired_bytes,
            resident_buffers: self.active.len(),
            pending_uploads: self.pending.len(),
            retired_buffers: self.retired_buffers,
        }
    }

    /// A lost/recreated EGL context invalidates every handle. The caller must
    /// first discard its handle table; CPU meshes remain owned by the engine.
    pub fn reset_context(&mut self) {
        self.active.clear();
        self.pending.clear();
        self.active_bytes = 0;
        self.reserved_bytes = 0;
        self.retired_bytes = 0;
        self.retired_buffers = 0;
        self.auxiliary_bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn position(x: i32) -> ChunkPosition {
        ChunkPosition { x, z: -x }
    }

    #[test]
    fn limits_leave_a_full_chunk_replacement_reserve() {
        assert_eq!(MAX_GPU_MESH_BYTES, 24 * 1024 * 1024);
        assert_eq!(MAX_GPU_RESIDENT_CHUNKS, 15);
    }

    #[test]
    fn rejects_zero_oversized_duplicate_and_over_budget_reservations() {
        let mut budget = GpuMemoryBudget::new();
        assert!(!budget.reserve_upload(position(0), 0));
        assert!(!budget.reserve_upload(position(0), MAX_PACKED_MESH_BYTES_PER_CHUNK + 1));
        assert!(budget.reserve_upload(position(0), MAX_PACKED_MESH_BYTES_PER_CHUNK));
        assert!(!budget.reserve_upload(position(0), 10));
        assert_eq!(
            budget.stats().reserved_bytes,
            MAX_PACKED_MESH_BYTES_PER_CHUNK
        );
        assert!(budget.cancel_upload(position(0), true));
        assert_eq!(budget.stats(), GpuMemoryStats::default());
    }

    #[test]
    fn replacement_reserves_old_and_new_until_commit() {
        let mut budget = GpuMemoryBudget::new();
        let chunk = position(1);
        assert!(budget.reserve_upload(chunk, 100));
        assert_eq!(budget.commit_upload(chunk, 1), Some(0));
        assert!(budget.reserve_upload(chunk, 200));
        assert_eq!(budget.stats().active_bytes, 100);
        assert_eq!(budget.stats().reserved_bytes, 200);
        assert_eq!(budget.commit_upload(chunk, 2), Some(100));
        assert_eq!(budget.stats().active_bytes, 200);
        assert_eq!(budget.stats().reserved_bytes, 0);
        assert_eq!(budget.stats().retired_bytes, 100);
        assert!(budget.release_retired_bytes(100));
    }

    #[test]
    fn failed_staged_delete_remains_charged_and_blocks_new_uploads() {
        let mut budget = GpuMemoryBudget::new();
        let first = position(1);
        assert!(budget.reserve_upload(first, 300));
        assert!(budget.cancel_upload(first, false));
        assert_eq!(budget.stats().retired_bytes, 300);
        assert_eq!(budget.stats().retired_buffers, 1);
        assert!(!budget.can_reserve_upload(position(2), 100));
        assert!(budget.release_retired_bytes(300));
        assert!(budget.can_reserve_upload(position(2), 100));
    }

    #[test]
    fn failed_active_delete_moves_allocation_to_retired_pool() {
        let mut budget = GpuMemoryBudget::new();
        let chunk = position(1);
        assert!(budget.reserve_upload(chunk, 512));
        assert_eq!(budget.commit_upload(chunk, 10), Some(0));
        assert_eq!(budget.release_active(chunk, false), Some(512));
        assert_eq!(budget.stats().active_bytes, 0);
        assert_eq!(budget.stats().retired_bytes, 512);
        assert_eq!(budget.stats().resident_buffers, 0);
    }

    #[test]
    fn lru_selection_is_rust_owned_and_honors_protected_replacement() {
        let mut budget = GpuMemoryBudget::new();
        for (x, frame) in [(1, 40), (2, 10), (3, 20)] {
            let chunk = position(x);
            assert!(budget.reserve_upload(chunk, 64));
            assert_eq!(budget.commit_upload(chunk, frame), Some(0));
        }
        assert_eq!(budget.oldest_evictable(position(2)), Some(position(3)));
        assert!(budget.mark_used(position(3), 50));
        assert_eq!(budget.oldest_evictable(position(2)), Some(position(1)));
        assert!(budget.oldest_evictable(position(1)).is_some());
    }

    #[test]
    fn fixed_renderer_allocations_share_the_global_gpu_budget() {
        let mut budget = GpuMemoryBudget::new();
        assert!(budget.reserve_auxiliary(17_280));
        assert_eq!(budget.stats().active_bytes, 17_280);
        let remaining = MAX_GPU_MESH_BYTES - 17_280;
        assert!(!budget.reserve_auxiliary(remaining + 1));
        assert!(budget.reserve_auxiliary(remaining));
        assert_eq!(budget.stats().active_bytes, MAX_GPU_MESH_BYTES);
        assert!(!budget.can_reserve_upload(position(1), 1));
        assert!(budget.release_auxiliary(remaining));
        assert!(budget.release_auxiliary(17_280));
        assert_eq!(budget.stats(), GpuMemoryStats::default());
    }

    #[test]
    fn context_reset_discards_all_gpu_accounting_but_not_external_cpu_meshes() {
        let mut budget = GpuMemoryBudget::new();
        let chunk = position(4);
        assert!(budget.reserve_upload(chunk, 64));
        assert_eq!(budget.commit_upload(chunk, 1), Some(0));
        assert!(budget.add_retired_bytes(32));
        budget.reset_context();
        assert_eq!(budget.stats(), GpuMemoryStats::default());
    }
}
