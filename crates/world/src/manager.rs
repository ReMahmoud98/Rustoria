//! Stateful, bounded lifecycle management for requested world chunks.
//!
//! This manager owns scheduling metadata only. Terrain generation, disk I/O,
//! meshing and GPU uploads are performed by later systems.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use crate::{
    plan_chunk_requests_into, ChunkPosition, ChunkPriority, ChunkRequest, StreamingConfig,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChunkLifecycle {
    Requested,
    Generating,
    Ready,
    Resident,
    Dirty,
    EvictPending,
    CancelPending,
}

#[derive(Clone, Debug)]
pub struct TrackedChunk {
    pub request: ChunkRequest,
    pub lifecycle: ChunkLifecycle,
    cancellation: Option<GenerationCancellationToken>,
}

/// Cooperative cancellation signal for a generation worker.
#[derive(Clone, Debug)]
pub struct GenerationCancellationToken(Arc<AtomicBool>);

impl GenerationCancellationToken {
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
}

#[derive(Clone, Debug)]
pub struct GenerationJob {
    pub request: ChunkRequest,
    pub cancellation: GenerationCancellationToken,
}

impl GenerationJob {
    pub fn is_cancelled(&self) -> bool {
        self.cancellation.is_cancelled()
    }
}

/// Deduplicates chunk requests and keeps the generation queue bounded.
#[derive(Debug)]
pub struct ChunkStreamingManager {
    config: StreamingConfig,
    tracked: HashMap<ChunkPosition, TrackedChunk>,
    generation_queue: VecDeque<ChunkPosition>,
    request_scratch: Vec<ChunkRequest>,
    desired_scratch: HashSet<ChunkPosition>,
}

impl ChunkStreamingManager {
    pub fn new(config: StreamingConfig) -> Self {
        let config = config.normalized();
        Self {
            config,
            tracked: HashMap::with_capacity(config.max_loaded_chunks),
            generation_queue: VecDeque::with_capacity(config.max_loaded_chunks),
            request_scratch: Vec::with_capacity(config.max_loaded_chunks),
            desired_scratch: HashSet::with_capacity(config.max_loaded_chunks),
        }
    }

    pub const fn config(&self) -> StreamingConfig {
        self.config
    }

    /// Changes the planner's effective view radius for the next refresh.
    /// Existing resident chunks are retained until a later eviction policy runs.
    pub fn set_view_distance(&mut self, chunks: u32) -> u32 {
        self.config.set_view_distance(chunks);
        self.config.effective_view_distance()
    }

    /// Reconciles desired chunks with tracked work. Repeated refreshes do not
    /// enqueue duplicates. Queued obsolete work is discarded; running work is
    /// cooperatively cancelled and remains tracked until its worker acknowledges.
    pub fn refresh(&mut self, center: ChunkPosition) -> usize {
        plan_chunk_requests_into(center, self.config, &mut self.request_scratch);
        self.desired_scratch.clear();
        self.desired_scratch
            .extend(self.request_scratch.iter().map(|request| request.position));

        self.tracked.retain(|position, tracked| {
            if self.desired_scratch.contains(position) {
                return true;
            }
            match tracked.lifecycle {
                ChunkLifecycle::Requested => false,
                ChunkLifecycle::Generating => {
                    if let Some(token) = &tracked.cancellation {
                        token.cancel();
                    }
                    tracked.lifecycle = ChunkLifecycle::CancelPending;
                    true
                }
                _ => true,
            }
        });
        // Rebuild pending order from the latest center so movement reprioritizes
        // queued work without disturbing jobs already running.
        self.generation_queue.clear();
        for request in &self.request_scratch {
            if self
                .tracked
                .get(&request.position)
                .is_some_and(|tracked| tracked.lifecycle == ChunkLifecycle::Requested)
            {
                self.generation_queue.push_back(request.position);
            }
        }

        let mut added = 0;
        let queue_limit = self.config.max_loaded_chunks;
        for request in self.request_scratch.iter().copied() {
            if let Some(tracked) = self.tracked.get_mut(&request.position) {
                tracked.request = request;
                continue;
            }
            if self.tracked.len() >= queue_limit {
                break;
            }
            self.tracked.insert(
                request.position,
                TrackedChunk {
                    request,
                    lifecycle: ChunkLifecycle::Requested,
                    cancellation: None,
                },
            );
            self.generation_queue.push_back(request.position);
            added += 1;
        }
        added
    }

