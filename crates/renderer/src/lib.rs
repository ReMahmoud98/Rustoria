//! Renderer boundary and memory-conscious CPU voxel meshing.
//!
//! Mesh vertices use byte-sized chunk-local coordinates and RGB channels.
//! Four vertices plus six u32 indices describe each visible quad.

use rustoria_world::{Block, Chunk, CHUNK_DEPTH, CHUNK_HEIGHT, CHUNK_WIDTH};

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

/// Compact GPU-friendly vertex: 3 position bytes + 3 normalized color bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(C)]
pub struct PackedMeshVertex {
    pub position: [u8; 3],
    pub color: [u8; 3],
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
                                x as u8 + corner[0],
                                y as u8 + corner[1],
                                z as u8 + corner[2],
                            ],
                            color,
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

fn block_color(block: Block) -> [u8; 3] {
    match block {
        Block::STONE => [133, 140, 150],
        Block::DIRT => [122, 77, 46],
        Block::GRASS => [64, 158, 71],
        _ => [191, 191, 191],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_world::ChunkPosition;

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
    fn packed_vertices_use_six_bytes() {
        assert_eq!(std::mem::size_of::<PackedMeshVertex>(), 6);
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
