//! Bounded, single-writer scheduling primitives for world saves.
//!
//! This module does not perform I/O or spawn threads. The Android/application
//! layer owns the worker and storage backend, and must call `finish` only after
//! the active save has stopped using its session/storage handle.

use std::collections::VecDeque;

pub const MAX_SAVE_QUEUE_CAPACITY: usize = 64;

/// Stable application-assigned identity for one world.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct WorldSaveKey(pub u64);

/// Why a world needs to be persisted. Higher-priority requests upgrade queued work.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum SaveReason {
    Autosave,
    Pause,
    Close,
}

impl SaveReason {
    fn merge(self, other: Self) -> Self {
        self.max(other)
    }
}

/// A uniquely-ticketed save request handed to the single storage worker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SaveJob {
    pub world: WorldSaveKey,
    pub ticket: u64,
    pub reason: SaveReason,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveRequestOutcome {
    Queued { ticket: u64 },
    CoalescedPending { ticket: u64 },
    CoalescedInFlight { ticket: u64 },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveQueueError {
    Full,
    TicketExhausted,
    StaleCompletion,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SaveFinishOutcome {
    pub succeeded: bool,
    pub follow_up_queued: bool,
}

/// A bounded FIFO with at most one active writer and at most one pending
/// follow-up per active world. Repeated autosave signals never create duplicates.
#[derive(Debug)]
pub struct WorldSaveQueue {
    capacity: usize,
    pending: VecDeque<SaveJob>,
    in_flight: Option<SaveJob>,
    active_follow_up: Option<(WorldSaveKey, SaveReason)>,
    next_ticket: u64,
}

impl WorldSaveQueue {
    /// Capacity counts pending jobs plus the active job and is clamped to a
    /// conservative bound so callers cannot request an unbounded queue.
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.clamp(1, MAX_SAVE_QUEUE_CAPACITY);
        Self {
            capacity,
            pending: VecDeque::with_capacity(capacity),
            in_flight: None,
            active_follow_up: None,
            next_ticket: 1,
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    pub fn in_flight(&self) -> Option<SaveJob> {
        self.in_flight
    }

    pub fn is_idle(&self) -> bool {
        self.pending.is_empty() && self.in_flight.is_none()
    }

    /// Enqueues or coalesces a request. A full queue rejects new worlds rather
    /// than dropping dirty state; the caller must retain the dirty marker and retry.
    pub fn request(
        &mut self,
        world: WorldSaveKey,
        reason: SaveReason,
    ) -> Result<SaveRequestOutcome, SaveQueueError> {
        if let Some(active) = self.in_flight {
            if active.world == world {
                let ticket = active.ticket;
                self.active_follow_up = Some(match self.active_follow_up {
                    Some((_, existing)) => (world, existing.merge(reason)),
                    None => (world, reason),
                });
                return Ok(SaveRequestOutcome::CoalescedInFlight { ticket });
            }
        }

        if let Some(job) = self.pending.iter_mut().find(|job| job.world == world) {
            job.reason = job.reason.merge(reason);
            return Ok(SaveRequestOutcome::CoalescedPending { ticket: job.ticket });
        }

        if self.pending.len() + (if self.in_flight.is_some() { 1 } else { 0 }) >= self.capacity {
            return Err(SaveQueueError::Full);
        }

        let ticket = self.next_ticket;
        self.next_ticket = self
            .next_ticket
            .checked_add(1)
            .ok_or(SaveQueueError::TicketExhausted)?;
        self.pending.push_back(SaveJob {
            world,
            ticket,
            reason,
        });
        Ok(SaveRequestOutcome::Queued { ticket })
    }

    /// Cancels queued work for one world and removes its coalesced follow-up.
    ///
    /// An already-running writer is never cancelled: its storage/session handle
    /// must remain alive until the matching ticket is completed with finish().
    pub fn cancel_pending(&mut self, world: WorldSaveKey) -> bool {
        let previous_len = self.pending.len();
        self.pending.retain(|job| job.world != world);
        let mut cancelled = self.pending.len() != previous_len;
        if self
            .active_follow_up
            .is_some_and(|(active_world, _)| active_world == world)
        {
            self.active_follow_up = None;
            cancelled = true;
        }
        cancelled
    }

    /// Reserves the next job. No second job can be dispatched until finish().
    pub fn take_next(&mut self) -> Option<SaveJob> {
        if self.in_flight.is_some() {
            return None;
        }
        let job = self.pending.pop_front()?;
        self.in_flight = Some(job);
        Some(job)
    }

    /// Completes exactly the active ticket. A follow-up is queued if another
    /// save was requested while this world was being written.
    ///
    /// Failed writes are not retried in a tight loop: the caller receives
    /// `succeeded = false`, keeps the session dirty, and schedules a later retry.
    pub fn finish(
        &mut self,
        job: SaveJob,
        succeeded: bool,
    ) -> Result<SaveFinishOutcome, SaveQueueError> {
        if self.in_flight != Some(job) {
            return Err(SaveQueueError::StaleCompletion);
        }
        // Check ticket availability before releasing the active slot. On exhaustion,
        // the caller can still inspect/recover the same in-flight job without losing
        // the requested follow-up.
        if self.active_follow_up.is_some() && self.next_ticket.checked_add(1).is_none() {
            return Err(SaveQueueError::TicketExhausted);
        }

        self.in_flight = None;
        let follow_up_queued = if let Some((world, reason)) = self.active_follow_up.take() {
            let ticket = self.next_ticket;
            self.next_ticket += 1;
            self.pending.push_back(SaveJob {
                world,
                ticket,
                reason,
            });
            true
        } else {
            false
        };

        Ok(SaveFinishOutcome {
            succeeded,
            follow_up_queued,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_clamps_untrusted_capacity_before_allocation() {
        let queue = WorldSaveQueue::new(usize::MAX);
        assert_eq!(queue.capacity(), MAX_SAVE_QUEUE_CAPACITY);
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn queue_never_dispatches_two_writers_at_once() {
        let mut queue = WorldSaveQueue::new(3);
        queue
            .request(WorldSaveKey(1), SaveReason::Autosave)
            .unwrap();
        queue.request(WorldSaveKey(2), SaveReason::Pause).unwrap();

        let first = queue.take_next().unwrap();
        assert!(queue.take_next().is_none());
        queue.finish(first, true).unwrap();

        let second = queue.take_next().unwrap();
        assert_eq!(second.world, WorldSaveKey(2));
    }

    #[test]
    fn duplicate_pending_requests_coalesce_and_upgrade_priority() {
        let mut queue = WorldSaveQueue::new(2);
        let first = queue
            .request(WorldSaveKey(7), SaveReason::Autosave)
            .unwrap();
        let second = queue.request(WorldSaveKey(7), SaveReason::Close).unwrap();

        assert!(matches!(first, SaveRequestOutcome::Queued { .. }));
        assert!(matches!(
            second,
            SaveRequestOutcome::CoalescedPending { .. }
        ));
        assert_eq!(queue.pending_count(), 1);
        assert_eq!(queue.take_next().unwrap().reason, SaveReason::Close);
    }

    #[test]
    fn requests_during_active_save_create_one_coalesced_follow_up() {
        let mut queue = WorldSaveQueue::new(1);
        queue
            .request(WorldSaveKey(4), SaveReason::Autosave)
            .unwrap();
        let active = queue.take_next().unwrap();

        assert!(matches!(
            queue.request(WorldSaveKey(4), SaveReason::Autosave),
            Ok(SaveRequestOutcome::CoalescedInFlight { .. })
        ));
        queue.request(WorldSaveKey(4), SaveReason::Close).unwrap();
        let finished = queue.finish(active, true).unwrap();

        assert!(finished.follow_up_queued);
        let follow_up = queue.take_next().unwrap();
        assert_eq!(follow_up.world, WorldSaveKey(4));
        assert_eq!(follow_up.reason, SaveReason::Close);
    }

    #[test]
    fn queue_rejects_new_worlds_at_capacity_without_dropping_existing_work() {
        let mut queue = WorldSaveQueue::new(2);
        queue
            .request(WorldSaveKey(1), SaveReason::Autosave)
            .unwrap();
        let active = queue.take_next().unwrap();
        queue.request(WorldSaveKey(2), SaveReason::Pause).unwrap();

        assert_eq!(
            queue.request(WorldSaveKey(3), SaveReason::Autosave),
            Err(SaveQueueError::Full)
        );
        assert_eq!(queue.pending_count(), 1);
        assert_eq!(queue.in_flight(), Some(active));
    }

    #[test]
    fn cancellation_removes_pending_world_without_affecting_active_writer() {
        let mut queue = WorldSaveQueue::new(3);
        queue.request(WorldSaveKey(1), SaveReason::Close).unwrap();
        queue
            .request(WorldSaveKey(2), SaveReason::Autosave)
            .unwrap();
        let active = queue.take_next().unwrap();

        assert_eq!(active.world, WorldSaveKey(1));
        assert!(queue.cancel_pending(WorldSaveKey(2)));
        assert_eq!(queue.pending_count(), 0);
        assert_eq!(queue.in_flight(), Some(active));
        assert!(!queue.cancel_pending(WorldSaveKey(2)));
    }

    #[test]
    fn cancellation_during_active_save_removes_only_its_follow_up() {
        let mut queue = WorldSaveQueue::new(2);
        queue
            .request(WorldSaveKey(8), SaveReason::Autosave)
            .unwrap();
        let active = queue.take_next().unwrap();
        queue.request(WorldSaveKey(8), SaveReason::Close).unwrap();

        assert!(queue.cancel_pending(WorldSaveKey(8)));
        assert_eq!(queue.in_flight(), Some(active));
        assert!(!queue.finish(active, true).unwrap().follow_up_queued);
        assert!(queue.is_idle());
    }

    #[test]
    fn failed_save_is_reported_without_hot_loop_retry() {
        let mut queue = WorldSaveQueue::new(1);
        queue.request(WorldSaveKey(9), SaveReason::Pause).unwrap();
        let job = queue.take_next().unwrap();

        let outcome = queue.finish(job, false).unwrap();
        assert!(!outcome.succeeded);
        assert!(!outcome.follow_up_queued);
        assert!(queue.is_idle());
    }

    #[test]
    fn ticket_exhaustion_does_not_drop_active_job_or_follow_up() {
        let mut queue = WorldSaveQueue::new(1);
        queue
            .request(WorldSaveKey(5), SaveReason::Autosave)
            .unwrap();
        let active = queue.take_next().unwrap();
        queue.request(WorldSaveKey(5), SaveReason::Close).unwrap();
        queue.next_ticket = u64::MAX;

        assert_eq!(
            queue.finish(active, true),
            Err(SaveQueueError::TicketExhausted)
        );
        assert_eq!(queue.in_flight(), Some(active));
        assert_eq!(
            queue.active_follow_up,
            Some((WorldSaveKey(5), SaveReason::Close))
        );
    }

    #[test]
    fn stale_or_duplicate_completion_cannot_release_another_job() {
        let mut queue = WorldSaveQueue::new(2);
        queue
            .request(WorldSaveKey(1), SaveReason::Autosave)
            .unwrap();
        let job = queue.take_next().unwrap();
        let forged = SaveJob {
            ticket: job.ticket + 1,
            ..job
        };

        assert_eq!(
            queue.finish(forged, true),
            Err(SaveQueueError::StaleCompletion)
        );
        assert_eq!(queue.in_flight(), Some(job));
        queue.finish(job, true).unwrap();
        assert_eq!(
            queue.finish(job, true),
            Err(SaveQueueError::StaleCompletion)
        );
    }
}
