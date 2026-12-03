//! Budgeted chunk selection for the world streaming system.
//!
//! This module plans which chunks should be resident. It does not perform disk
//! I/O, terrain generation, meshing, or GPU uploads; those are separate stages.

use crate::ChunkPosition;

pub const MIN_VIEW_DISTANCE: u32 = 2;
pub const MAX_VIEW_DISTANCE: u32 = 16;
pub const MAX_STREAM_RADIUS: u32 = 64;
pub const MAX_LOADED_CHUNKS: usize = 1_024;
pub const MAX_GENERATION_JOBS: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StreamingConfig {
    /// User-adjustable radius in chunks. Larger values increase CPU, RAM and GPU work.
    pub view_distance_chunks: u32,
    /// Extra ring prepared ahead of movement; it is lower priority.
    pub preload_margin_chunks: u32,
    /// Maximum number of chunk requests returned by the planner.
    pub max_loaded_chunks: usize,
    /// Maximum generation tasks the scheduler may run at once.
    pub max_generation_jobs: usize,
}

impl Default for StreamingConfig {
    fn default() -> Self {
        Self {
            view_distance_chunks: 6,
            preload_margin_chunks: 2,
            max_loaded_chunks: 256,
            max_generation_jobs: 2,
        }
    }
}

impl StreamingConfig {
    /// Sets the actual view-distance setting used by the chunk planner.
    pub fn set_view_distance(&mut self, chunks: u32) {
        self.view_distance_chunks = chunks.clamp(MIN_VIEW_DISTANCE, MAX_VIEW_DISTANCE);
    }

    pub fn effective_view_distance(&self) -> u32 {
        self.view_distance_chunks
            .clamp(MIN_VIEW_DISTANCE, MAX_VIEW_DISTANCE)
    }

