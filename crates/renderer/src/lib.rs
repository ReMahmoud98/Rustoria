//! Renderer boundary and CPU-side voxel mesh generation.
//!
//! GPU upload and Android context ownership remain platform-backend concerns.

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

/// Minimal renderer contract for the first engine prototype.
pub trait Renderer {
    type Error;

    fn resize(&mut self, size: FrameSize) -> Result<(), Self::Error>;
    fn render_frame(&mut self) -> Result<(), Self::Error>;
}

/// Interleaved CPU mesh vertex. Coordinates are chunk-local block units.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
}

/// Triangle-list mesh generated from one chunk's exposed block faces.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChunkMesh {
    pub vertices: Vec<MeshVertex>,
}

impl ChunkMesh {
    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }

    pub fn allocated_bytes(&self) -> usize {
        self.vertices.capacity() * std::mem::size_of::<MeshVertex>()
    }
}

/// Builds only faces adjacent to air or the chunk boundary.
///
/// Neighboring chunk faces at chunk edges are emitted conservatively. A later
/// world-aware mesher can suppress those faces when adjacent chunks are loaded.
pub fn build_chunk_mesh(chunk: &Chunk) -> ChunkMesh {
    const FACES: [([[i32; 3]; 4], [i32; 3]); 6] = [
        ([[[0,0,1],[1,0,1],[1,1,1],[0,1,1]]][0], [0,0,1]),
        ([[[1,0,0],[0,0,0],[0,1,0],[1,1,0]]][0], [0,0,-1]),
        ([[[0,0,0],[0,0,1],[0,1,1],[0,1,0]]][0], [-1,0,0]),
        ([[[1,0,1],[1,0,0],[1,1,0],[1,1,1]]][0], [1,0,0]),
        ([[[0,1,1],[1,1,1],[1,1,0],[0,1,0]]][0], [0,1,0]),
        ([[[0,0,0],[1,0,0],[1,0,1],[0,0,1]]][0], [0,-1,0]),
    ];
    const TRIANGLE: [usize; 6] = [0, 1, 2, 0, 2, 3];

    let mut mesh = ChunkMesh::default();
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
                    let neighbor_is_air = nx < 0 || ny < 0 || nz < 0
                        || nx >= CHUNK_WIDTH as i32
                        || ny >= CHUNK_HEIGHT as i32
                        || nz >= CHUNK_DEPTH as i32
                        || chunk.get(nx as usize, ny as usize, nz as usize)
                            .is_none_or(Block::is_air);
                    if !neighbor_is_air {
                        continue;
                    }
                    for corner_index in TRIANGLE {
                        let corner = corners[corner_index];
                        mesh.vertices.push(MeshVertex {
                            position: [
                                x as f32 + corner[0] as f32,
                                y as f32 + corner[1] as f32,
                                z as f32 + corner[2] as f32,
                            ],
                            color,
                        });
                    }
                }
            }
        }
    }
    mesh
}

fn block_color(block: Block) -> [f32; 3] {
    match block {
        Block::STONE => [0.52, 0.55, 0.59],
        Block::DIRT => [0.48, 0.30, 0.18],
        Block::GRASS => [0.25, 0.62, 0.28],
        _ => [0.75, 0.75, 0.75],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_world::{ChunkPosition};

    #[test]
    fn empty_chunk_has_no_mesh_vertices() {
        let chunk = Chunk::new(ChunkPosition::default());
        assert!(build_chunk_mesh(&chunk).is_empty());
    }

    #[test]
    fn single_block_emits_six_visible_faces() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(2, 3, 4, Block::STONE));
        let mesh = build_chunk_mesh(&chunk);
        assert_eq!(mesh.vertex_count(), 36);
        assert!(mesh.allocated_bytes() >= 36 * std::mem::size_of::<MeshVertex>());
    }

    #[test]
    fn adjacent_blocks_hide_the_shared_face() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        assert!(chunk.set(2, 3, 4, Block::STONE));
        assert!(chunk.set(3, 3, 4, Block::DIRT));
        assert_eq!(build_chunk_mesh(&chunk).vertex_count(), 60);
    }

    #[test]
    fn solid_two_by_two_layer_emits_only_outer_faces() {
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..2 {
            for x in 0..2 {
                assert!(chunk.set(x, 0, z, Block::GRASS));
            }
        }
        // Four blocks have 24 faces; four shared sides are hidden: 16 faces.
        assert_eq!(build_chunk_mesh(&chunk).vertex_count(), 16 * 6);
    }
}
