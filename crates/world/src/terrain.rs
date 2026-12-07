//! Deterministic, dependency-free heightmap terrain generation.

use crate::{
    Block, Chunk, ChunkPosition, GenerationCancellationToken, CHUNK_DEPTH, CHUNK_HEIGHT,
    CHUNK_WIDTH,
};

/// Small integer-noise terrain settings suitable for constrained devices.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerrainConfig {
    pub base_height: u8,
    pub amplitude: u8,
    pub cell_size: u8,
}

impl Default for TerrainConfig {
    fn default() -> Self {
        Self {
            base_height: 24,
            amplitude: 8,
            cell_size: 24,
        }
    }
}

/// Invalid terrain configuration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerrainConfigError {
    CellSizeOutOfRange { cell_size: u8 },
    HeightRangeOutOfBounds { minimum: i16, maximum: i16 },
}

/// Why a chunk could not be generated from its coordinate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerrainGenerationError {
    ChunkCoordinateOverflow { position: ChunkPosition },
    Cancelled,
}

/// Generates reproducible rolling terrain using integer-only value noise.
///
/// This first generator intentionally creates only a surface, dirt layer, and
/// stone below it. Caves, ores, biomes, and structures are later systems.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerrainGenerator {
    seed: u64,
    config: TerrainConfig,
}