    /// Registers a chunk restored from persistence as already resident.
    ///
    /// Restored chunks bypass generation scheduling but remain part of the same
    /// bounded lifecycle map, so normal eviction and dirty-save rules still apply.
    pub fn restore_resident(&mut self, position: ChunkPosition, center: ChunkPosition) -> bool {
        let dx = u64::from(position.x.abs_diff(center.x));
        let dz = u64::from(position.z.abs_diff(center.z));
        let distance_squared = dx
            .saturating_mul(dx)
            .saturating_add(dz.saturating_mul(dz));
        let view_radius = u64::from(self.config.effective_view_distance());
        let request = ChunkRequest {
            position,
            priority: if distance_squared <= view_radius.saturating_mul(view_radius) {
                ChunkPriority::Visible
            } else {
                ChunkPriority::Prefetch
            },
            distance_squared,
        };

        if let Some(tracked) = self.tracked.get_mut(&position) {
            match tracked.lifecycle {
                ChunkLifecycle::Requested | ChunkLifecycle::Ready => {
                    tracked.lifecycle = ChunkLifecycle::Resident;
                    tracked.cancellation = None;
                    tracked.request = request;
                    self.generation_queue.retain(|queued| *queued != position);
                    true
                }
                ChunkLifecycle::Resident | ChunkLifecycle::Dirty => true,
                ChunkLifecycle::Generating
                | ChunkLifecycle::EvictPending
                | ChunkLifecycle::CancelPending => false,
            }
        } else {
            if self.tracked.len() >= self.config.max_loaded_chunks {
                return false;
            }
            self.tracked.insert(
                position,
                TrackedChunk {
                    request,
                    lifecycle: ChunkLifecycle::Resident,
                    cancellation: None,
                },
            );
            true
        }
    }

    /// Starts at most the configured number of generation jobs per call.
    pub fn take_generation_jobs(&mut self, requested_limit: usize) -> Vec<GenerationJob> {
        let available_slots = self
            .config
            .max_generation_jobs
            .saturating_sub(self.generating_count());
        let mut jobs = Vec::with_capacity(requested_limit.min(available_slots));
        self.take_generation_jobs_into(requested_limit, &mut jobs);
        jobs
    }

    /// Fills reusable caller-owned storage with the next bounded generation jobs.
    pub fn take_generation_jobs_into(
        &mut self,
        requested_limit: usize,
        jobs: &mut Vec<GenerationJob>,
    ) -> usize {
        jobs.clear();
        let available_slots = self
            .config
            .max_generation_jobs
            .saturating_sub(self.generating_count());
        let limit = requested_limit.min(available_slots);
        while jobs.len() < limit {
            let Some(position) = self.generation_queue.pop_front() else {
                break;
            };
            if let Some(tracked) = self.tracked.get_mut(&position) {
                if tracked.lifecycle == ChunkLifecycle::Requested {
                    tracked.lifecycle = ChunkLifecycle::Generating;
                    let cancellation =
                        GenerationCancellationToken(Arc::new(AtomicBool::new(false)));
                    tracked.cancellation = Some(cancellation.clone());
                    jobs.push(GenerationJob {
                        request: tracked.request,
                        cancellation,
                    });
                }
            }
        }
        jobs.len()
    }

    /// Completes a worker result only if it still owns the active generation token.
    /// This is the preferred API for asynchronous workers; position-only methods
    /// remain for synchronous callers that cannot outlive the current tick.
    pub fn complete_generation(&mut self, job: &GenerationJob) -> bool {
        let Some(tracked) = self.tracked.get_mut(&job.request.position) else {
            return false;
        };
        let Some(active_token) = tracked.cancellation.as_ref() else {
            return false;
        };
        if tracked.lifecycle != ChunkLifecycle::Generating
            || !Arc::ptr_eq(&active_token.0, &job.cancellation.0)
            || job.is_cancelled()
        {
            return false;
        }
        tracked.lifecycle = ChunkLifecycle::Ready;
        tracked.cancellation = None;
        true
    }

    /// Fails only the exact worker request, never a newer request for the same position.
    pub fn fail_generation_job(&mut self, job: &GenerationJob) -> bool {
        let Some(tracked) = self.tracked.get(&job.request.position) else {
            return false;
        };
        let owns_token = tracked
            .cancellation
            .as_ref()
            .is_some_and(|token| Arc::ptr_eq(&token.0, &job.cancellation.0));
        if tracked.lifecycle != ChunkLifecycle::Generating || !owns_token {
            return false;
        }
        self.tracked.remove(&job.request.position);
        true
    }

