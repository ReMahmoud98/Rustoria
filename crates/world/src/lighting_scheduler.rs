//! Coalescing, bounded work queue for incremental world-light rebuilds.
//!
//! This module owns scheduling only. The world/engine owner remains responsible
//! for executing light propagation and publishing chunk revisions. Queue overflow
//! is explicit: callers must start an authoritative resident-chunk rescan rather
//! than silently losing dirty lighting work.

use std::collections::{HashSet, VecDeque};

use crate::ChunkPosition;

/// Maximum number of distinct dirty chunks retained by one lighting queue.
/// This comfortably exceeds the bounded mobile resident set while preventing
/// edits in a large editor world from growing the queue without limit.
pub const MAX_PENDING_LIGHT_CHUNKS: usize = 4_096;

/// Result of attempting to add one chunk to the coalescing lighting queue.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LightingEnqueueResult {
    Enqueued,
    AlreadyQueued,
    RescanRequired,
}

/// Bounded FIFO scheduler for dirty chunk lighting.
///
/// Repeated edits coalesce by chunk coordinate. Neighbor invalidation is
/// explicit and uses only currently loaded neighbors supplied by the owner.
/// The queue never silently drops overflow: it latches a rescan request until
/// the owner acknowledges that it has started a complete resident-world scan.
#[derive(Debug, Default)]
pub struct LightingWorkQueue {
    pending: VecDeque<ChunkPosition>,
    queued: HashSet<ChunkPosition>,
    rescan_required: bool,
}