impl TerrainGenerator {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            config: TerrainConfig::default(),
        }
    }

    pub fn with_config(seed: u64, config: TerrainConfig) -> Result<Self, TerrainConfigError> {
        if !(2..=64).contains(&config.cell_size) {
            return Err(TerrainConfigError::CellSizeOutOfRange {
                cell_size: config.cell_size,
            });
        }

        let minimum = i16::from(config.base_height) - i16::from(config.amplitude);
        let maximum = i16::from(config.base_height) + i16::from(config.amplitude);
        if minimum < 1 || maximum >= CHUNK_HEIGHT as i16 {
            return Err(TerrainConfigError::HeightRangeOutOfBounds { minimum, maximum });
        }

        Ok(Self { seed, config })
    }

    pub const fn seed(&self) -> u64 {
        self.seed
    }

    pub const fn config(&self) -> TerrainConfig {
        self.config
    }

    /// Returns the deterministic surface height for an absolute world column.
    pub fn height_at(&self, world_x: i32, world_z: i32) -> u8 {
        let cell = i32::from(self.config.cell_size);
        let grid_x = world_x.div_euclid(cell);
        let grid_z = world_z.div_euclid(cell);
        let local_x = world_x.rem_euclid(cell) as u32;
        let local_z = world_z.rem_euclid(cell) as u32;
        let cell = cell as u32;

        let north_west = self.lattice_value(grid_x, grid_z);
        let north_east = self.lattice_value(grid_x + 1, grid_z);
        let south_west = self.lattice_value(grid_x, grid_z + 1);
        let south_east = self.lattice_value(grid_x + 1, grid_z + 1);

        let smooth_x = smooth_weight(local_x, cell);
        let smooth_z = smooth_weight(local_z, cell);
        let north = interpolate(north_west, north_east, smooth_x, cell);
        let south = interpolate(south_west, south_east, smooth_x, cell);
        let noise = interpolate(north, south, smooth_z, cell);

        let offset = i64::from(self.config.amplitude) * i64::from(noise) / 1024;
        (i64::from(self.config.base_height) + offset) as u8
    }

    /// Builds one chunk. The caller decides when and where to insert it.
    pub fn generate_chunk(&self, position: ChunkPosition) -> Result<Chunk, TerrainGenerationError> {
        self.generate_chunk_inner(position, None)
    }

    /// Builds a chunk while cooperatively checking a streaming job's cancel token.
    ///
    /// Cancellation is checked before work, once per Z row, and before returning.
    /// The partially generated chunk is discarded when cancellation is observed.
    pub fn generate_chunk_cancellable(
        &self,
        position: ChunkPosition,
        cancellation: &GenerationCancellationToken,
    ) -> Result<Chunk, TerrainGenerationError> {
        self.generate_chunk_inner(position, Some(cancellation))
    }

    fn generate_chunk_inner(
        &self,
        position: ChunkPosition,
        cancellation: Option<&GenerationCancellationToken>,
    ) -> Result<Chunk, TerrainGenerationError> {
        if cancellation.is_some_and(GenerationCancellationToken::is_cancelled) {
            return Err(TerrainGenerationError::Cancelled);
        }

        let origin_x = position
            .x
            .checked_mul(CHUNK_WIDTH as i32)
            .ok_or(TerrainGenerationError::ChunkCoordinateOverflow { position })?;
        let origin_z = position
            .z
            .checked_mul(CHUNK_DEPTH as i32)
            .ok_or(TerrainGenerationError::ChunkCoordinateOverflow { position })?;

        let mut chunk = Chunk::new(position);
        for local_z in 0..CHUNK_DEPTH {
            if cancellation.is_some_and(GenerationCancellationToken::is_cancelled) {
                return Err(TerrainGenerationError::Cancelled);
            }
            let world_z = origin_z + local_z as i32;
            for local_x in 0..CHUNK_WIDTH {
                let world_x = origin_x + local_x as i32;
                let surface = usize::from(self.height_at(world_x, world_z));

                for y in 0..=surface {
                    let block = if y == 0 {
                        Block::BEDROCK
                    } else if y == surface {
                        Block::GRASS
                    } else if y >= surface.saturating_sub(3) {
                        Block::DIRT
                    } else {
                        Block::STONE
                    };
                    chunk.set(local_x, y, local_z, block);
                }
            }
        }

        self.generate_trees(&mut chunk, position, origin_x, origin_z);

        if cancellation.is_some_and(GenerationCancellationToken::is_cancelled) {
            return Err(TerrainGenerationError::Cancelled);
        }
        Ok(chunk)
    }

    /// Places deterministic trees from absolute world coordinates. Candidate
    /// cells are scanned beyond chunk edges so trunks and canopies are identical
    /// regardless of which neighboring chunk is generated first.
    fn generate_trees(
        &self,
        chunk: &mut Chunk,
        position: ChunkPosition,
        origin_x: i32,
        origin_z: i32,
    ) {
        const TREE_CELL: i32 = 8;
        let min_grid_x = origin_x.saturating_sub(TREE_CELL).div_euclid(TREE_CELL);
        let max_grid_x = origin_x
            .saturating_add(CHUNK_WIDTH as i32)
            .saturating_add(TREE_CELL)
            .div_euclid(TREE_CELL);
        let min_grid_z = origin_z.saturating_sub(TREE_CELL).div_euclid(TREE_CELL);
        let max_grid_z = origin_z
            .saturating_add(CHUNK_DEPTH as i32)
            .saturating_add(TREE_CELL)
            .div_euclid(TREE_CELL);

        for grid_z in min_grid_z..=max_grid_z {
            for grid_x in min_grid_x..=max_grid_x {
                let mixed = self.seed
                    ^ (grid_x as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
                    ^ (grid_z as u64).wrapping_mul(0xA5A3_564E_27F8_862B);
                let hash = splitmix64(mixed);
                if hash % 7 != 0 {
                    continue;
                }

                let Some(tree_x) = grid_x
                    .checked_mul(TREE_CELL)
                    .and_then(|base| base.checked_add(1 + ((hash >> 8) % 6) as i32))
                else {
                    continue;
                };
                let Some(tree_z) = grid_z
                    .checked_mul(TREE_CELL)
                    .and_then(|base| base.checked_add(1 + ((hash >> 16) % 6) as i32))
                else {
                    continue;
                };
                let surface = usize::from(self.height_at(tree_x, tree_z));
                if surface + 6 >= CHUNK_HEIGHT {
                    continue;
                }

                for y in surface + 1..=surface + 4 {
                    set_chunk_world_block(chunk, position, tree_x, y, tree_z, Block::LOG);
                }

                for dy in [3usize, 4, 5] {
                    let radius = if dy == 3 {
                        2
                    } else if dy == 4 {
                        2
                    } else {
                        1
                    };
                    for dz in -(radius as i32)..=radius as i32 {
                        for dx in -(radius as i32)..=radius as i32 {
                            if radius == 2 && dx.abs() == 2 && dz.abs() == 2 {
                                continue;
                            }
                            let Some(x) = tree_x.checked_add(dx) else {
                                continue;
                            };
                            let Some(z) = tree_z.checked_add(dz) else {
                                continue;
                            };
                            let y = surface + dy;
                            if ChunkPosition::from_block(x, z) == position
                                && chunk.get_world(x, y, z).is_some_and(Block::is_air)
                            {
                                set_chunk_world_block(chunk, position, x, y, z, Block::LEAVES);
                            }
                        }
                    }
                }
            }
        }
    }

    fn lattice_value(&self, grid_x: i32, grid_z: i32) -> i32 {
        let x = i64::from(grid_x) as u64;
        let z = i64::from(grid_z) as u64;
        let mixed = self.seed
            ^ x.wrapping_mul(0x9E37_79B1_85EB_CA87)
            ^ z.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        let hashed = splitmix64(mixed);
        ((hashed >> 53) as i32) - 1024
    }
}

