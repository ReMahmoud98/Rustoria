//! Budgeted chunk selection for the world streaming system.
//!
//! This module plans which chunks should be resident. It does not perform disk
//! I/O, terrain generation, meshing, or GPU uploads; those are separate stages.

use crate::ChunkPosition;

/// Hard safety bound so invalid settings cannot create an enormous scan.
pub const MAX_STREAM_RADIUS: u32 = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StreamingConfig {
    /// Chunks inside this radius are needed for the active view.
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

/// Selects nearby chunks, prioritizing the view area over the prefetch ring.
///
/// Selection uses a circular distance around the player's chunk. The renderer
/// must still perform camera-frustum culling before drawing selected chunks.
pub fn plan_chunk_requests(
    center: ChunkPosition,
    config: StreamingConfig,
) -> Vec<ChunkRequest> {
    if config.max_loaded_chunks == 0 {
        return Vec::new();
    }

    let view_radius = config.view_distance_chunks.min(MAX_STREAM_RADIUS);
    let total_radius = view_radius
        .saturating_add(config.preload_margin_chunks)
        .min(MAX_STREAM_RADIUS);
    let total_radius_i32 = total_radius as i32;
    let view_radius_squared = u64::from(view_radius) * u64::from(view_radius);
    let total_radius_squared = u64::from(total_radius) * u64::from(total_radius);

    let mut requests = Vec::new();

    for dz in -total_radius_i32..=total_radius_i32 {
        for dx in -total_radius_i32..=total_radius_i32 {
            let distance_squared = (i64::from(dx) * i64::from(dx)
                + i64::from(dz) * i64::from(dz)) as u64;

            if distance_squared > total_radius_squared {
                continue;
            }

            let (Some(x), Some(z)) =
                (center.x.checked_add(dx), center.z.checked_add(dz))
            else {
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
    requests
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn center_chunk_is_first_and_visible() {
        let requests = plan_chunk_requests(
            ChunkPosition { x: 4, z: -2 },
            StreamingConfig {
                view_distance_chunks: 1,
                preload_margin_chunks: 1,
                ..StreamingConfig::default()
            },
        );

        assert_eq!(requests[0].position, ChunkPosition { x: 4, z: -2 });
        assert_eq!(requests[0].priority, ChunkPriority::Visible);
    }

    #[test]
    fn visible_chunks_are_prioritized_before_prefetch() {
        let requests = plan_chunk_requests(
            ChunkPosition::default(),
            StreamingConfig {
                view_distance_chunks: 1,
                preload_margin_chunks: 2,
                ..StreamingConfig::default()
            },
        );

        let first_prefetch = requests
            .iter()
            .position(|request| request.priority == ChunkPriority::Prefetch)
            .expect("preload ring should exist");
        assert!(requests[..first_prefetch]
            .iter()
            .all(|request| request.priority == ChunkPriority::Visible));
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
            ChunkPosition { x: i32::MAX, z: i32::MIN },
            StreamingConfig {
                view_distance_chunks: 1,
                preload_margin_chunks: 0,
                ..StreamingConfig::default()
            },
        );
        assert!(requests.iter().all(|request| request.position.x <= i32::MAX));
        assert!(requests.iter().all(|request| request.position.z >= i32::MIN));
    }
}