impl LightingWorkQueue {
    pub fn new() -> Self {
        Self {
            pending: VecDeque::with_capacity(64),
            queued: HashSet::with_capacity(64),
            rescan_required: false,
        }
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn rescan_required(&self) -> bool {
        self.rescan_required
    }

    /// Returns whether any queued coordinate currently belongs to a resident
    /// chunk. Evicted coordinates stay queued but do not trigger empty rebuilds.
    pub fn has_pending_matching<F>(&self, mut matches: F) -> bool
    where
        F: FnMut(ChunkPosition) -> bool,
    {
        self.pending.iter().copied().any(&mut matches)
    }

    pub fn enqueue(&mut self, position: ChunkPosition) -> LightingEnqueueResult {
        if self.queued.contains(&position) {
            return LightingEnqueueResult::AlreadyQueued;
        }
        if self.pending.len() >= MAX_PENDING_LIGHT_CHUNKS {
            self.rescan_required = true;
            return LightingEnqueueResult::RescanRequired;
        }
        self.pending.push_back(position);
        self.queued.insert(position);
        LightingEnqueueResult::Enqueued
    }

    /// Enqueues a chunk and its four loaded horizontal neighbors supplied by
    /// the caller. Missing neighbors are omitted; future insertions enqueue
    /// their own topology impact.
    pub fn enqueue_with_neighbors(
        &mut self,
        position: ChunkPosition,
        loaded_neighbors: [Option<ChunkPosition>; 4],
    ) -> usize {
        let mut added = (self.enqueue(position) == LightingEnqueueResult::Enqueued) as usize;
        for neighbor in loaded_neighbors.into_iter().flatten() {
            added += (self.enqueue(neighbor) == LightingEnqueueResult::Enqueued) as usize;
        }
        added
    }

    /// Enqueues the chunk containing a world-space block edit and any
    /// horizontal neighbors touched by that edit. The caller passes only
    /// currently loaded neighbors, preserving world ownership boundaries.
    pub fn enqueue_edit_impact(
        &mut self,
        position: ChunkPosition,
        loaded_neighbors: [Option<ChunkPosition>; 2],
    ) -> usize {
        let mut added = (self.enqueue(position) == LightingEnqueueResult::Enqueued) as usize;
        for neighbor in loaded_neighbors.into_iter().flatten() {
            added += (self.enqueue(neighbor) == LightingEnqueueResult::Enqueued) as usize;
        }
        added
    }

    /// Moves at most the requested budget into reusable caller-owned storage.
    /// Removing an item also clears its coalescing marker so a later edit can
    /// schedule it again while the current work item is being processed.
    pub fn drain_budget_into(&mut self, budget: usize, output: &mut Vec<ChunkPosition>) -> usize {
        output.clear();
        let count = budget.min(self.pending.len());
        for _ in 0..count {
            if let Some(position) = self.pending.pop_front() {
                self.queued.remove(&position);
                output.push(position);
            }
        }
        count
    }

    /// Acknowledge that the owner has captured all current resident positions
    /// for a full rescan. New overflow during that scan can latch this again.
    pub fn acknowledge_rescan_started(&mut self) {
        self.rescan_required = false;
    }

    /// Acknowledges the resident chunks covered by a completed authoritative
    /// rebuild while preserving queued coordinates for chunks currently evicted.
    /// A later insertion of an evicted chunk schedules it again before it can be
    /// treated as valid by world-space light readers.
    pub fn acknowledge_resident_rebuild(&mut self, covered: &[ChunkPosition]) {
        if covered.is_empty() {
            return;
        }
        let covered_set: HashSet<_> = covered.iter().copied().collect();
        self.pending
            .retain(|position| !covered_set.contains(position));
        self.queued
            .retain(|position| !covered_set.contains(position));
        self.rescan_required = false;
    }

    /// Clears queued work after the owner has completed an authoritative full
    /// rebuild. This is intentionally separate from acknowledging scan start.
    pub fn clear_after_full_rebuild(&mut self) {
        self.pending.clear();
        self.queued.clear();
        self.rescan_required = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(x: i32, z: i32) -> ChunkPosition {
        ChunkPosition { x, z }
    }

    #[test]
    fn repeated_dirty_events_coalesce_without_changing_fifo_order() {
        let mut queue = LightingWorkQueue::new();
        assert_eq!(queue.enqueue(chunk(1, 2)), LightingEnqueueResult::Enqueued);
        assert_eq!(
            queue.enqueue(chunk(1, 2)),
            LightingEnqueueResult::AlreadyQueued
        );
        assert_eq!(queue.enqueue(chunk(-1, 0)), LightingEnqueueResult::Enqueued);

        let mut output = Vec::new();
        assert_eq!(queue.drain_budget_into(1, &mut output), 1);
        assert_eq!(output, vec![chunk(1, 2)]);
        assert_eq!(queue.enqueue(chunk(1, 2)), LightingEnqueueResult::Enqueued);
        assert_eq!(queue.drain_budget_into(8, &mut output), 2);
        assert_eq!(output, vec![chunk(-1, 0), chunk(1, 2)]);
        assert!(queue.is_empty());
    }

    #[test]
    fn topology_and_edit_impacts_coalesce_shared_neighbors() {
        let mut queue = LightingWorkQueue::new();
        let added = queue.enqueue_with_neighbors(
            chunk(0, 0),
            [Some(chunk(-1, 0)), Some(chunk(1, 0)), None, None],
        );
        assert_eq!(added, 3);
        let edited =
            queue.enqueue_edit_impact(chunk(0, 0), [Some(chunk(1, 0)), Some(chunk(0, -1))]);
        assert_eq!(edited, 1);
        assert_eq!(queue.len(), 4);
    }

    #[test]
    fn drain_budget_never_exceeds_requested_work() {
        let mut queue = LightingWorkQueue::new();
        for x in 0..10 {
            assert_eq!(queue.enqueue(chunk(x, 0)), LightingEnqueueResult::Enqueued);
        }
        let mut output = Vec::new();
        assert_eq!(queue.drain_budget_into(3, &mut output), 3);
        assert_eq!(output.len(), 3);
        assert_eq!(queue.len(), 7);
        assert_eq!(queue.drain_budget_into(0, &mut output), 0);
        assert!(output.is_empty());
        assert_eq!(queue.len(), 7);
    }

    #[test]
    fn evicted_pending_positions_do_not_match_resident_work() {
        let mut queue = LightingWorkQueue::new();
        queue.enqueue(chunk(1, 0));
        queue.enqueue(chunk(99, 99));
        assert!(queue.has_pending_matching(|position| position == chunk(1, 0)));
        assert!(!queue.has_pending_matching(|position| position == chunk(5, 5)));
    }

    #[test]
    fn resident_rebuild_acknowledges_only_covered_positions() {
        let mut queue = LightingWorkQueue::new();
        let a = chunk(1, 0);
        let b = chunk(2, 0);
        let evicted = chunk(99, 99);
        queue.enqueue(a);
        queue.enqueue(b);
        queue.enqueue(evicted);

        queue.acknowledge_resident_rebuild(&[a, b]);
        assert_eq!(queue.len(), 1);
        let mut output = Vec::new();
        assert_eq!(queue.drain_budget_into(8, &mut output), 1);
        assert_eq!(output, vec![evicted]);
    }

    #[test]
    fn overflow_latches_rescan_instead_of_silently_dropping_dirty_work() {
        let mut queue = LightingWorkQueue::new();
        for x in 0..MAX_PENDING_LIGHT_CHUNKS as i32 {
            assert_eq!(queue.enqueue(chunk(x, 0)), LightingEnqueueResult::Enqueued);
        }
        assert_eq!(
            queue.enqueue(chunk(i32::MIN, i32::MAX)),
            LightingEnqueueResult::RescanRequired
        );
        assert!(queue.rescan_required());
        queue.acknowledge_rescan_started();
        assert!(!queue.rescan_required());
        assert_eq!(
            queue.enqueue(chunk(i32::MIN, i32::MAX)),
            LightingEnqueueResult::RescanRequired
        );
        assert!(queue.rescan_required());
        queue.clear_after_full_rebuild();
        assert!(queue.is_empty());
        assert!(!queue.rescan_required());
    }
}
