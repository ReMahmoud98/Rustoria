//! Owned, revision-stamped mesh jobs for bounded background meshing.
//!
//! Inputs contain only cloned CPU chunk data; workers never borrow or mutate
//! the live World. Results must be validated on the world-owning thread before
//! their mesh is installed or uploaded.

use std::sync::atomic::AtomicBool;

use rustoria_content_registry::materials::BlockFace;
use rustoria_content_registry::BaseGameContent;
use rustoria_renderer::{
    build_chunk_mesh_greedy_with_materials, build_chunk_mesh_greedy_with_materials_cancellable,
    ChunkMesh, ChunkNeighbors, MeshFaceDirection,
};
use rustoria_world::{Chunk, ChunkPosition, World};
use std::sync::OnceLock;

/// One immutable catalogue is reused by all mesh workers.
fn resolve_base_face_tile(block: rustoria_world::Block, face: MeshFaceDirection) -> Option<u8> {
    static CONTENT: OnceLock<BaseGameContent> = OnceLock::new();
    let content = CONTENT.get_or_init(BaseGameContent::new);
    let face = match face {
        MeshFaceDirection::Top => BlockFace::Top,
        MeshFaceDirection::Bottom => BlockFace::Bottom,
        MeshFaceDirection::North => BlockFace::North,
        MeshFaceDirection::South => BlockFace::South,
        MeshFaceDirection::East => BlockFace::East,
        MeshFaceDirection::West => BlockFace::West,
    };
    content
        .block_face_atlas_material(block, face)
        .map(|material| material.texture_tile_index)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ChunkRevision {
    position: Option<ChunkPosition>,
    revision: Option<u64>,
}

/// Immutable CPU input that can be moved to a mesh worker.
pub struct MeshBuildInput {
    position: ChunkPosition,
    center: Chunk,
    west: Option<Chunk>,
    east: Option<Chunk>,
    north: Option<Chunk>,
    south: Option<Chunk>,
    revisions: [ChunkRevision; 5],
}

/// Completed mesh plus the exact world revisions used to create it.
pub struct MeshBuildResult {
    position: ChunkPosition,
    mesh: ChunkMesh,
    revisions: [ChunkRevision; 5],
}

impl MeshBuildInput {
    /// Captures the target and its currently loaded horizontal neighbors.
    /// Returns None when the target chunk is no longer loaded.
    pub fn capture(world: &World, position: ChunkPosition) -> Option<Self> {
        let center = world.get_chunk(position)?.clone();
        let west_position = position
            .x
            .checked_sub(1)
            .map(|x| ChunkPosition { x, z: position.z });
        let east_position = position
            .x
            .checked_add(1)
            .map(|x| ChunkPosition { x, z: position.z });
        let north_position = position
            .z
            .checked_sub(1)
            .map(|z| ChunkPosition { x: position.x, z });
        let south_position = position
            .z
            .checked_add(1)
            .map(|z| ChunkPosition { x: position.x, z });

        let west = west_position.and_then(|p| world.get_chunk(p).cloned());
        let east = east_position.and_then(|p| world.get_chunk(p).cloned());
        let north = north_position.and_then(|p| world.get_chunk(p).cloned());
        let south = south_position.and_then(|p| world.get_chunk(p).cloned());

        let revisions = [
            ChunkRevision {
                position: Some(position),
                revision: Some(center.revision()),
            },
            revision_for(world, west_position),
            revision_for(world, east_position),
            revision_for(world, north_position),
            revision_for(world, south_position),
        ];

        Some(Self {
            position,
            center,
            west,
            east,
            north,
            south,
            revisions,
        })
    }

    /// Performs CPU-only greedy meshing. Safe to run away from the world owner.
    pub fn build(self) -> MeshBuildResult {
        let mesh = build_chunk_mesh_greedy_with_materials(
            &self.center,
            ChunkNeighbors {
                west: self.west.as_ref(),
                east: self.east.as_ref(),
                north: self.north.as_ref(),
                south: self.south.as_ref(),
            },
            resolve_base_face_tile,
        );
        MeshBuildResult {
            position: self.position,
            mesh,
            revisions: self.revisions,
        }
    }

    /// Performs greedy meshing but abandons the result when the worker pool is
    /// shutting down. Cancellation is checked between face slices.
    pub fn build_cancellable(self, cancellation: &AtomicBool) -> Option<MeshBuildResult> {
        let mesh = build_chunk_mesh_greedy_with_materials_cancellable(
            &self.center,
            ChunkNeighbors {
                west: self.west.as_ref(),
                east: self.east.as_ref(),
                north: self.north.as_ref(),
                south: self.south.as_ref(),
            },
            cancellation,
            resolve_base_face_tile,
        )?;
        Some(MeshBuildResult {
            position: self.position,
            mesh,
            revisions: self.revisions,
        })
    }
}

impl MeshBuildResult {
    pub const fn position(&self) -> ChunkPosition {
        self.position
    }

    /// Rejects results if the target or any neighbor changed/appeared/disappeared.
    /// Call immediately before committing the mesh on the world-owning thread.
    pub fn is_current(&self, world: &World) -> bool {
        self.revisions.iter().all(|stamp| {
            stamp
                .position
                .and_then(|position| world.get_chunk(position))
                .map(Chunk::revision)
                == stamp.revision
        })
    }

    pub fn into_mesh(self) -> ChunkMesh {
        self.mesh
    }
}

fn revision_for(world: &World, position: Option<ChunkPosition>) -> ChunkRevision {
    ChunkRevision {
        position,
        revision: position
            .and_then(|position| world.get_chunk(position))
            .map(Chunk::revision),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_world::Block;

    #[test]
    fn mesh_workers_attach_directional_base_game_atlas_tiles() {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(4, 5, 6, Block::GRASS));
        world.insert_chunk(chunk);
        let mesh = MeshBuildInput::capture(&world, ChunkPosition::default())
            .unwrap()
            .build()
            .into_mesh();
        assert_eq!(mesh.face_count(), 6);
        let content = BaseGameContent::new();
        let expected = [
            (BlockFace::East, "rustoria:block_grass_side"),
            (BlockFace::West, "rustoria:block_grass_side"),
            (BlockFace::Top, "rustoria:block_grass_top"),
            (BlockFace::Bottom, "rustoria:block_dirt"),
            (BlockFace::South, "rustoria:block_grass_side"),
            (BlockFace::North, "rustoria:block_grass_side"),
        ];
        for (face_index, (face, key)) in expected.into_iter().enumerate() {
            let region = content
                .materials
                .atlas_region(&rustoria_content_registry::ContentKey::new(key).unwrap())
                .unwrap();
            let tile = ((region.y / 16) * 16 + (region.x / 16)) as u8;
            assert_eq!(
                content
                    .block_face_atlas_material(Block::GRASS, face)
                    .unwrap()
                    .texture_tile_index,
                tile
            );
            for vertex in &mesh.vertices[face_index * 4..face_index * 4 + 4] {
                assert_eq!(vertex.atlas_tile_index, tile);
            }
        }
    }

    #[test]
    fn unknown_blocks_keep_the_untextured_sentinel() {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(1, 1, 1, Block(777)));
        world.insert_chunk(chunk);
        let mesh = MeshBuildInput::capture(&world, ChunkPosition::default())
            .unwrap()
            .build()
            .into_mesh();
        assert!(mesh
            .vertices
            .iter()
            .all(|vertex| vertex.atlas_tile_index == u8::MAX));
    }

    #[test]
    fn cancelled_mesh_build_returns_no_result() {
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));
        let input = MeshBuildInput::capture(&world, ChunkPosition::default()).unwrap();
        let cancelled = std::sync::atomic::AtomicBool::new(true);
        assert!(input.build_cancellable(&cancelled).is_none());
    }

    #[test]
    fn result_is_current_when_all_captured_chunks_are_unchanged() {
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));
        let result = MeshBuildInput::capture(&world, ChunkPosition::default())
            .unwrap()
            .build();
        assert!(result.is_current(&world));
    }

    #[test]
    fn result_is_rejected_after_target_edit() {
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));
        let result = MeshBuildInput::capture(&world, ChunkPosition::default())
            .unwrap()
            .build();
        world.set_block(1, 2, 1, Block::STONE).unwrap();
        assert!(!result.is_current(&world));
    }

    #[test]
    fn result_is_rejected_when_a_neighbor_appears() {
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));
        let result = MeshBuildInput::capture(&world, ChunkPosition::default())
            .unwrap()
            .build();
        world.insert_chunk(Chunk::new(ChunkPosition { x: 1, z: 0 }));
        assert!(!result.is_current(&world));
    }

    #[test]
    fn result_is_rejected_when_a_neighbor_is_removed() {
        let mut world = World::new();
        world.insert_chunk(Chunk::new(ChunkPosition::default()));
        world.insert_chunk(Chunk::new(ChunkPosition { x: -1, z: 0 }));
        let result = MeshBuildInput::capture(&world, ChunkPosition::default())
            .unwrap()
            .build();
        world.remove_chunk(ChunkPosition { x: -1, z: 0 });
        assert!(!result.is_current(&world));
    }

    #[test]
    fn missing_target_cannot_be_scheduled() {
        let world = World::new();
        assert!(MeshBuildInput::capture(&world, ChunkPosition::default()).is_none());
    }
}
