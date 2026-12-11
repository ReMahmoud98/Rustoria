//! Renderer boundary and memory-conscious CPU voxel meshing.
//!
//! Mesh vertices use byte-sized chunk-local coordinates and RGB channels.
//! Four vertices plus six u32 indices describe each visible quad.

pub mod camera;
pub mod draw;
pub mod dropped_items;
pub mod frustum;
#[cfg(target_os = "android")]
pub mod gles;
pub mod gpu_memory;
pub mod mesh_format;
pub mod particles;
pub mod shaders;
pub mod target_outline;
pub mod villager_models;
pub use camera::view_projection_matrix;
pub use draw::{build_gles_draw_commands, DrawListStats, GLES_DRAW_RECORD_BYTES};
pub use dropped_items::{
    build_dropped_item_render_batch, build_dropped_item_render_batch_with_uvs,
    decode_dropped_item_records, DroppedItemBuildStats, DroppedItemDrawRange,
    DroppedItemRenderBatch, DroppedItemRenderInstance, DROPPED_ITEM_RECORD_BYTES,
    DROPPED_ITEM_UV_COMPONENTS, DROPPED_ITEM_UV_OFFSET, DROPPED_ITEM_VERTICES_PER_STACK,
    MAX_DROPPED_ITEM_RECORDS, MAX_DROPPED_ITEM_VERTEX_BYTES, MAX_DROPPED_ITEM_VERTICES,
};
pub use frustum::Frustum;
pub use gpu_memory::{
    GpuMemoryBudget, GpuMemoryStats, MAX_GPU_MESH_BYTES, MAX_GPU_RESIDENT_CHUNKS,
    MAX_PACKED_MESH_BYTES_PER_CHUNK, MAX_RETIRED_GPU_BUFFERS,
};
pub use mesh_format::{
    PACKED_ATLAS_TILE_OFFSET, PACKED_COLOR_COMPONENTS, PACKED_COLOR_OFFSET, PACKED_PADDING_OFFSET,
    PACKED_POSITION_COMPONENTS, PACKED_POSITION_OFFSET, PACKED_VERTEX_STRIDE,
};
pub use particles::{Particle, ParticleSettings, ParticleSystem, ParticleTickReport};
pub use target_outline::{build_target_outline, TargetOutline, TARGET_OUTLINE_BYTES};
pub use villager_models::{
    build_villager_model, build_villager_model_render_batch, VillagerModelInstance,
    VillagerModelMesh, VillagerModelRenderBatch, VillagerModelVertex,
    MAX_VILLAGER_MODEL_BATCH_BYTES, MAX_VILLAGER_MODEL_BATCH_VERTICES, MAX_VILLAGER_MODEL_INDICES,
    MAX_VILLAGER_MODEL_INSTANCES, MAX_VILLAGER_MODEL_VERTICES, VILLAGER_MODEL_VERTEX_STRIDE,
};

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};

use rustoria_world::{
    Block, BlockEditImpact, Chunk, ChunkPosition, ChunkTopologyImpact, CHUNK_DEPTH, CHUNK_HEIGHT,
    CHUNK_WIDTH,
};

pub const MAX_MESH_QUEUE_CAPACITY: usize = 8_192;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameSize {
    pub width: u32,
    pub height: u32,
}

impl FrameSize {
    pub const fn is_valid(self) -> bool {
        self.width > 0 && self.height > 0
    }
}

pub trait Renderer {
    type Error;
    fn resize(&mut self, size: FrameSize) -> Result<(), Self::Error>;
    fn render_frame(&mut self) -> Result<(), Self::Error>;
}

/// Deduplicated, bounded mesh rebuild queue. The caller drains only a small
/// number of entries per frame to avoid large CPU spikes during block edits.
#[derive(Clone, Debug)]
pub struct MeshBuildQueue {
    capacity: usize,
    queued: VecDeque<ChunkPosition>,
    membership: HashSet<ChunkPosition>,
    full_rescan_required: bool,
}

