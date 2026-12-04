//! Fixed-size CPU mesh worker pool with bounded input and output queues.
//!
//! Workers only consume owned MeshBuildInput values and return CPU meshes.
//! They never access World, renderer/GPU state, JNI, or Android storage.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use crate::{MeshBuildInput, MeshBuildResult};

pub const MAX_MESH_WORKERS: usize = 4;
pub const MAX_QUEUED_MESH_JOBS: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeshSubmitError {
    QueueFull,
    Disconnected,
}

pub struct MeshWorkerPool {
    task_sender: Option<SyncSender<MeshBuildInput>>,
    result_receiver: Option<Receiver<MeshBuildResult>>,
    workers: Vec<JoinHandle<()>>,
    worker_count: usize,
    queue_capacity: usize,
    shutdown: Arc<AtomicBool>,
}

impl MeshWorkerPool {
    /// Creates a fixed worker set. Both worker and pending-job counts are clamped
    /// to conservative limits suitable for memory-constrained mobile devices.
    pub fn new(worker_count: usize, queue_capacity: usize) -> Self {
        let worker_count = worker_count.clamp(1, MAX_MESH_WORKERS);
        let queue_capacity = queue_capacity.clamp(1, MAX_QUEUED_MESH_JOBS);
        let (task_sender, task_receiver) = mpsc::sync_channel::<MeshBuildInput>(queue_capacity);
        // Keep completed meshes bounded to one buffered result per worker.
        // Backpressure then stops workers from draining the bounded input
        // queue faster than the world-owning thread can commit their results.
        let (result_sender, result_receiver) = mpsc::sync_channel::<MeshBuildResult>(worker_count);
        let task_receiver = Arc::new(Mutex::new(task_receiver));
        let shutdown = Arc::new(AtomicBool::new(false));
        let mut workers = Vec::with_capacity(worker_count);

        for _ in 0..worker_count {
            let tasks = Arc::clone(&task_receiver);
            let results = result_sender.clone();
            let worker_shutdown = Arc::clone(&shutdown);
            workers.push(thread::spawn(move || loop {
                // Hold the mutex only while waiting for and taking one job.
                // Meshing itself runs outside the lock on separate workers.
                let task = match tasks.lock() {
                    Ok(receiver) => receiver.recv(),
                    Err(_) => return,
                };
                let Ok(input) = task else {
                    return;
                };
                if worker_shutdown.load(Ordering::Acquire) {
                    return;
                }
                let Some(result) = input.build_cancellable(&worker_shutdown) else {
                    return;
                };
                if results.send(result).is_err() {
                    return;
                }
            }));
        }
        drop(result_sender);

        Self {
            task_sender: Some(task_sender),
            result_receiver: Some(result_receiver),
            workers,
            worker_count,
            queue_capacity,
            shutdown,
        }
    }

    /// Attempts to enqueue without blocking the caller. On saturation the input
    /// is dropped; callers must retain the chunk position and recapture a fresh
    /// immutable snapshot when they retry, rather than assuming input ownership
    /// is returned by this compact error type.
    pub fn try_submit(&self, input: MeshBuildInput) -> Result<(), MeshSubmitError> {
        let Some(sender) = self.task_sender.as_ref() else {
            return Err(MeshSubmitError::Disconnected);
        };
        match sender.try_send(input) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_input)) => Err(MeshSubmitError::QueueFull),
            Err(TrySendError::Disconnected(_input)) => Err(MeshSubmitError::Disconnected),
        }
    }

    /// Collects at most max_results completed meshes without waiting.
    /// Results still require MeshBuildResult::is_current before world commit.
    pub fn drain_completed(&self, max_results: usize) -> Vec<MeshBuildResult> {
        let mut completed = Vec::with_capacity(max_results.min(self.worker_count));
        self.drain_completed_into(max_results, &mut completed);
        completed
    }

    /// Drains completed results into caller-owned storage to avoid per-tick
    /// allocations in the runtime hot path.
    pub fn drain_completed_into(
        &self,
        max_results: usize,
        completed: &mut Vec<MeshBuildResult>,
    ) -> usize {
        completed.clear();
        let Some(receiver) = self.result_receiver.as_ref() else {
            return 0;
        };
        for _ in 0..max_results {
            match receiver.try_recv() {
                Ok(result) => completed.push(result),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        completed.len()
    }

    pub const fn worker_count(&self) -> usize {
        self.worker_count
    }

    pub const fn queue_capacity(&self) -> usize {
        self.queue_capacity
    }
}

impl Drop for MeshWorkerPool {
    fn drop(&mut self) {
        // Stop active meshing at the next face-slice boundary and prevent
        // queued inputs from starting while the pool is being torn down.
        self.shutdown.store(true, Ordering::Release);
        // Closing the result receiver lets a worker already publishing a
        // completed mesh exit instead of deadlocking shutdown.
        self.result_receiver.take();
        self.task_sender.take();
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_world::{Chunk, ChunkPosition, World};

    #[test]
    fn worker_and_queue_limits_are_clamped() {
        let pool = MeshWorkerPool::new(usize::MAX, usize::MAX);
        assert_eq!(pool.worker_count(), MAX_MESH_WORKERS);
        assert_eq!(pool.queue_capacity(), MAX_QUEUED_MESH_JOBS);
    }

    #[test]
    fn accepts_only_inputs_for_loaded_chunks() {
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));
        assert!(MeshBuildInput::capture(&world, ChunkPosition::default()).is_some());
        assert!(MeshBuildInput::capture(&world, ChunkPosition { x: 9, z: 9 }).is_none());
    }

    #[test]
    fn worker_pool_constructs_with_minimum_bounded_capacity() {
        let pool = MeshWorkerPool::new(0, 0);
        assert_eq!(pool.worker_count(), 1);
        assert_eq!(pool.queue_capacity(), 1);
    }
}