    /// Releases a cancelled worker only when its cancellation token matches.
    pub fn finish_cancelled_job(&mut self, job: &GenerationJob) -> bool {
        let Some(tracked) = self.tracked.get(&job.request.position) else {
            return false;
        };
        let owns_token = tracked
            .cancellation
            .as_ref()
            .is_some_and(|token| Arc::ptr_eq(&token.0, &job.cancellation.0));
        if tracked.lifecycle != ChunkLifecycle::CancelPending || !owns_token {
            return false;
        }
        self.tracked.remove(&job.request.position);
        true
    }

    /// Position-only completion for synchronous, same-call-stack callers.
    /// Asynchronous workers must use complete_generation(job) so stale results
    /// cannot complete a newer request for the same chunk coordinate.
    pub fn mark_generated(&mut self, position: ChunkPosition) -> bool {
        let Some(tracked) = self.tracked.get_mut(&position) else {
            return false;
        };
        if tracked.lifecycle != ChunkLifecycle::Generating {
            return false;
        }
        tracked.lifecycle = ChunkLifecycle::Ready;
        tracked.cancellation = None;
        true
    }

    /// Removes a generation request that failed for a permanent reason.
    /// Cancelled jobs must use finish_cancelled_generation instead.
    pub fn mark_generation_failed(&mut self, position: ChunkPosition) -> bool {
        if self.tracked.get(&position).map(|chunk| chunk.lifecycle)
            != Some(ChunkLifecycle::Generating)
        {
            return false;
        }
        self.tracked.remove(&position);
        true
    }

    /// Acknowledges that a cancelled worker has stopped and releases its slot.
    pub fn finish_cancelled_generation(&mut self, position: ChunkPosition) -> bool {
        if self.tracked.get(&position).map(|chunk| chunk.lifecycle)
            != Some(ChunkLifecycle::CancelPending)
        {
            return false;
        }
        self.tracked.remove(&position);
        true
    }

    pub fn mark_resident(&mut self, position: ChunkPosition) -> bool {
        self.transition(position, ChunkLifecycle::Ready, ChunkLifecycle::Resident)
    }

    pub fn mark_dirty(&mut self, position: ChunkPosition) -> bool {
        let Some(tracked) = self.tracked.get_mut(&position) else {
            return false;
        };
        if !matches!(
            tracked.lifecycle,
            ChunkLifecycle::Resident | ChunkLifecycle::Ready
        ) {
            return false;
        }
        tracked.lifecycle = ChunkLifecycle::Dirty;
        true
    }

    /// Marks a modified chunk saved and safe to evict later.
    pub fn mark_saved(&mut self, position: ChunkPosition) -> bool {
        self.transition(position, ChunkLifecycle::Dirty, ChunkLifecycle::Resident)
    }

    /// Dirty chunks cannot enter eviction until their changes are saved.
    pub fn begin_eviction(&mut self, position: ChunkPosition) -> bool {
        let Some(tracked) = self.tracked.get_mut(&position) else {
            return false;
        };
        if !matches!(
            tracked.lifecycle,
            ChunkLifecycle::Resident | ChunkLifecycle::Ready
        ) {
            return false;
        }
        tracked.lifecycle = ChunkLifecycle::EvictPending;
        true
    }

    pub fn finish_eviction(&mut self, position: ChunkPosition) -> bool {
        if self.tracked.get(&position).map(|chunk| chunk.lifecycle)
            != Some(ChunkLifecycle::EvictPending)
        {
            return false;
        }
        self.tracked.remove(&position);
        true
    }

    pub fn lifecycle(&self, position: ChunkPosition) -> Option<ChunkLifecycle> {
        self.tracked.get(&position).map(|chunk| chunk.lifecycle)
    }

    pub fn tracked_count(&self) -> usize {
        self.tracked.len()
    }

    pub fn queued_count(&self) -> usize {
        self.generation_queue.len()
    }

    pub fn generating_count(&self) -> usize {
        self.tracked
            .values()
            .filter(|chunk| {
                matches!(
                    chunk.lifecycle,
                    ChunkLifecycle::Generating | ChunkLifecycle::CancelPending
                )
            })
            .count()
    }

    /// Signals every active generation worker to stop before runtime teardown.
    pub fn cancel_all_generation_jobs(&mut self) {
        for tracked in self.tracked.values_mut() {
            if let Some(token) = &tracked.cancellation {
                token.cancel();
            }
        }
    }