    /// Returns a bounded configuration safe for manager/runtime reservations.
    /// Zero chunk/job budgets remain valid as an explicit disabled setting.
    pub fn normalized(mut self) -> Self {
        self.view_distance_chunks = self.effective_view_distance();
        self.preload_margin_chunks = self
            .preload_margin_chunks
            .min(MAX_STREAM_RADIUS.saturating_sub(self.view_distance_chunks));
        self.max_loaded_chunks = self.max_loaded_chunks.min(MAX_LOADED_CHUNKS);
        self.max_generation_jobs = self.max_generation_jobs.min(MAX_GENERATION_JOBS);
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ChunkPriority {
    Visible,
    Prefetch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChunkRequest {
    pub position: ChunkPosition,
    pub priority: ChunkPriority,
    pub distance_squared: u64,
}

/// Larger view radii select more visible chunks, approximately proportional
/// to the square of the radius, until the resident request budget is reached.
pub fn plan_chunk_requests(center: ChunkPosition, config: StreamingConfig) -> Vec<ChunkRequest> {
    let mut requests = Vec::new();
    plan_chunk_requests_into(center, config, &mut requests);
    requests
}

/// Reuses caller-owned storage while producing the same deterministic request
/// order as `plan_chunk_requests`.
pub fn plan_chunk_requests_into(
    center: ChunkPosition,
    config: StreamingConfig,
    requests: &mut Vec<ChunkRequest>,
) {
    requests.clear();
    let config = config.normalized();
    if config.max_loaded_chunks == 0 {
        return;
    }

    let view_radius = config.effective_view_distance();
    let total_radius = view_radius
        .saturating_add(config.preload_margin_chunks)
        .min(MAX_STREAM_RADIUS);
    let radius = total_radius as i32;
    let view_radius_squared = u64::from(view_radius) * u64::from(view_radius);
    let total_radius_squared = u64::from(total_radius) * u64::from(total_radius);

    for dz in -radius..=radius {
        for dx in -radius..=radius {
            let distance_squared =
                (i64::from(dx) * i64::from(dx) + i64::from(dz) * i64::from(dz)) as u64;
            if distance_squared > total_radius_squared {
                continue;
            }

            let (Some(x), Some(z)) = (center.x.checked_add(dx), center.z.checked_add(dz)) else {
                continue;
            };

            requests.push(ChunkRequest {
                position: ChunkPosition { x, z },
                priority: if distance_squared <= view_radius_squared {
                    ChunkPriority::Visible
                } else {
                    ChunkPriority::Prefetch
                },
                distance_squared,
            });
        }
    }

    requests.sort_unstable_by_key(|request| {
        (
            request.priority,
            request.distance_squared,
            request.position.x,
            request.position.z,
        )
    });
    requests.truncate(config.max_loaded_chunks);
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_config_normalizes_all_allocation_and_radius_limits() {
        let config = StreamingConfig {
            view_distance_chunks: u32::MAX,
            preload_margin_chunks: u32::MAX,
            max_loaded_chunks: usize::MAX,
            max_generation_jobs: usize::MAX,
        }
        .normalized();

        assert_eq!(config.view_distance_chunks, MAX_VIEW_DISTANCE);
        assert_eq!(
            config.preload_margin_chunks,
            MAX_STREAM_RADIUS - MAX_VIEW_DISTANCE
        );
        assert_eq!(config.max_loaded_chunks, MAX_LOADED_CHUNKS);
        assert_eq!(config.max_generation_jobs, MAX_GENERATION_JOBS);
    }

    #[test]
    fn reusable_planner_matches_owned_result_without_reallocating() {
        let center = ChunkPosition { x: -7, z: 12 };
        let config = StreamingConfig {
            view_distance_chunks: 4,
            preload_margin_chunks: 1,
            max_loaded_chunks: 96,
            max_generation_jobs: 2,
        };
        let expected = plan_chunk_requests(center, config);
        let mut scratch = Vec::with_capacity(128);

        plan_chunk_requests_into(center, config, &mut scratch);
        let capacity = scratch.capacity();
        assert_eq!(scratch, expected);

        plan_chunk_requests_into(center, config, &mut scratch);
        assert_eq!(scratch, expected);
        assert_eq!(scratch.capacity(), capacity);
    }

    #[test]
    fn center_chunk_is_first_and_visible() {
        let requests = plan_chunk_requests(
            ChunkPosition { x: 4, z: -2 },
            StreamingConfig {
                view_distance_chunks: 2,
                preload_margin_chunks: 1,
                ..StreamingConfig::default()
            },
        );
        assert_eq!(requests[0].position, ChunkPosition { x: 4, z: -2 });
        assert_eq!(requests[0].priority, ChunkPriority::Visible);
    }

    #[test]
    fn changing_view_distance_changes_visible_chunk_count() {
        let center = ChunkPosition::default();
        let mut config = StreamingConfig {
            view_distance_chunks: 2,
            preload_margin_chunks: 0,
            max_loaded_chunks: 1024,
            ..StreamingConfig::default()
        };
        let low = plan_chunk_requests(center, config);
        config.set_view_distance(6);
        let high = plan_chunk_requests(center, config);
        let low_count = low
            .iter()
            .filter(|r| r.priority == ChunkPriority::Visible)
            .count();
        let high_count = high
            .iter()
            .filter(|r| r.priority == ChunkPriority::Visible)
            .count();
        assert!(high_count > low_count);
    }

    #[test]
    fn view_distance_is_clamped() {
        let mut config = StreamingConfig::default();
        config.set_view_distance(1);
        assert_eq!(config.effective_view_distance(), MIN_VIEW_DISTANCE);
        config.set_view_distance(100);
        assert_eq!(config.effective_view_distance(), MAX_VIEW_DISTANCE);
    }

    #[test]
    fn visible_chunks_are_prioritized_before_prefetch() {
        let requests = plan_chunk_requests(
            ChunkPosition::default(),
            StreamingConfig {
                view_distance_chunks: 2,
                preload_margin_chunks: 2,
                ..StreamingConfig::default()
            },
        );
        let first_prefetch = requests
            .iter()
            .position(|r| r.priority == ChunkPriority::Prefetch)
            .unwrap();
        assert!(requests[..first_prefetch]
            .iter()
            .all(|r| r.priority == ChunkPriority::Visible));
    }

    #[test]
    fn respects_loaded_chunk_budget() {
        let requests = plan_chunk_requests(
            ChunkPosition::default(),
            StreamingConfig {
                view_distance_chunks: 8,
                preload_margin_chunks: 4,
                max_loaded_chunks: 7,
                ..StreamingConfig::default()
            },
        );
        assert_eq!(requests.len(), 7);
    }

    #[test]
    fn zero_budget_returns_no_requests() {
        let requests = plan_chunk_requests(
            ChunkPosition::default(),
            StreamingConfig {
                max_loaded_chunks: 0,
                ..StreamingConfig::default()
            },
        );
        assert!(requests.is_empty());
    }

    #[test]
    fn handles_chunk_coordinate_edges() {
        let requests = plan_chunk_requests(
            ChunkPosition {
                x: i32::MAX,
                z: i32::MIN,
            },
            StreamingConfig {
                view_distance_chunks: 2,
                preload_margin_chunks: 0,
                ..StreamingConfig::default()
            },
        );
        assert!(requests.iter().all(|r| r.position.x >= i32::MAX - 2));
        assert!(requests.iter().all(|r| r.position.z <= i32::MIN + 2));
    }
}