impl MeshBuildQueue {
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity.clamp(1, MAX_MESH_QUEUE_CAPACITY);
        Self {
            capacity,
            queued: VecDeque::with_capacity(capacity),
            membership: HashSet::with_capacity(capacity),
            full_rescan_required: false,
        }
    }

    /// Returns false when the position is already queued or the queue is full.
    pub fn enqueue(&mut self, position: ChunkPosition) -> bool {
        if self.membership.contains(&position) {
            return false;
        }
        if self.queued.len() >= self.capacity {
            self.full_rescan_required = true;
            return false;
        }
        self.membership.insert(position);
        self.queued.push_back(position);
        true
    }

    pub fn is_full(&self) -> bool {
        self.queued.len() >= self.capacity
    }

    /// Removes one pending position when its transient mesh is evicted.
    /// In-flight jobs are invalidated separately by the runtime's mesh epoch.
    pub fn remove(&mut self, position: ChunkPosition) -> bool {
        if !self.membership.remove(&position) {
            return false;
        }
        if let Some(index) = self.queued.iter().position(|queued| *queued == position) {
            self.queued.remove(index);
            true
        } else {
            false
        }
    }

    pub const fn full_rescan_required(&self) -> bool {
        self.full_rescan_required
    }

    /// Drops the partial queue and signals the runtime to rebuild it from the
    /// authoritative loaded-world snapshot.
    pub fn begin_full_rescan(&mut self) -> bool {
        if !self.full_rescan_required {
            return false;
        }
        self.queued.clear();
        self.membership.clear();
        self.full_rescan_required = false;
        true
    }

    /// Appends at most the requested number of positions into a reusable buffer.
    /// Reusing the caller's buffer avoids a fresh allocation on every frame.
    pub fn drain_budget_into(&mut self, budget: usize, output: &mut Vec<ChunkPosition>) -> usize {
        output.clear();
        let count = budget.min(self.queued.len());
        for _ in 0..count {
            if let Some(position) = self.queued.pop_front() {
                self.membership.remove(&position);
                output.push(position);
            }
        }
        count
    }

    /// Queues the edited chunk and any loaded horizontal neighbors whose
    /// boundary faces may have changed. Duplicate requests remain coalesced.
    pub fn enqueue_edit_impact(&mut self, impact: BlockEditImpact) -> usize {
        let mut added = 0;
        if let Some(position) = impact.changed_chunk {
            if self.enqueue(position) {
                added += 1;
            }
        }
        for position in impact.neighbor_chunks_to_remesh.into_iter().flatten() {
            if self.enqueue(position) {
                added += 1;
            }
        }
        added
    }

    /// Queues initial mesh work and loaded neighbors affected by chunk topology changes.
    pub fn enqueue_topology_impact(&mut self, impact: ChunkTopologyImpact) -> usize {
        let mut added = 0;
        if let Some(position) = impact.chunk_to_build {
            if self.enqueue(position) {
                added += 1;
            }
        }
        for position in impact.neighbors_to_remesh.into_iter().flatten() {
            if self.enqueue(position) {
                added += 1;
            }
        }
        added
    }

    /// Convenience API for callers that do not keep a reusable output buffer.
    pub fn take_budget(&mut self, budget: usize) -> Vec<ChunkPosition> {
        let mut result = Vec::with_capacity(budget.min(self.queued.len()));
        self.drain_budget_into(budget, &mut result);
        result
    }

    pub fn len(&self) -> usize {
        self.queued.len()
    }
    pub fn is_empty(&self) -> bool {
        self.queued.is_empty()
    }
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

/// CPU terrain vertex with local position, fallback color, and atlas tile metadata.
/// For atlas-backed faces, color bytes carry block-local U/V and brightness; for
/// untextured faces they retain fallback RGB. JNI/GLES packs a stable 10-byte record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(C)]
pub struct PackedMeshVertex {
    pub position: [u16; 3],
    pub color: [u8; 3],
    /// Canonical atlas tile index; 255 means no registered tile.
    pub atlas_tile_index: u8,
}

/// Indexed triangle mesh. Each visible quad stores four vertices and six indices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChunkMesh {
    pub vertices: Vec<PackedMeshVertex>,
    pub indices: Vec<u32>,
}

impl ChunkMesh {
    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    pub fn index_count(&self) -> usize {
        self.indices.len()
    }

