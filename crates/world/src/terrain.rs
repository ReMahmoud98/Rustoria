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
        let max_x = origin_x
            .checked_add(CHUNK_WIDTH as i32 - 1)
            .ok_or(TerrainGenerationError::ChunkCoordinateOverflow { position })?;
        let max_z = origin_z
            .checked_add(CHUNK_DEPTH as i32 - 1)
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
                    let block = if y == surface {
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


        // Scan a two-block halo so tree canopies are generated identically
        // when their trunks sit just across a chunk boundary.
        for center_z in origin_z.saturating_sub(2)..=max_z.saturating_add(2) {
            if cancellation.is_some_and(GenerationCancellationToken::is_cancelled) {
                return Err(TerrainGenerationError::Cancelled);
            }
            for center_x in origin_x.saturating_sub(2)..=max_x.saturating_add(2) {
                if !is_oak_tree_candidate(self.seed, center_x, center_z) {
                    continue;
                }
                let surface = i32::from(self.height_at(center_x, center_z));
                if surface + 6 >= CHUNK_HEIGHT as i32 {
                    continue;
                }

                for height in 1..=4 {
                    let y = (surface + height) as usize;
                    let x = center_x;
                    let z = center_z;
                    if chunk.get_world(x, y, z).is_some_and(Block::is_air) {
                        chunk.set_world(x, y, z, Block::OAK_LOG);
                    }
                }

                for (height, radius) in [(3_i32, 2_i32), (4, 2), (5, 1)] {
                    let y = (surface + height) as usize;
                    for dz in -radius..=radius {
                        for dx in -radius..=radius {
                            if radius == 2 && dx.abs() == 2 && dz.abs() == 2 {
                                continue;
                            }
                            if dx == 0 && dz == 0 && height <= 4 {
                                continue;
                            }
                            let x = center_x.saturating_add(dx);
                            let z = center_z.saturating_add(dz);
                            if chunk.get_world(x, y, z).is_some_and(Block::is_air) {
                                chunk.set_world(x, y, z, Block::OAK_LEAVES);
                            }
                        }
                    }
                }
            }
        }

        if cancellation.is_some_and(GenerationCancellationToken::is_cancelled) {
            return Err(TerrainGenerationError::Cancelled);
        }
        Ok(chunk)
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

fn is_oak_tree_candidate(seed: u64, world_x: i32, world_z: i32) -> bool {
    let x = u64::from(world_x as u32);
    let z = u64::from(world_z as u32);
    let mixed = seed
        ^ x.wrapping_mul(0xD6E8_FEB8_6659_FD93)
        ^ z.wrapping_mul(0xA5A3_56E4_27F8_862B);
    splitmix64(mixed) % 997 == 0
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
                assert_eq!(chunk.get(x, surface, z), Some(Block::GRASS));
                assert_eq!(chunk.get(x, surface - 1, z), Some(Block::DIRT));
                assert_eq!(chunk.get(x, surface - 2, z), Some(Block::DIRT));
                assert_eq!(chunk.get(x, surface - 3, z), Some(Block::DIRT));
                if surface > 3 {
                    assert_eq!(chunk.get(x, surface - 4, z), Some(Block::STONE));
                }
            }
        }
    }


    #[test]
    fn oak_tree_canopies_are_consistent_across_chunk_boundaries() {
        let generator = TerrainGenerator::new(0x0A11_CE55);
        let center = (15..=15)
            .flat_map(|x| (0..CHUNK_DEPTH as i32).map(move |z| (x, z)))
            .find(|(x, z)| is_oak_tree_candidate(generator.seed, *x, *z))
            .unwrap_or_else(|| {
                (0..2_000)
                    .map(|offset| (15, offset))
                    .find(|(x, z)| is_oak_tree_candidate(generator.seed, *x, *z))
                    .expect("deterministic candidate exists in the search range")
            });
        let surface = usize::from(generator.height_at(center.0, center.1));
        let west = generator
            .generate_chunk(ChunkPosition { x: 0, z: 0 })
            .unwrap();
        let east = generator
            .generate_chunk(ChunkPosition { x: 1, z: 0 })
            .unwrap();

        assert_eq!(
            west.get_world(center.0, surface + 1, center.1),
            Some(Block::OAK_LOG)
        );
        assert_eq!(
            east.get_world(center.0 + 1, surface + 3, center.1),
            Some(Block::OAK_LEAVES)
        );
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
