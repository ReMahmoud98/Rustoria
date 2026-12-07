//! Fixed-size terrain generation workers with bounded input and output queues.
//!
//! Jobs carry the streaming manager's cooperative cancellation token. Workers
//! return owned chunks and never access the live World or Android storage.

use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use rustoria_world::{Chunk, GenerationJob, TerrainGenerationError, TerrainGenerator};

/// Keep terrain generation to one background core on the mobile baseline.
/// Mesh construction already has its own workers; a second generator can
/// compete with the render/gameplay threads during rapid exploration.
pub const MAX_GENERATION_WORKERS: usize = 1;
pub const MAX_QUEUED_GENERATION_JOBS: usize = 2;

pub(crate) struct GenerationWorkerResult {
    pub job: GenerationJob,
    pub result: Result<Chunk, TerrainGenerationError>,
}

pub(crate) struct GenerationWorkerPool {
    task_sender: Option<SyncSender<GenerationJob>>,
    result_receiver: Option<Receiver<GenerationWorkerResult>>,
    workers: Vec<JoinHandle<()>>,
}

impl GenerationWorkerPool {
    pub(crate) fn new(generator: TerrainGenerator) -> Self {
        let worker_count = MAX_GENERATION_WORKERS;
        let queue_capacity = MAX_QUEUED_GENERATION_JOBS;
        let (task_sender, task_receiver) = mpsc::sync_channel::<GenerationJob>(queue_capacity);
        let (result_sender, result_receiver) =
            mpsc::sync_channel::<GenerationWorkerResult>(worker_count + queue_capacity);
        let task_receiver = Arc::new(Mutex::new(task_receiver));
        let mut workers = Vec::with_capacity(worker_count);

        for _ in 0..worker_count {
            let tasks = Arc::clone(&task_receiver);
            let results = result_sender.clone();
            workers.push(thread::spawn(move || loop {
                let task = match tasks.lock() {
                    Ok(receiver) => receiver.recv(),
                    Err(_) => return,
                };
                let Ok(job) = task else {
                    return;
                };
                let result =
                    generator.generate_chunk_cancellable(job.request.position, &job.cancellation);
                if results
                    .send(GenerationWorkerResult { job, result })
                    .is_err()
                {
                    return;
                }
            }));
        }
        drop(result_sender);

        Self {
            task_sender: Some(task_sender),
            result_receiver: Some(result_receiver),
            workers,
        }
    }

    pub(crate) fn try_submit(&self, job: GenerationJob) -> Result<(), GenerationJob> {
        let Some(sender) = self.task_sender.as_ref() else {
            return Err(job);
        };
        match sender.try_send(job) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(job) | TrySendError::Disconnected(job)) => Err(job),
        }
    }

    #[cfg(test)]
    pub(crate) fn drain_completed(&self, max_results: usize) -> Vec<GenerationWorkerResult> {
        let mut completed = Vec::with_capacity(
            max_results.min(MAX_GENERATION_WORKERS + MAX_QUEUED_GENERATION_JOBS),
        );
        self.drain_completed_into(max_results, &mut completed);
        completed
    }

    /// Drains into reusable runtime storage to avoid allocating on each tick.
    pub(crate) fn drain_completed_into(
        &self,
        max_results: usize,
        completed: &mut Vec<GenerationWorkerResult>,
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
}

impl Drop for GenerationWorkerPool {
    fn drop(&mut self) {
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
    use rustoria_world::{ChunkPosition, ChunkStreamingManager, StreamingConfig};

    #[test]
    fn worker_pool_returns_owned_chunks_for_the_exact_generation_job() {
        let mut manager = ChunkStreamingManager::new(StreamingConfig {
            view_distance_chunks: 2,
            preload_margin_chunks: 0,
            max_loaded_chunks: 16,
            max_generation_jobs: 2,
        });
        manager.refresh(ChunkPosition::default());
        let job = manager.take_generation_jobs(1).remove(0);
        let expected_position = job.request.position;
        let pool = GenerationWorkerPool::new(TerrainGenerator::new(7));
        assert!(pool.try_submit(job).is_ok());

        for _ in 0..10_000 {
            if let Some(result) = pool.drain_completed(1).into_iter().next() {
                let chunk = result.result.expect("valid coordinates must generate");
                assert_eq!(chunk.position(), expected_position);
                assert!(manager.complete_generation(&result.job));
                return;
            }
            thread::yield_now();
        }
        panic!("generated chunk result did not arrive");
    }

    #[test]
    fn cancelled_job_returns_a_cancellation_result() {
        let mut manager = ChunkStreamingManager::new(StreamingConfig {
            view_distance_chunks: 2,
            preload_margin_chunks: 0,
            max_loaded_chunks: 16,
            max_generation_jobs: 2,
        });
        manager.refresh(ChunkPosition::default());
        let job = manager.take_generation_jobs(1).remove(0);
        manager.refresh(ChunkPosition { x: 100, z: 100 });
        let pool = GenerationWorkerPool::new(TerrainGenerator::new(8));
        assert!(pool.try_submit(job).is_ok());
        for _ in 0..10_000 {
            if let Some(result) = pool.drain_completed(1).into_iter().next() {
                assert!(matches!(
                    result.result,
                    Err(TerrainGenerationError::Cancelled)
                ));
                assert!(manager.finish_cancelled_job(&result.job));
                return;
            }
            thread::yield_now();
        }
        panic!("cancelled generation result did not arrive");
    }
}