    pub fn face_count(&self) -> usize {
        self.indices.len() / 6
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn allocated_bytes(&self) -> usize {
        self.vertices.capacity() * std::mem::size_of::<PackedMeshVertex>()
            + self.indices.capacity() * std::mem::size_of::<u32>()
    }
}

/// Builds exposed faces within one chunk. Faces at chunk boundaries are emitted
/// until a world-aware neighboring-chunk mesher is connected.
pub fn build_chunk_mesh(chunk: &Chunk) -> ChunkMesh {
    const FACES: [([[u8; 3]; 4], [i32; 3]); 6] = [
        ([[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]], [0, 0, 1]),
        ([[1, 0, 0], [0, 0, 0], [0, 1, 0], [1, 1, 0]], [0, 0, -1]),
        ([[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]], [-1, 0, 0]),
        ([[1, 0, 1], [1, 0, 0], [1, 1, 0], [1, 1, 1]], [1, 0, 0]),
        ([[0, 1, 1], [1, 1, 1], [1, 1, 0], [0, 1, 0]], [0, 1, 0]),
        ([[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]], [0, -1, 0]),
    ];
    const TRIANGLE: [u32; 6] = [0, 1, 2, 0, 2, 3];

    // Small initial reservations avoid repeated tiny reallocations without
    // reserving worst-case memory for every mostly-empty chunk.
    let mut mesh = ChunkMesh {
        vertices: Vec::with_capacity(256),
        indices: Vec::with_capacity(384),
    };

    for y in 0..CHUNK_HEIGHT {
        for z in 0..CHUNK_DEPTH {
            for x in 0..CHUNK_WIDTH {
                let block = chunk.get(x, y, z).unwrap_or(Block::AIR);
                if block.is_air() {
                    continue;
                }
                let color = block_color(block);
                for (corners, normal) in FACES {
                    let nx = x as i32 + normal[0];
                    let ny = y as i32 + normal[1];
                    let nz = z as i32 + normal[2];
                    let neighbor_is_air = nx < 0
                        || ny < 0
                        || nz < 0
                        || nx >= CHUNK_WIDTH as i32
                        || ny >= CHUNK_HEIGHT as i32
                        || nz >= CHUNK_DEPTH as i32
                        || chunk
                            .get(nx as usize, ny as usize, nz as usize)
                            .map_or(true, Block::is_air);
                    if !neighbor_is_air {
                        continue;
                    }

                    let base = mesh.vertices.len() as u32;
                    for corner in corners {
                        mesh.vertices.push(PackedMeshVertex {
                            position: [
                                x as u16 + u16::from(corner[0]),
                                y as u16 + u16::from(corner[1]),
                                z as u16 + u16::from(corner[2]),
                            ],
                            color,
                            atlas_tile_index: NO_ATLAS_TILE,
                        });
                    }
                    mesh.indices
                        .extend(TRIANGLE.iter().map(|index| base + index));
                }
            }
        }
    }
    mesh
}

/// Direction of a block face in the canonical material registry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeshFaceDirection {
    Top,
    Bottom,
    North,
    South,
    East,
    West,
}

/// Sentinel for mesh vertices whose block has no registered atlas tile.
pub const NO_ATLAS_TILE: u8 = u8::MAX;

#[derive(Clone, Copy)]
struct FaceSpec {
    normal_axis: usize,
    sign: i32,
    u_axis: usize,
    v_axis: usize,
}

const GREEDY_FACES: [FaceSpec; 6] = [
    FaceSpec {
        normal_axis: 0,
        sign: 1,
        u_axis: 1,
        v_axis: 2,
    },
    FaceSpec {
        normal_axis: 0,
        sign: -1,
        u_axis: 2,
        v_axis: 1,
    },
    FaceSpec {
        normal_axis: 1,
        sign: 1,
        u_axis: 2,
        v_axis: 0,
    },
    FaceSpec {
        normal_axis: 1,
        sign: -1,
        u_axis: 0,
        v_axis: 2,
    },
    FaceSpec {
        normal_axis: 2,
        sign: 1,
        u_axis: 0,
        v_axis: 1,
    },
    FaceSpec {
        normal_axis: 2,
        sign: -1,
        u_axis: 1,
        v_axis: 0,
    },
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FaceMaskCell {
    block: Block,
    brightness: u8,
}

impl FaceMaskCell {
    const EMPTY: Self = Self {
        block: Block::AIR,
        brightness: 0,
    };
}

fn face_brightness(chunk: &Chunk, position: [usize; 3]) -> u8 {
    if !chunk.lighting_is_valid() {
        return u8::MAX;
    }
    let Some(index) =
        rustoria_world::PackedLightArray::index(position[0], position[1], position[2])
    else {
        return u8::MAX;
    };
    let sky = chunk.lighting().sky().get(index).unwrap_or(0);
    let block = chunk.lighting().block().get(index).unwrap_or(0);
    sky.max(block).saturating_mul(17)
}

fn axis_size(axis: usize) -> usize {
    match axis {
        0 => CHUNK_WIDTH,
        1 => CHUNK_HEIGHT,
        _ => CHUNK_DEPTH,
    }
}

fn block_at_axes(chunk: &Chunk, p: [usize; 3]) -> Block {
    chunk.get(p[0], p[1], p[2]).unwrap_or(Block::AIR)
}

/// Loaded horizontal neighbors used to suppress faces shared by adjacent chunks.
#[derive(Clone, Copy, Debug, Default)]
pub struct ChunkNeighbors<'a> {
    pub west: Option<&'a Chunk>,
    pub east: Option<&'a Chunk>,
    pub north: Option<&'a Chunk>,
    pub south: Option<&'a Chunk>,
}

/// Greedy meshing merges adjacent coplanar faces of the same block type.
/// Missing neighbors are treated as air, so newly loaded chunks can be meshed
/// immediately and remeshed when their neighbors arrive.
pub fn build_chunk_mesh_greedy(chunk: &Chunk) -> ChunkMesh {
    build_chunk_mesh_greedy_with_neighbors(chunk, ChunkNeighbors::default())
}