fn set_chunk_world_block(
    chunk: &mut Chunk,
    position: ChunkPosition,
    world_x: i32,
    y: usize,
    world_z: i32,
    block: Block,
) {
    if ChunkPosition::from_block(world_x, world_z) != position {
        return;
    }
    let (local_x, local_z) = ChunkPosition::local_block(world_x, world_z);
    chunk.set(local_x, y, local_z, block);
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

/// Integer smoothstep weight in the range 0..=scale.
fn smooth_weight(local: u32, scale: u32) -> u32 {
    let local = u64::from(local);
    let scale = u64::from(scale);
    let squared = local * local / scale;
    (squared * (3 * scale - 2 * local) / scale) as u32
}

fn interpolate(start: i32, end: i32, weight: u32, scale: u32) -> i32 {
    let weight = i64::from(weight);
    let scale = i64::from(scale);
    let start = i64::from(start);
    let end = i64::from(end);
    ((start * (scale - weight) + end * weight) / scale) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_and_position_generate_identical_chunks() {
        let generator = TerrainGenerator::new(0x5255_5354_4F52_4941);
        let position = ChunkPosition { x: -2, z: 3 };
        let first = generator.generate_chunk(position).unwrap();
        let second = generator.generate_chunk(position).unwrap();

        for y in 0..CHUNK_HEIGHT {
            for z in 0..CHUNK_DEPTH {
                for x in 0..CHUNK_WIDTH {
                    assert_eq!(first.get(x, y, z), second.get(x, y, z));
                }
            }
        }
    }

    #[test]
    fn generated_columns_have_grass_dirt_stone_and_air_layers() {
        let generator = TerrainGenerator::new(7);
        let chunk = generator.generate_chunk(ChunkPosition::default()).unwrap();

        for z in 0..CHUNK_DEPTH {
            for x in 0..CHUNK_WIDTH {
                let surface = usize::from(generator.height_at(x as i32, z as i32));
                assert_eq!(chunk.get(x, 0, z), Some(Block::BEDROCK));
                assert_eq!(chunk.get(x, surface, z), Some(Block::GRASS));
                assert_eq!(chunk.get(x, surface - 1, z), Some(Block::DIRT));
                assert_eq!(chunk.get(x, surface - 2, z), Some(Block::DIRT));
                assert_eq!(chunk.get(x, surface - 3, z), Some(Block::DIRT));
                if surface > 3 {
                    assert_eq!(chunk.get(x, surface - 4, z), Some(Block::STONE));
                }
                if surface + 1 < CHUNK_HEIGHT {
                    assert_eq!(chunk.get(x, surface + 1, z), Some(Block::AIR));
                }
            }
        }
    }

    #[test]
    fn generated_tree_features_are_deterministic_and_use_registered_blocks() {
        let generator = TerrainGenerator::new(0x5452_4545_535F_5255);
        let mut found_log = false;
        let mut found_leaves = false;
        for chunk_z in -4..4 {
            for chunk_x in -4..4 {
                let position = ChunkPosition {
                    x: chunk_x,
                    z: chunk_z,
                };
                let first = generator.generate_chunk(position).unwrap();
                let second = generator.generate_chunk(position).unwrap();
                for y in 0..CHUNK_HEIGHT {
                    for z in 0..CHUNK_DEPTH {
                        for x in 0..CHUNK_WIDTH {
                            let block = first.get(x, y, z);
                            assert_eq!(block, second.get(x, y, z));
                            found_log |= block == Some(Block::LOG);
                            found_leaves |= block == Some(Block::LEAVES);
                        }
                    }
                }
            }
        }
        assert!(found_log);
        assert!(found_leaves);
    }

    #[test]
    fn negative_world_coordinates_stay_inside_the_configured_height_range() {
        let generator = TerrainGenerator::new(99);
        for (x, z) in [(-1, -1), (-16, -32), (-17, 15), (0, -24)] {
            let height = generator.height_at(x, z);
            assert!((16..=32).contains(&height));
        }
    }

    #[test]
    fn invalid_cell_size_is_rejected() {
        let config = TerrainConfig {
            cell_size: 0,
            ..TerrainConfig::default()
        };
        assert_eq!(
            TerrainGenerator::with_config(1, config),
            Err(TerrainConfigError::CellSizeOutOfRange { cell_size: 0 })
        );
    }

    #[test]
    fn terrain_height_must_fit_inside_chunk() {
        let config = TerrainConfig {
            base_height: 60,
            amplitude: 8,
            ..TerrainConfig::default()
        };
        assert_eq!(
            TerrainGenerator::with_config(1, config),
            Err(TerrainConfigError::HeightRangeOutOfBounds {
                minimum: 52,
                maximum: 68,
            })
        );
    }

    #[test]
    fn extreme_chunk_coordinates_return_an_error() {
        let generator = TerrainGenerator::new(1);
        let position = ChunkPosition { x: i32::MAX, z: 0 };
        assert!(matches!(
            generator.generate_chunk(position),
            Err(TerrainGenerationError::ChunkCoordinateOverflow {
                position: actual,
            }) if actual == position
        ));
    }

    #[test]
    fn negative_chunk_uses_absolute_world_coordinates() {
        let generator = TerrainGenerator::new(1234);
        let position = ChunkPosition { x: -2, z: -3 };
        let chunk = generator.generate_chunk(position).unwrap();
        let origin_x = position.x * CHUNK_WIDTH as i32;
        let origin_z = position.z * CHUNK_DEPTH as i32;

        for local_z in 0..CHUNK_DEPTH {
            for local_x in 0..CHUNK_WIDTH {
                let world_x = origin_x + local_x as i32;
                let world_z = origin_z + local_z as i32;
                let surface = usize::from(generator.height_at(world_x, world_z));
                assert_eq!(chunk.get(local_x, surface, local_z), Some(Block::GRASS));
            }
        }
    }

    #[test]
    fn cancelled_streaming_job_stops_terrain_generation() {
        let generator = TerrainGenerator::new(55);
        let config = crate::StreamingConfig {
            view_distance_chunks: 2,
            preload_margin_chunks: 0,
            max_loaded_chunks: 128,
            max_generation_jobs: 1,
        };
        let mut manager = crate::ChunkStreamingManager::new(config);
        manager.refresh(ChunkPosition::default());
        let job = manager.take_generation_jobs(1).remove(0);
        let position = job.request.position;

        manager.refresh(ChunkPosition { x: 100, z: 100 });
        assert!(job.is_cancelled());
        assert!(matches!(
            generator.generate_chunk_cancellable(position, &job.cancellation),
            Err(TerrainGenerationError::Cancelled)
        ));
        assert!(manager.finish_cancelled_generation(position));
    }
}