    fn transition(
        &mut self,
        position: ChunkPosition,
        from: ChunkLifecycle,
        to: ChunkLifecycle,
    ) -> bool {
        let Some(tracked) = self.tracked.get_mut(&position) else {
            return false;
        };
        if tracked.lifecycle != from {
            return false;
        }
        tracked.lifecycle = to;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> StreamingConfig {
        StreamingConfig {
            view_distance_chunks: 2,
            preload_margin_chunks: 0,
            max_loaded_chunks: 128,
            max_generation_jobs: 2,
        }
    }

    #[test]
    fn refresh_reprioritizes_queued_work_after_player_moves() {
        let mut manager = ChunkStreamingManager::new(config());
        let first_center = ChunkPosition { x: 0, z: 0 };
        let next_center = ChunkPosition { x: 20, z: 0 };

        manager.refresh(first_center);
        manager.refresh(next_center);

        let jobs = manager.take_generation_jobs(1);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].request.position, next_center);
    }

    #[test]
    fn refresh_deduplicates_requests() {
        let mut manager = ChunkStreamingManager::new(config());
        let center = ChunkPosition::default();
        let first = manager.refresh(center);
        let second = manager.refresh(center);
        assert!(first > 0);
        assert_eq!(second, 0);
        assert_eq!(manager.queued_count(), first);
    }

    #[test]
    fn changing_manager_view_distance_expands_next_refresh() {
        let mut manager = ChunkStreamingManager::new(config());
        manager.refresh(ChunkPosition::default());
        let initial = manager.tracked_count();
        assert_eq!(manager.set_view_distance(4), 4);
        let added = manager.refresh(ChunkPosition::default());
        assert!(added > 0);
        assert!(manager.tracked_count() > initial);
    }

    #[test]
    fn generation_jobs_obey_concurrency_limit() {
        let mut manager = ChunkStreamingManager::new(config());
        manager.refresh(ChunkPosition::default());
        let jobs = manager.take_generation_jobs(100);
        assert_eq!(jobs.len(), 2);
        assert_eq!(manager.generating_count(), 2);
    }

    #[test]
    fn generation_jobs_into_reuses_caller_capacity() {
        let mut manager = ChunkStreamingManager::new(config());
        manager.refresh(ChunkPosition::default());
        let mut jobs = Vec::with_capacity(2);

        assert_eq!(manager.take_generation_jobs_into(2, &mut jobs), 2);
        let capacity = jobs.capacity();
        assert_eq!(jobs.len(), 2);

        assert_eq!(manager.take_generation_jobs_into(2, &mut jobs), 0);
        assert!(jobs.is_empty());
        assert_eq!(jobs.capacity(), capacity);
    }

    #[test]
    fn repeated_dispatch_does_not_exceed_concurrency_limit() {
        let mut manager = ChunkStreamingManager::new(config());
        manager.refresh(ChunkPosition::default());
        let first = manager.take_generation_jobs(2);
        let second = manager.take_generation_jobs(2);
        assert_eq!(first.len(), 2);
        assert!(second.is_empty());
        assert_eq!(manager.generating_count(), 2);

        assert!(manager.mark_generated(first[0].request.position));
        let third = manager.take_generation_jobs(1);
        assert_eq!(third.len(), 1);
        assert_eq!(manager.generating_count(), 2);
    }

    #[test]
    fn stale_queued_requests_are_removed_on_refresh() {
        let mut manager = ChunkStreamingManager::new(config());
        manager.refresh(ChunkPosition::default());
        manager.refresh(ChunkPosition { x: 100, z: 100 });
        assert!(manager.queued_count() <= 13);
        assert!(manager.lifecycle(ChunkPosition::default()).is_none());
    }

    #[test]
    fn obsolete_running_jobs_receive_cancellation_and_release_their_slot() {
        let mut manager = ChunkStreamingManager::new(config());
        manager.refresh(ChunkPosition::default());
        let job = manager.take_generation_jobs(1).remove(0);
        let position = job.request.position;

        manager.refresh(ChunkPosition { x: 100, z: 100 });
        assert!(job.is_cancelled());
        assert_eq!(
            manager.lifecycle(position),
            Some(ChunkLifecycle::CancelPending)
        );
        assert!(!manager.mark_generated(position));
        assert_eq!(manager.generating_count(), 1);
        let replacement_jobs = manager.take_generation_jobs(2);
        assert_eq!(replacement_jobs.len(), 1);
        assert_eq!(manager.generating_count(), 2);

        assert!(manager.finish_cancelled_generation(position));
        assert_eq!(manager.generating_count(), 1);
        assert!(manager.lifecycle(position).is_none());
    }

    #[test]
    fn shutdown_cancels_all_active_generation_tokens() {
        let mut manager = ChunkStreamingManager::new(config());
        manager.refresh(ChunkPosition::default());
        let jobs = manager.take_generation_jobs(2);
        assert!(!jobs.is_empty());
        assert!(jobs.iter().all(|job| !job.is_cancelled()));

        manager.cancel_all_generation_jobs();

        assert!(jobs.iter().all(GenerationJob::is_cancelled));
    }

    #[test]
    fn stale_worker_cannot_complete_or_fail_a_different_generation() {
        let mut manager = ChunkStreamingManager::new(config());
        let position = ChunkPosition::default();
        manager.refresh(position);
        let old_job = manager.take_generation_jobs(1).remove(0);

        manager.refresh(ChunkPosition { x: 100, z: 100 });
        assert!(manager.finish_cancelled_job(&old_job));

        manager.refresh(position);
        let new_job = manager.take_generation_jobs(1).remove(0);
        assert_eq!(new_job.request.position, old_job.request.position);
        assert!(!manager.complete_generation(&old_job));
        assert!(!manager.fail_generation_job(&old_job));
        assert_eq!(
            manager.lifecycle(position),
            Some(ChunkLifecycle::Generating)
        );
        assert!(manager.complete_generation(&new_job));
        assert_eq!(manager.lifecycle(position), Some(ChunkLifecycle::Ready));
    }

    #[test]
    fn restored_chunks_are_resident_and_never_queued_for_generation() {
        let mut manager = ChunkStreamingManager::new(StreamingConfig {
            max_loaded_chunks: 4,
            ..StreamingConfig::default()
        });
        let position = ChunkPosition { x: -3, z: 2 };
        assert!(manager.restore_resident(position, position));
        assert_eq!(
            manager.lifecycle(position),
            Some(ChunkLifecycle::Resident)
        );
        assert_eq!(manager.queued_count(), 0);
        assert!(manager.take_generation_jobs(4).is_empty());
    }

    #[test]
    fn cancelled_job_completion_requires_its_own_token() {
        let mut manager = ChunkStreamingManager::new(config());
        manager.refresh(ChunkPosition::default());
        let job = manager.take_generation_jobs(1).remove(0);
        manager.refresh(ChunkPosition { x: 100, z: 100 });
        assert!(job.is_cancelled());

        let forged = GenerationJob {
            request: job.request,
            cancellation: GenerationCancellationToken(Arc::new(AtomicBool::new(true))),
        };
        assert!(!manager.finish_cancelled_job(&forged));
        assert!(manager.finish_cancelled_job(&job));
    }

    #[test]
    fn lifecycle_requires_valid_transitions() {
        let mut manager = ChunkStreamingManager::new(config());
        manager.refresh(ChunkPosition::default());
        let request = manager.take_generation_jobs(1).remove(0);
        let position = request.request.position;
        assert!(!manager.mark_resident(position));
        assert!(manager.mark_generated(position));
        assert!(manager.mark_resident(position));
        assert_eq!(manager.lifecycle(position), Some(ChunkLifecycle::Resident));
    }

    #[test]
    fn dirty_chunks_must_be_saved_before_eviction() {
        let mut manager = ChunkStreamingManager::new(config());
        manager.refresh(ChunkPosition::default());
        let position = manager.take_generation_jobs(1).remove(0).request.position;
        assert!(manager.mark_generated(position));
        assert!(manager.mark_resident(position));
        assert!(manager.mark_dirty(position));
        assert!(!manager.begin_eviction(position));
        assert!(manager.mark_saved(position));
        assert!(manager.begin_eviction(position));
        assert!(manager.finish_eviction(position));
        assert!(manager.lifecycle(position).is_none());
    }

    #[test]
    fn queue_and_tracked_entries_respect_budget() {
        let mut cfg = config();
        cfg.max_loaded_chunks = 5;
        let mut manager = ChunkStreamingManager::new(cfg);
        manager.refresh(ChunkPosition::default());
        assert_eq!(manager.tracked_count(), 5);
        assert_eq!(manager.queued_count(), 5);
    }
}