pub fn build_chunk_mesh_greedy_with_neighbors(
    chunk: &Chunk,
    neighbors: ChunkNeighbors<'_>,
) -> ChunkMesh {
    build_chunk_mesh_greedy_inner(chunk, neighbors, None, None)
        .expect("non-cancellable greedy meshing cannot be cancelled")
}

/// Builds a greedy mesh while checking a worker-shutdown signal between face
/// slices. Returns None when the caller requests cancellation.
pub fn build_chunk_mesh_greedy_with_neighbors_cancellable(
    chunk: &Chunk,
    neighbors: ChunkNeighbors<'_>,
    cancellation: &AtomicBool,
) -> Option<ChunkMesh> {
    build_chunk_mesh_greedy_inner(chunk, neighbors, Some(cancellation), None)
}

/// Builds a greedy mesh with face-specific atlas tile metadata.
pub fn build_chunk_mesh_greedy_with_materials(
    chunk: &Chunk,
    neighbors: ChunkNeighbors<'_>,
    resolve_tile: impl Fn(Block, MeshFaceDirection) -> Option<u8>,
) -> ChunkMesh {
    build_chunk_mesh_greedy_inner(chunk, neighbors, None, Some(&resolve_tile))
        .expect("non-cancellable greedy meshing cannot be cancelled")
}

/// Cancellable material-aware greedy meshing for worker-pool shutdown.
pub fn build_chunk_mesh_greedy_with_materials_cancellable(
    chunk: &Chunk,
    neighbors: ChunkNeighbors<'_>,
    cancellation: &AtomicBool,
    resolve_tile: impl Fn(Block, MeshFaceDirection) -> Option<u8>,
) -> Option<ChunkMesh> {
    build_chunk_mesh_greedy_inner(chunk, neighbors, Some(cancellation), Some(&resolve_tile))
}

fn build_chunk_mesh_greedy_inner(
    chunk: &Chunk,
    neighbors: ChunkNeighbors<'_>,
    cancellation: Option<&AtomicBool>,
    material_resolver: Option<&dyn Fn(Block, MeshFaceDirection) -> Option<u8>>,
) -> Option<ChunkMesh> {
    let mut mesh = ChunkMesh {
        vertices: Vec::with_capacity(256),
        indices: Vec::with_capacity(384),
    };

    // The largest face plane is 16 × 256 cells. Reuse one scratch mask
    // across all six directions instead of allocating a Vec for every face.
    let mut mask = vec![FaceMaskCell::EMPTY; CHUNK_WIDTH * CHUNK_HEIGHT];

    for face in GREEDY_FACES {
        if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return None;
        }
        let normal_len = axis_size(face.normal_axis);
        let u_len = axis_size(face.u_axis);
        let v_len = axis_size(face.v_axis);
        let mask_len = u_len * v_len;

        for slice in 0..normal_len {
            if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                return None;
            }
            mask[..mask_len].fill(FaceMaskCell::EMPTY);
            for v in 0..v_len {
                for u in 0..u_len {
                    let mut p = [0usize; 3];
                    p[face.normal_axis] = slice;
                    p[face.u_axis] = u;
                    p[face.v_axis] = v;
                    let block = block_at_axes(chunk, p);
                    if block.is_air() {
                        continue;
                    }

                    let neighbor_slice = slice as i32 + face.sign;
                    let neighbor_is_air = if neighbor_slice < 0
                        || neighbor_slice >= normal_len as i32
                    {
                        let adjacent = match (face.normal_axis, face.sign) {
                            (0, -1) => neighbors.west.map(|n| n.get(CHUNK_WIDTH - 1, p[1], p[2])),
                            (0, 1) => neighbors.east.map(|n| n.get(0, p[1], p[2])),
                            (2, -1) => neighbors.north.map(|n| n.get(p[0], p[1], CHUNK_DEPTH - 1)),
                            (2, 1) => neighbors.south.map(|n| n.get(p[0], p[1], 0)),
                            _ => None,
                        };
                        adjacent.flatten().map_or(true, Block::is_air)
                    } else {
                        let mut neighbor = p;
                        neighbor[face.normal_axis] = neighbor_slice as usize;
                        block_at_axes(chunk, neighbor).is_air()
                    };
                    if neighbor_is_air {
                        mask[v * u_len + u] = FaceMaskCell {
                            block,
                            brightness: face_brightness(chunk, p),
                        };
                    }
                }
            }

            let mut v = 0;
            while v < v_len {
                let mut u = 0;
                while u < u_len {
                    let face_cell = mask[v * u_len + u];
                    let block = face_cell.block;
                    if block.is_air() {
                        u += 1;
                        continue;
                    }

                    let mut width = 1;
                    while width < 255
                        && u + width < u_len
                        && mask[v * u_len + u + width] == face_cell
                    {
                        width += 1;
                    }

                    let mut height = 1;
                    'height: while height < 255 && v + height < v_len {
                        for offset in 0..width {
                            if mask[(v + height) * u_len + u + offset] != face_cell {
                                break 'height;
                            }
                        }
                        height += 1;
                    }

                    let plane = if face.sign > 0 { slice + 1 } else { slice };
                    let mut origin = [0u16; 3];
                    origin[face.normal_axis] = plane as u16;
                    origin[face.u_axis] = u as u16;
                    origin[face.v_axis] = v as u16;
                    let mut du = [0u16; 3];
                    du[face.u_axis] = width as u16;
                    let mut dv = [0u16; 3];
                    dv[face.v_axis] = height as u16;
                    let corners = [
                        origin,
                        [origin[0] + du[0], origin[1] + du[1], origin[2] + du[2]],
                        [
                            origin[0] + du[0] + dv[0],
                            origin[1] + du[1] + dv[1],
                            origin[2] + du[2] + dv[2],
                        ],
                        [origin[0] + dv[0], origin[1] + dv[1], origin[2] + dv[2]],
                    ];
                    let fallback_color = block_color(block);
                    let atlas_tile_index = material_resolver
                        .and_then(|resolve| {
                            resolve(block, mesh_face_direction(face.normal_axis, face.sign))
                        })
                        .unwrap_or(NO_ATLAS_TILE);
                    let base = mesh.vertices.len() as u32;
                    for position in corners {
                        // Atlas UVs repeat once per block. Capped greedy extents
                        // keep both block-local coordinates representable in u8.
                        let color = if atlas_tile_index == NO_ATLAS_TILE {
                            fallback_color.map(|channel| {
                                ((u16::from(channel) * u16::from(face_cell.brightness) + 127) / 255)
                                    as u8
                            })
                        } else {
                            [
                                (position[face.u_axis] - origin[face.u_axis]) as u8,
                                (position[face.v_axis] - origin[face.v_axis]) as u8,
                                face_cell.brightness,
                            ]
                        };
                        mesh.vertices.push(PackedMeshVertex {
                            position,
                            color,
                            atlas_tile_index,
                        });
                    }
                    // Each face basis is ordered so U × V points outward.
                    mesh.indices
                        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);

                    for clear_v in 0..height {
                        for clear_u in 0..width {
                            mask[(v + clear_v) * u_len + u + clear_u] = FaceMaskCell::EMPTY;
                        }
                    }
                    u += width;
                }
                v += 1;
            }
        }
    }

    if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return None;
    }
    Some(mesh)
}

fn mesh_face_direction(axis: usize, sign: i32) -> MeshFaceDirection {
    match (axis, sign) {
        (0, 1) => MeshFaceDirection::East,
        (0, -1) => MeshFaceDirection::West,
        (1, 1) => MeshFaceDirection::Top,
        (1, -1) => MeshFaceDirection::Bottom,
        (2, 1) => MeshFaceDirection::South,
        (2, -1) => MeshFaceDirection::North,
        _ => unreachable!("greedy face axes are fixed"),
    }
}

fn block_color(block: Block) -> [u8; 3] {
    match block {
        Block::STONE => [133, 140, 150],
        Block::DIRT => [122, 77, 46],
        Block::GRASS => [64, 158, 71],
        Block::OAK_LOG => [112, 83, 52],
        Block::OAK_LEAVES => [58, 133, 62],
        Block::BEDROCK => [48, 51, 58],
        Block::SAND => [218, 201, 145],
        Block::WATER => [34, 106, 172],
        Block::COAL_ORE => [93, 96, 103],
        Block::IRON_ORE => [177, 124, 93],
        _ => [191, 191, 191],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_world::ChunkPosition;

    #[test]
    fn mesh_queue_clamps_untrusted_capacity_before_allocation() {
        let queue = MeshBuildQueue::new(usize::MAX);
        assert_eq!(queue.capacity(), MAX_MESH_QUEUE_CAPACITY);
        assert_eq!(queue.len(), 0);
    }

    #[test]
    fn mesh_queue_deduplicates_positions_and_obeys_capacity() {
        let mut queue = MeshBuildQueue::new(2);
        let a = ChunkPosition { x: 0, z: 0 };
        let b = ChunkPosition { x: 1, z: 0 };
        let c = ChunkPosition { x: 2, z: 0 };
        assert!(queue.enqueue(a));
        assert!(!queue.enqueue(a));
        assert!(queue.enqueue(b));
        assert!(!queue.enqueue(c));
        assert_eq!(queue.len(), 2);
        assert_eq!(queue.take_budget(1), vec![a]);
        assert!(queue.enqueue(c));
        assert_eq!(queue.take_budget(10), vec![b, c]);
        assert!(queue.is_empty());
    }

    #[test]
    fn mesh_queue_can_remove_pending_work_for_an_evicted_mesh() {
        let mut queue = MeshBuildQueue::new(3);
        let first = ChunkPosition { x: 1, z: 0 };
        let second = ChunkPosition { x: 2, z: 0 };
        assert!(queue.enqueue(first));
        assert!(queue.enqueue(second));
        assert!(queue.remove(first));
        assert!(!queue.remove(first));
        assert_eq!(queue.take_budget(3), vec![second]);
    }

    #[test]
    fn queue_overflow_requests_authoritative_full_rescan() {
        let mut queue = MeshBuildQueue::new(1);
        let first = ChunkPosition { x: 1, z: 0 };
        let overflow = ChunkPosition { x: 2, z: 0 };

        assert!(queue.enqueue(first));
        assert!(!queue.enqueue(overflow));
        assert!(queue.full_rescan_required());

        assert!(queue.begin_full_rescan());
        assert_eq!(queue.len(), 0);
        assert!(!queue.full_rescan_required());
        assert!(queue.enqueue(overflow));
    }

    #[test]
    fn mesh_queue_reuses_output_buffer_and_respects_budget() {
        let mut queue = MeshBuildQueue::new(4);
        let a = ChunkPosition { x: 7, z: -2 };
        let b = ChunkPosition { x: 8, z: -2 };
        assert!(queue.enqueue(a));
        assert!(queue.enqueue(b));

        let mut output = Vec::with_capacity(8);
        output.push(ChunkPosition::default());
        assert_eq!(queue.drain_budget_into(1, &mut output), 1);
        assert_eq!(output, vec![a]);
        assert_eq!(output.capacity(), 8);
        assert_eq!(queue.len(), 1);
    }

    #[test]
    fn edit_impact_queues_changed_chunk_and_loaded_neighbors() {
        let center = ChunkPosition { x: 3, z: -2 };
        let east = ChunkPosition { x: 4, z: -2 };
        let north = ChunkPosition { x: 3, z: -3 };
        let impact = BlockEditImpact {
            changed_chunk: Some(center),
            neighbor_chunks_to_remesh: [Some(east), Some(north)],
        };
        let mut queue = MeshBuildQueue::new(3);
        assert_eq!(queue.enqueue_edit_impact(impact), 3);
        assert_eq!(queue.enqueue_edit_impact(impact), 0);
        assert_eq!(queue.take_budget(3), vec![center, east, north]);
    }

    #[test]
    fn edit_impact_respects_mesh_queue_capacity() {
        let impact = BlockEditImpact {
            changed_chunk: Some(ChunkPosition { x: 0, z: 0 }),
            neighbor_chunks_to_remesh: [
                Some(ChunkPosition { x: 1, z: 0 }),
                Some(ChunkPosition { x: 0, z: 1 }),
            ],
        };
        let mut queue = MeshBuildQueue::new(2);
        assert_eq!(queue.enqueue_edit_impact(impact), 2);
        assert_eq!(queue.len(), 2);
    }

    #[test]
    fn topology_changes_schedule_new_chunk_and_affected_neighbors() {
        let center = ChunkPosition { x: 0, z: 0 };
        let east = ChunkPosition { x: 1, z: 0 };
        let north = ChunkPosition { x: 0, z: -1 };
        let impact = rustoria_world::ChunkTopologyImpact {
            chunk_to_build: Some(center),
            neighbors_to_remesh: [Some(east), None, Some(north), None],
        };
        let mut queue = MeshBuildQueue::new(3);
        assert_eq!(queue.enqueue_topology_impact(impact), 3);
        assert_eq!(queue.enqueue_topology_impact(impact), 0);
        assert_eq!(queue.take_budget(3), vec![center, east, north]);
    }

    #[test]
    fn zero_mesh_budget_does_not_drain_work() {
        let mut queue = MeshBuildQueue::new(4);
        assert!(queue.enqueue(ChunkPosition::default()));
        assert!(queue.take_budget(0).is_empty());
        assert_eq!(queue.len(), 1);
    }

    #[test]
    fn empty_chunk_has_no_mesh_data() {
        let chunk = Chunk::new(ChunkPosition::default());
        let mesh = build_chunk_mesh(&chunk);
        assert!(mesh.is_empty());
        assert_eq!(mesh.vertex_count(), 0);
    }

    #[test]
    fn single_block_emits_six_indexed_faces() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(2, 3, 4, Block::STONE));
        let mesh = build_chunk_mesh(&chunk);
        assert_eq!(mesh.face_count(), 6);
        assert_eq!(mesh.vertex_count(), 24);
        assert_eq!(mesh.index_count(), 36);
        assert_eq!(mesh.vertices[0].position, [2, 3, 5]);
    }

    #[test]
    fn adjacent_blocks_hide_the_shared_face() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(2, 3, 4, Block::STONE));
        assert!(chunk.set(3, 3, 4, Block::DIRT));
        let mesh = build_chunk_mesh(&chunk);
        assert_eq!(mesh.face_count(), 10);
        assert_eq!(mesh.vertex_count(), 40);
        assert_eq!(mesh.index_count(), 60);
    }

    #[test]
    fn solid_two_by_two_layer_emits_only_outer_faces() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..2 {
            for x in 0..2 {
                assert!(chunk.set(x, 0, z, Block::GRASS));
            }
        }
        assert_eq!(build_chunk_mesh(&chunk).face_count(), 16);
    }

    #[test]
    fn greedy_mesher_honors_preexisting_cancellation() {
        let chunk = Chunk::new(ChunkPosition::default());
        let cancelled = AtomicBool::new(true);
        assert!(build_chunk_mesh_greedy_with_neighbors_cancellable(
            &chunk,
            ChunkNeighbors::default(),
            &cancelled,
        )
        .is_none());
    }

    #[test]
    fn uninitialized_and_valid_dark_chunks_have_distinct_preview_brightness() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert_eq!(face_brightness(&chunk, [0, 0, 0]), u8::MAX);
        chunk.lighting_mut().sky_mut().fill(0);
        chunk.lighting_mut().block_mut().fill(0);
        assert!(chunk.lighting_is_valid());
        assert_eq!(face_brightness(&chunk, [0, 0, 0]), 0);
    }

    #[test]
    fn valid_face_light_is_packed_and_splits_greedy_merges() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(4, 80, 6, Block::STONE));
        assert!(chunk.set(5, 80, 6, Block::STONE));
        let before = build_chunk_mesh_greedy_with_materials(
            &chunk,
            ChunkNeighbors::default(),
            |_block, _face| Some(7),
        );
        assert_eq!(before.face_count(), 6);

        let first = rustoria_world::PackedLightArray::index(4, 80, 6).unwrap();
        let second = rustoria_world::PackedLightArray::index(5, 80, 6).unwrap();
        chunk.lighting_mut().sky_mut().set(first, 15);
        chunk.lighting_mut().sky_mut().set(second, 7);
        let after = build_chunk_mesh_greedy_with_materials(
            &chunk,
            ChunkNeighbors::default(),
            |_block, _face| Some(7),
        );

        assert!(after.face_count() > before.face_count());
        assert!(after.vertices.iter().any(|vertex| vertex.color[2] == 255));
        assert!(after.vertices.iter().any(|vertex| vertex.color[2] == 119));
        assert_eq!(PACKED_VERTEX_STRIDE, 10);
    }

    #[test]
    fn greedy_meshing_merges_flat_top_surface() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 2..10 {
            for x in 3..11 {
                assert!(chunk.set(x, 0, z, Block::GRASS));
            }
        }
        let simple = build_chunk_mesh(&chunk);
        let greedy = build_chunk_mesh_greedy(&chunk);
        assert!(greedy.face_count() < simple.face_count());
        assert_eq!(greedy.face_count(), 6);
    }

    #[test]
    fn greedy_mesh_indices_are_in_bounds() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        for y in 0..3 {
            for z in 0..3 {
                for x in 0..3 {
                    assert!(chunk.set(x, y, z, Block::STONE));
                }
            }
        }
        let mesh = build_chunk_mesh_greedy(&chunk);
        assert!(mesh
            .indices
            .iter()
            .all(|index| (*index as usize) < mesh.vertices.len()));
    }

    #[test]
    fn greedy_meshing_does_not_merge_different_block_types() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(1, 1, 1, Block::STONE));
        assert!(chunk.set(2, 1, 1, Block::DIRT));
        let mesh = build_chunk_mesh_greedy(&chunk);
        assert_eq!(mesh.face_count(), 10);
    }

    fn triangle_normal(a: [u16; 3], b: [u16; 3], c: [u16; 3]) -> [i32; 3] {
        let ab = [
            b[0] as i32 - a[0] as i32,
            b[1] as i32 - a[1] as i32,
            b[2] as i32 - a[2] as i32,
        ];
        let ac = [
            c[0] as i32 - a[0] as i32,
            c[1] as i32 - a[1] as i32,
            c[2] as i32 - a[2] as i32,
        ];
        [
            ab[1] * ac[2] - ab[2] * ac[1],
            ab[2] * ac[0] - ab[0] * ac[2],
            ab[0] * ac[1] - ab[1] * ac[0],
        ]
    }

    #[test]
    fn greedy_mesher_hides_faces_shared_with_loaded_horizontal_neighbors() {
        let mut center = Chunk::new(ChunkPosition::default());
        let mut east = Chunk::new(ChunkPosition { x: 1, z: 0 });
        assert!(center.set(CHUNK_WIDTH - 1, 4, 5, Block::STONE));
        assert!(east.set(0, 4, 5, Block::DIRT));

        let isolated = build_chunk_mesh_greedy(&center);
        let joined = build_chunk_mesh_greedy_with_neighbors(
            &center,
            ChunkNeighbors {
                east: Some(&east),
                ..ChunkNeighbors::default()
            },
        );
        assert_eq!(isolated.face_count(), 6);
        assert_eq!(joined.face_count(), 5);
    }

    #[test]
    fn missing_neighbor_keeps_chunk_boundary_face_visible() {
        let mut center = Chunk::new(ChunkPosition::default());
        assert!(center.set(0, 4, 5, Block::STONE));
        let mesh = build_chunk_mesh_greedy_with_neighbors(&center, ChunkNeighbors::default());
        assert_eq!(mesh.face_count(), 6);
    }

    #[test]
    fn greedy_single_block_has_six_outward_faces() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(4, 5, 6, Block::STONE));
        let mesh = build_chunk_mesh_greedy(&chunk);
        assert_eq!(mesh.face_count(), 6);

        let center = [9i32, 11, 13];
        for indices in mesh.indices.chunks_exact(6) {
            let a = mesh.vertices[indices[0] as usize].position;
            let b = mesh.vertices[indices[1] as usize].position;
            let c = mesh.vertices[indices[2] as usize].position;
            let normal = triangle_normal(a, b, c);
            let face_center_twice = [
                a[0] as i32 + b[0] as i32 + c[0] as i32,
                a[1] as i32 + b[1] as i32 + c[1] as i32,
                a[2] as i32 + b[2] as i32 + c[2] as i32,
            ];
            let outward = (0..3)
                .map(|axis| normal[axis] * (face_center_twice[axis] * 2 - center[axis] * 3))
                .sum::<i32>();
            assert!(outward > 0, "greedy face winding must point outward");
        }
    }

    #[test]
    fn greedy_solid_cuboid_collapses_to_six_quads() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        for y in 2..6 {
            for z in 3..9 {
                for x in 4..10 {
                    assert!(chunk.set(x, y, z, Block::STONE));
                }
            }
        }
        let mesh = build_chunk_mesh_greedy(&chunk);
        assert_eq!(mesh.face_count(), 6);
        assert_eq!(mesh.vertex_count(), 24);
        assert_eq!(mesh.index_count(), 36);
    }

    #[test]
    fn greedy_mesh_preserves_the_top_face_at_y_256() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(4, CHUNK_HEIGHT - 1, 5, Block::STONE));
        let mesh = build_chunk_mesh_greedy(&chunk);
        assert!(mesh.vertices.iter().any(|vertex| vertex.position[1] == 256));
    }

    #[test]
    fn material_aware_greedy_mesh_encodes_repeating_block_uvs_without_growing_stride() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(2, 3, 4, Block::STONE));
        let mesh = build_chunk_mesh_greedy_with_materials(
            &chunk,
            ChunkNeighbors::default(),
            |_block, _face| Some(7),
        );
        assert_eq!(mesh.face_count(), 6);
        assert!(mesh
            .vertices
            .iter()
            .all(|vertex| vertex.atlas_tile_index == 7));
        for face in mesh.vertices.chunks_exact(4) {
            assert_eq!(face[0].color, [0, 0, 255]);
            assert_eq!(face[1].color[2], 255);
            assert_eq!(face[2].color[2], 255);
            assert_eq!(face[3].color[2], 255);
        }
        assert_eq!(PACKED_VERTEX_STRIDE, 10);
    }

    #[test]
    fn packed_vertices_represent_the_full_vertical_boundary() {
        let vertex = PackedMeshVertex {
            position: [16, 256, 16],
            color: [255, 255, 255],
            atlas_tile_index: NO_ATLAS_TILE,
        };
        assert_eq!(vertex.position[1], CHUNK_HEIGHT as u16);
        assert_eq!(vertex.atlas_tile_index, NO_ATLAS_TILE);
        assert_eq!(std::mem::size_of::<PackedMeshVertex>(), 10);
    }

    #[test]
    fn mesh_indices_are_in_bounds() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(0, 0, 0, Block::STONE));
        let mesh = build_chunk_mesh(&chunk);
        assert!(mesh
            .indices
            .iter()
            .all(|index| (*index as usize) < mesh.vertices.len()));
    }
}
