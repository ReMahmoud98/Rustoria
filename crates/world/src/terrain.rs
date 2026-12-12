//! Deterministic, dependency-free heightmap terrain generation.

use crate::{
    Block, Chunk, ChunkPosition, GenerationCancellationToken, CHUNK_DEPTH, CHUNK_HEIGHT,
    CHUNK_WIDTH,
};

/// Small integer-noise terrain settings suitable for constrained devices.
pub const LEGACY_TERRAIN_ALGORITHM_VERSION: u16 = 1;
pub const PREVIOUS_TERRAIN_ALGORITHM_VERSION: u16 = 2;
pub const THIRD_TERRAIN_ALGORITHM_VERSION: u16 = 3;
pub const FOURTH_TERRAIN_ALGORITHM_VERSION: u16 = 4;
pub const FIFTH_TERRAIN_ALGORITHM_VERSION: u16 = 5;
pub const SIXTH_TERRAIN_ALGORITHM_VERSION: u16 = 6;
pub const SEVENTH_TERRAIN_ALGORITHM_VERSION: u16 = 7;
pub const EIGHTH_TERRAIN_ALGORITHM_VERSION: u16 = 8;
pub const NINTH_TERRAIN_ALGORITHM_VERSION: u16 = 9;
pub const TERRAIN_ALGORITHM_VERSION: u16 = NINTH_TERRAIN_ALGORITHM_VERSION;
/// Fixed water plane for the first deterministic lake/basin pass.
pub const SEA_LEVEL: u8 = 20;

/// Broad deterministic surface biome classification.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerrainBiome {
    Plains,
    Forest,
    Desert,
    Savanna,
    Taiga,
}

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
    UnsupportedAlgorithmVersion { version: u16 },
}

/// Why a chunk could not be generated from its coordinate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerrainGenerationError {
    ChunkCoordinateOverflow { position: ChunkPosition },
    Cancelled,
}

/// Generates reproducible rolling terrain using integer-only value noise.
///
/// Versions 1–3 preserve the historical grass/dirt/stone and oak-tree layout.
/// Version 4 adds deterministic biomes, bedrock, caves, ores, and tree density.
/// Version 5 expands underground chambers into larger, overlapping cave systems.
/// Version 6 adds Savanna/Taiga regions while preserving v1–v5 saves.
/// Version 7 adds spruce/acacia trees and expanded ore deposits.
/// Version 8 adds deterministic water basins and sandy shoreline transitions.\n/// Version 9 adds deterministic underground aquifer pockets without changing v1–v8 saves.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerrainGenerator {
    seed: u64,
    config: TerrainConfig,
    algorithm_version: u16,
}

impl TerrainGenerator {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            config: TerrainConfig::default(),
            algorithm_version: TERRAIN_ALGORITHM_VERSION,
        }
    }

    pub fn with_config(seed: u64, config: TerrainConfig) -> Result<Self, TerrainConfigError> {
        Self::with_config_and_version(seed, config, TERRAIN_ALGORITHM_VERSION)
    }

    /// Creates a generator pinned to a saved terrain algorithm version.
    pub fn with_config_and_version(
        seed: u64,
        config: TerrainConfig,
        algorithm_version: u16,
    ) -> Result<Self, TerrainConfigError> {
        if !(LEGACY_TERRAIN_ALGORITHM_VERSION..=TERRAIN_ALGORITHM_VERSION)
            .contains(&algorithm_version)
        {
            return Err(TerrainConfigError::UnsupportedAlgorithmVersion {
                version: algorithm_version,
            });
        }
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

        Ok(Self {
            seed,
            config,
            algorithm_version,
        })
    }

    pub const fn seed(&self) -> u64 {
        self.seed
    }

    pub const fn config(&self) -> TerrainConfig {
        self.config
    }

    pub const fn algorithm_version(&self) -> u16 {
        self.algorithm_version
    }

    /// Returns a large-scale biome chosen from absolute coordinates and the world seed.
    /// Each biome cell is 96x96 blocks, independent of chunk load order.
    pub fn biome_at(&self, world_x: i32, world_z: i32) -> TerrainBiome {
        if self.algorithm_version < FOURTH_TERRAIN_ALGORITHM_VERSION {
            return TerrainBiome::Plains;
        }
        if self.algorithm_version >= SIXTH_TERRAIN_ALGORITHM_VERSION {
            return biome_from_hash_v6(self.biome_hash_at_v5(world_x, world_z));
        }
        if self.algorithm_version >= FIFTH_TERRAIN_ALGORITHM_VERSION {
            return self.biome_at_v5(world_x, world_z);
        }
        let cell_x = world_x.div_euclid(96);
        let cell_z = world_z.div_euclid(96);
        let hash = biome_cell_hash(self.seed, i64::from(cell_x), i64::from(cell_z));
        biome_from_hash(hash)
    }

    /// Uses jittered biome-cell centers to avoid the square, abrupt boundaries
    /// retained by terrain v4. The nearest center owns each column.
    fn biome_at_v5(&self, world_x: i32, world_z: i32) -> TerrainBiome {
        biome_from_hash(self.biome_hash_at_v5(world_x, world_z))
    }

    fn biome_hash_at_v5(&self, world_x: i32, world_z: i32) -> u64 {
        const BIOME_CELL: i64 = 96;
        let base_x = i64::from(world_x).div_euclid(BIOME_CELL);
        let base_z = i64::from(world_z).div_euclid(BIOME_CELL);
        let mut nearest: Option<(i64, i64, i64, u64)> = None;
        for cell_z in base_z - 1..=base_z + 1 {
            for cell_x in base_x - 1..=base_x + 1 {
                let hash = biome_cell_hash(self.seed, cell_x, cell_z);
                let center_x = cell_x * BIOME_CELL + 16 + ((hash >> 8) % 64) as i64;
                let center_z = cell_z * BIOME_CELL + 16 + ((hash >> 16) % 64) as i64;
                let dx = i64::from(world_x) - center_x;
                let dz = i64::from(world_z) - center_z;
                let distance = dx * dx + dz * dz;
                let candidate = (distance, cell_z, cell_x, hash);
                if match nearest {
                    None => true,
                    Some(current) => candidate < current,
                } {
                    nearest = Some(candidate);
                }
            }
        }
        nearest.expect("the 3x3 biome neighborhood is non-empty").3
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

        let modern_generation = self.algorithm_version >= FOURTH_TERRAIN_ALGORITHM_VERSION;
        let mut chunk = Chunk::new(position);
        for local_z in 0..CHUNK_DEPTH {
            if cancellation.is_some_and(GenerationCancellationToken::is_cancelled) {
                return Err(TerrainGenerationError::Cancelled);
            }
            let world_z = origin_z + local_z as i32;
            for local_x in 0..CHUNK_WIDTH {
                let world_x = origin_x + local_x as i32;
                let surface = usize::from(self.height_at(world_x, world_z));
                if modern_generation {
                    let biome = self.biome_at(world_x, world_z);
                    let coastal_sand = self.algorithm_version >= EIGHTH_TERRAIN_ALGORITHM_VERSION
                        && surface <= usize::from(SEA_LEVEL) + 2;
                    let surface_block = if biome == TerrainBiome::Desert || coastal_sand {
                        Block::SAND
                    } else {
                        Block::GRASS
                    };
                    for y in 0..=surface {
                        let block = if y == 0 {
                            Block::BEDROCK
                        } else if y == surface {
                            surface_block
                        } else if y >= surface.saturating_sub(3) {
                            if biome == TerrainBiome::Desert || coastal_sand {
                                Block::SAND
                            } else {
                                Block::DIRT
                            }
                        } else {
                            let is_cave =
                                if self.algorithm_version >= FIFTH_TERRAIN_ALGORITHM_VERSION {
                                    self.is_cave_network(world_x, y, world_z, surface)
                                } else {
                                    self.is_cave(world_x, y, world_z, surface)
                                };
                            if is_cave {
                                if self.algorithm_version >= NINTH_TERRAIN_ALGORITHM_VERSION
                                    && self
                                        .aquifer_water_level(world_x, world_z)
                                        .is_some_and(|water_level| y <= water_level)
                                {
                                    Block::WATER
                                } else {
                                    Block::AIR
                                }
                            } else {
                                let ore = if self.algorithm_version
                                    >= SEVENTH_TERRAIN_ALGORITHM_VERSION
                                {
                                    self.ore_at_v7(world_x, y, world_z)
                                } else if self.algorithm_version >= FIFTH_TERRAIN_ALGORITHM_VERSION
                                {
                                    self.ore_at_v5(world_x, y, world_z)
                                } else {
                                    self.ore_at(world_x, y, world_z)
                                };
                                ore.unwrap_or(Block::STONE)
                            }
                        };
                        chunk.set(local_x, y, local_z, block);
                    }
                    if self.algorithm_version >= EIGHTH_TERRAIN_ALGORITHM_VERSION
                        && surface < usize::from(SEA_LEVEL)
                    {
                        for water_y in surface + 1..=usize::from(SEA_LEVEL) {
                            chunk.set(local_x, water_y, local_z, Block::WATER);
                        }
                    }
                } else {
                    // Preserve the exact historical surface layout for worlds
                    // whose metadata pins terrain algorithms 1, 2, or 3.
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
        }

        if modern_generation {
            self.generate_modern_trees(&mut chunk, position, origin_x, origin_z, cancellation)?;
        } else {
            // Scan a two-block halo so historical tree canopies are generated
            // identically when their trunks sit just across a chunk boundary.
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
                        if chunk
                            .get_world(center_x, y, center_z)
                            .is_some_and(Block::is_air)
                        {
                            chunk.set_world(center_x, y, center_z, Block::OAK_LOG);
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
        }

        if cancellation.is_some_and(GenerationCancellationToken::is_cancelled) {
            return Err(TerrainGenerationError::Cancelled);
        }
        Ok(chunk)
    }

    /// Carves deterministic underground chambers while preserving the surface
    /// and the three supporting dirt/sand layers.
    fn is_cave(&self, world_x: i32, y: usize, world_z: i32, surface: usize) -> bool {
        if y < 5 || y.saturating_add(4) >= surface {
            return false;
        }
        let cell_x = world_x.div_euclid(8);
        let cell_y = (y as i32).div_euclid(6);
        let cell_z = world_z.div_euclid(8);
        let hash = splitmix64(
            self.seed
                ^ (cell_x as u64).wrapping_mul(0x9E37_79B1_85EB_CA87)
                ^ (cell_y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
                ^ (cell_z as u64).wrapping_mul(0x1656_67B1_9E37_79F9),
        );
        if hash % 5 != 0 {
            return false;
        }
        let center_x = cell_x * 8 + 2 + ((hash >> 8) % 4) as i32;
        let center_y = cell_y * 6 + 1 + ((hash >> 16) % 4) as i32;
        let center_z = cell_z * 8 + 2 + ((hash >> 24) % 4) as i32;
        let dx = i64::from(world_x) - i64::from(center_x);
        let dy = y as i64 - i64::from(center_y);
        let dz = i64::from(world_z) - i64::from(center_z);
        let radius = 2 + ((hash >> 32) % 2) as i64;
        dx * dx + dy * dy + dz * dz <= radius * radius
    }

    /// Carves broad, overlapping cave chambers for terrain algorithm v5.
    ///
    /// Chamber centers are derived from absolute 8x6x8 cells, so the result is
    /// stable across chunk boundaries and generation order. The horizontal
    /// weighting produces room-like passages rather than isolated tiny pits.
    fn is_cave_network(&self, world_x: i32, y: usize, world_z: i32, surface: usize) -> bool {
        if y < 5 || y.saturating_add(4) >= surface {
            return false;
        }
        let cell_x = world_x.div_euclid(8);
        let cell_y = (y as i32).div_euclid(6);
        let cell_z = world_z.div_euclid(8);
        let hash = splitmix64(
            self.seed
                ^ (cell_x as u64).wrapping_mul(0x9E37_79B1_85EB_CA87)
                ^ (cell_y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
                ^ (cell_z as u64).wrapping_mul(0x1656_67B1_9E37_79F9)
                ^ 0xCA7E_5EED_2026_0005,
        );
        if hash % 3 != 0 {
            return false;
        }
        let center_x = cell_x * 8 + 1 + ((hash >> 8) % 6) as i32;
        let center_y = cell_y * 6 + 1 + ((hash >> 16) % 4) as i32;
        let center_z = cell_z * 8 + 1 + ((hash >> 24) % 6) as i32;
        let dx = i64::from(world_x) - i64::from(center_x);
        let dy = y as i64 - i64::from(center_y);
        let dz = i64::from(world_z) - i64::from(center_z);
        let radius = 3 + ((hash >> 32) % 3) as i64;
        // A slightly flattened vertical profile creates walkable chambers.
        dx * dx + 2 * dy * dy + dz * dz <= radius * radius
    }

    /// Returns the waterline for a deterministic 16x16 underground aquifer cell.
    /// The decision uses absolute horizontal coordinates, so adjacent chunks agree.
    fn aquifer_water_level(&self, world_x: i32, world_z: i32) -> Option<usize> {
        let cell_x = world_x.div_euclid(16);
        let cell_z = world_z.div_euclid(16);
        let hash = splitmix64(
            self.seed
                ^ (cell_x as u64).wrapping_mul(0x9E37_79B1_85EB_CA87)
                ^ (cell_z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
                ^ 0xA91F_2026_0009_0010,
        );
        if hash % 17 != 0 {
            return None;
        }
        Some(6 + ((hash >> 32) % 13) as usize)
    }

    /// Places sparse, deterministic ore clusters in 4x4x4 world cells.
    fn ore_at(&self, world_x: i32, y: usize, world_z: i32) -> Option<Block> {
        let cell_x = world_x.div_euclid(4);
        let cell_y = (y as i32).div_euclid(4);
        let cell_z = world_z.div_euclid(4);
        let hash = splitmix64(
            self.seed
                ^ (cell_x as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
                ^ (cell_y as u64).wrapping_mul(0xA5A3_564E_27F8_862B)
                ^ (cell_z as u64).wrapping_mul(0x94D0_49BB_1331_11EB),
        );
        if hash % 17 != 0 {
            return None;
        }
        let center_x = i64::from(cell_x) * 4 + 1 + ((hash >> 8) % 2) as i64;
        let center_y = i64::from(cell_y) * 4 + 1 + ((hash >> 16) % 2) as i64;
        let center_z = i64::from(cell_z) * 4 + 1 + ((hash >> 24) % 2) as i64;
        let dx = i64::from(world_x) - center_x;
        let dy = y as i64 - center_y;
        let dz = i64::from(world_z) - center_z;
        if dx * dx + dy * dy + dz * dz > 1 {
            return None;
        }
        Some(if y < 14 {
            Block::IRON_ORE
        } else {
            Block::COAL_ORE
        })
    }

    /// Places broader v5 ore veins from absolute 6x5x6 cells.
    ///
    /// The cell hash determines a single vein center and shape, keeping deposits
    /// stable when adjacent chunks are generated in a different order.
    fn ore_at_v5(&self, world_x: i32, y: usize, world_z: i32) -> Option<Block> {
        let cell_x = world_x.div_euclid(6);
        let cell_y = (y as i32).div_euclid(5);
        let cell_z = world_z.div_euclid(6);
        let hash = splitmix64(
            self.seed
                ^ (cell_x as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
                ^ (cell_y as u64).wrapping_mul(0xA5A3_564E_27F8_862B)
                ^ (cell_z as u64).wrapping_mul(0x94D0_49BB_1331_11EB)
                ^ 0x000E_A5EE_2026_0005,
        );
        if hash % 13 != 0 {
            return None;
        }
        let center_x = i64::from(cell_x) * 6 + ((hash >> 8) % 6) as i64;
        let center_y = i64::from(cell_y) * 5 + ((hash >> 16) % 5) as i64;
        let center_z = i64::from(cell_z) * 6 + ((hash >> 24) % 6) as i64;
        let dx = i64::from(world_x) - center_x;
        let dy = y as i64 - center_y;
        let dz = i64::from(world_z) - center_z;
        let horizontal = if hash & (1 << 40) == 0 {
            dx * dx + dz * dz
        } else {
            2 * dx * dx + dz * dz
        };
        if horizontal + 2 * dy * dy > 5 {
            return None;
        }
        Some(if y < 20 {
            Block::IRON_ORE
        } else {
            Block::COAL_ORE
        })
    }

    /// Adds copper and gold deposits for terrain algorithm v7, retaining the
    /// v5 coal/iron distribution as a deterministic fallback.
    fn ore_at_v7(&self, world_x: i32, y: usize, world_z: i32) -> Option<Block> {
        if (6..=16).contains(&y) {
            let cell_x = world_x.div_euclid(7);
            let cell_y = (y as i32).div_euclid(4);
            let cell_z = world_z.div_euclid(7);
            let hash = splitmix64(
                self.seed
                    ^ (cell_x as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
                    ^ (cell_y as u64).wrapping_mul(0xA5A3_564E_27F8_862B)
                    ^ (cell_z as u64).wrapping_mul(0x94D0_49BB_1331_11EB)
                    ^ 0x601D_2026_0007,
            );
            if hash % 31 == 0 {
                let center_x = i64::from(cell_x) * 7 + 1 + ((hash >> 8) % 5) as i64;
                let center_y = i64::from(cell_y) * 4 + 1 + ((hash >> 16) % 2) as i64;
                let center_z = i64::from(cell_z) * 7 + 1 + ((hash >> 24) % 5) as i64;
                let dx = i64::from(world_x) - center_x;
                let dy = y as i64 - center_y;
                let dz = i64::from(world_z) - center_z;
                if dx * dx + dy * dy + dz * dz <= 2 {
                    return Some(Block::GOLD_ORE);
                }
            }
        }
        if (10..=34).contains(&y) {
            let cell_x = world_x.div_euclid(8);
            let cell_y = (y as i32).div_euclid(5);
            let cell_z = world_z.div_euclid(8);
            let hash = splitmix64(
                self.seed
                    ^ (cell_x as u64).wrapping_mul(0x9E37_79B1_85EB_CA87)
                    ^ (cell_y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
                    ^ (cell_z as u64).wrapping_mul(0x1656_67B1_9E37_79F9)
                    ^ 0xC099_E220_2600_0007,
            );
            if hash % 19 == 0 {
                let center_x = i64::from(cell_x) * 8 + 2 + ((hash >> 8) % 4) as i64;
                let center_y = i64::from(cell_y) * 5 + 1 + ((hash >> 16) % 3) as i64;
                let center_z = i64::from(cell_z) * 8 + 2 + ((hash >> 24) % 4) as i64;
                let dx = i64::from(world_x) - center_x;
                let dy = y as i64 - center_y;
                let dz = i64::from(world_z) - center_z;
                if dx * dx + dy * dy + dz * dz <= 4 {
                    return Some(Block::COPPER_ORE);
                }
            }
        }
        self.ore_at_v5(world_x, y, world_z)
    }

    /// Places deterministic tree structures for the current modern algorithm.
    /// Absolute-coordinate candidate cells make neighboring chunks independent
    /// of generation order. Cancellation is checked once per candidate row.
    fn generate_modern_trees(
        &self,
        chunk: &mut Chunk,
        position: ChunkPosition,
        origin_x: i32,
        origin_z: i32,
        cancellation: Option<&GenerationCancellationToken>,
    ) -> Result<(), TerrainGenerationError> {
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
            if cancellation.is_some_and(GenerationCancellationToken::is_cancelled) {
                return Err(TerrainGenerationError::Cancelled);
            }
            for grid_x in min_grid_x..=max_grid_x {
                let mixed = self.seed
                    ^ (grid_x as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
                    ^ (grid_z as u64).wrapping_mul(0xA5A3_564E_27F8_862B);
                let hash = splitmix64(mixed);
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
                let tree_biome = self.biome_at(tree_x, tree_z);
                let tree_chance = match tree_biome {
                    TerrainBiome::Desert => continue,
                    TerrainBiome::Taiga => 5,
                    TerrainBiome::Forest => 3,
                    TerrainBiome::Plains => 11,
                    TerrainBiome::Savanna => 23,
                };
                if hash % tree_chance != 0 {
                    continue;
                }
                let surface = usize::from(self.height_at(tree_x, tree_z));
                if self.algorithm_version >= EIGHTH_TERRAIN_ALGORITHM_VERSION
                    && surface <= usize::from(SEA_LEVEL) + 2
                {
                    continue;
                }
                let (log_block, leaves_block) =
                    tree_blocks_for_biome(tree_biome, self.algorithm_version);
                let tree_height = if self.algorithm_version >= SEVENTH_TERRAIN_ALGORITHM_VERSION {
                    match tree_biome {
                        TerrainBiome::Taiga => 6 + ((hash >> 40) % 3) as usize,
                        TerrainBiome::Savanna => 5 + ((hash >> 40) % 2) as usize,
                        _ => modern_tree_height(hash, self.algorithm_version),
                    }
                } else {
                    modern_tree_height(hash, self.algorithm_version)
                };
                let exceeds_tree_limit =
                    if self.algorithm_version >= FIFTH_TERRAIN_ALGORITHM_VERSION {
                        surface + tree_height + 1 >= CHUNK_HEIGHT
                    } else {
                        surface + 6 >= CHUNK_HEIGHT
                    };
                if exceeds_tree_limit {
                    continue;
                }

                for y in surface + 1..=surface + tree_height {
                    set_chunk_world_block(chunk, position, tree_x, y, tree_z, log_block);
                }

                let canopy_layers: &[(usize, i32)] = match tree_biome {
                    TerrainBiome::Taiga
                        if self.algorithm_version >= SEVENTH_TERRAIN_ALGORITHM_VERSION =>
                    {
                        &[
                            (tree_height - 3, 1),
                            (tree_height - 2, 2),
                            (tree_height - 1, 2),
                            (tree_height, 1),
                            (tree_height + 1, 0),
                        ]
                    }
                    TerrainBiome::Savanna
                        if self.algorithm_version >= SEVENTH_TERRAIN_ALGORITHM_VERSION =>
                    {
                        &[(tree_height - 1, 2), (tree_height, 3), (tree_height + 1, 2)]
                    }
                    _ => &[(tree_height - 1, 2), (tree_height, 2), (tree_height + 1, 1)],
                };

                if tree_biome == TerrainBiome::Savanna
                    && self.algorithm_version >= SEVENTH_TERRAIN_ALGORITHM_VERSION
                {
                    let side = if hash & 1 == 0 { 1 } else { -1 };
                    for (dx, dy) in [(side, tree_height - 1), (side * 2, tree_height)] {
                        let Some(x) = tree_x.checked_add(dx) else {
                            continue;
                        };
                        set_chunk_world_block(chunk, position, x, surface + dy, tree_z, log_block);
                    }
                }

                for &(dy, radius) in canopy_layers {
                    let y = surface + dy;
                    for dz in -radius..=radius {
                        for dx in -radius..=radius {
                            if radius == 2 && dx.abs() == 2 && dz.abs() == 2 {
                                continue;
                            }
                            if dx == 0 && dz == 0 && dy <= tree_height {
                                continue;
                            }
                            let Some(x) = tree_x.checked_add(dx) else {
                                continue;
                            };
                            let Some(z) = tree_z.checked_add(dz) else {
                                continue;
                            };
                            if ChunkPosition::from_block(x, z) == position
                                && chunk.get_world(x, y, z).is_some_and(Block::is_air)
                            {
                                set_chunk_world_block(chunk, position, x, y, z, leaves_block);
                            }
                        }
                    }
                }
            }
        }
        Ok(())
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

fn biome_cell_hash(seed: u64, cell_x: i64, cell_z: i64) -> u64 {
    splitmix64(
        seed ^ (cell_x as u64).wrapping_mul(0x9E37_79B1_85EB_CA87)
            ^ (cell_z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F),
    )
}

fn biome_from_hash(hash: u64) -> TerrainBiome {
    match hash % 10 {
        0..=1 => TerrainBiome::Desert,
        2..=5 => TerrainBiome::Forest,
        _ => TerrainBiome::Plains,
    }
}

fn biome_from_hash_v6(hash: u64) -> TerrainBiome {
    match hash % 20 {
        0..=2 => TerrainBiome::Desert,
        3..=8 => TerrainBiome::Forest,
        9..=14 => TerrainBiome::Plains,
        15..=17 => TerrainBiome::Savanna,
        _ => TerrainBiome::Taiga,
    }
}

fn tree_blocks_for_biome(biome: TerrainBiome, algorithm_version: u16) -> (Block, Block) {
    if algorithm_version < SEVENTH_TERRAIN_ALGORITHM_VERSION {
        return (Block::OAK_LOG, Block::OAK_LEAVES);
    }
    match biome {
        TerrainBiome::Taiga => (Block::SPRUCE_LOG, Block::SPRUCE_LEAVES),
        TerrainBiome::Savanna => (Block::ACACIA_LOG, Block::ACACIA_LEAVES),
        TerrainBiome::Plains | TerrainBiome::Forest | TerrainBiome::Desert => {
            (Block::OAK_LOG, Block::OAK_LEAVES)
        }
    }
}

fn modern_tree_height(hash: u64, algorithm_version: u16) -> usize {
    if algorithm_version >= FIFTH_TERRAIN_ALGORITHM_VERSION {
        4 + ((hash >> 32) % 3) as usize
    } else {
        4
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
    let local_x = world_x.rem_euclid(CHUNK_WIDTH as i32) as usize;
    let local_z = world_z.rem_euclid(CHUNK_DEPTH as i32) as usize;
    let _ = chunk.set(local_x, y, local_z, block);
}

fn is_oak_tree_candidate(seed: u64, world_x: i32, world_z: i32) -> bool {
    let x = u64::from(world_x as u32);
    let z = u64::from(world_z as u32);
    let mixed =
        seed ^ x.wrapping_mul(0xD6E8_FEB8_6659_FD93) ^ z.wrapping_mul(0xA5A3_56E4_27F8_862B);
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
        let generator = TerrainGenerator::with_config_and_version(
            7,
            TerrainConfig {
                base_height: 64,
                amplitude: 16,
                cell_size: 24,
            },
            THIRD_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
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
        let (seed, center) = (0..10_000_u64)
            .find_map(|seed| {
                (0..CHUNK_DEPTH as i32)
                    .map(|z| (15, z))
                    .find(|(x, z)| is_oak_tree_candidate(seed, *x, *z))
                    .map(|center| (seed, center))
            })
            .unwrap();
        let generator = TerrainGenerator::with_config_and_version(
            seed,
            TerrainConfig {
                base_height: 64,
                amplitude: 16,
                cell_size: 24,
            },
            THIRD_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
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
    fn modern_tree_height_varies_only_from_terrain_v5_onward() {
        for hash in 0..32_u64 {
            assert_eq!(
                modern_tree_height(hash, FOURTH_TERRAIN_ALGORITHM_VERSION),
                4
            );
        }
        let heights: std::collections::BTreeSet<_> = (0..32_u64)
            .map(|hash| modern_tree_height(hash << 32, TERRAIN_ALGORITHM_VERSION))
            .collect();
        assert_eq!(heights, [4, 5, 6].into_iter().collect());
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
    fn terrain_v5_biome_regions_are_stable_across_positive_and_negative_coordinates() {
        let v5 = TerrainGenerator::with_config_and_version(
            0x5255_5354_4F52_4941,
            TerrainConfig::default(),
            FIFTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        let v5_repeat = TerrainGenerator::with_config_and_version(
            0x5255_5354_4F52_4941,
            TerrainConfig::default(),
            FIFTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        let v4 = TerrainGenerator::with_config_and_version(
            0x5255_5354_4F52_4941,
            TerrainConfig::default(),
            FOURTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        for (x, z) in [
            (-193, -97),
            (-96, -1),
            (-1, 0),
            (0, 95),
            (96, 97),
            (191, 193),
        ] {
            assert_eq!(v5.biome_at(x, z), v5_repeat.biome_at(x, z));
            assert_eq!(
                v4.biome_at(x, z),
                biome_from_hash(biome_cell_hash(
                    v4.seed,
                    i64::from(x.div_euclid(96)),
                    i64::from(z.div_euclid(96)),
                ))
            );
        }
    }

    #[test]
    fn current_algorithm_places_bedrock_and_uses_stable_biomes() {
        let generator = TerrainGenerator::new(0x5255_5354);
        assert_eq!(generator.algorithm_version(), TERRAIN_ALGORITHM_VERSION);
        assert_eq!(generator.biome_at(-97, 193), generator.biome_at(-97, 193));
        let chunk = generator.generate_chunk(ChunkPosition::default()).unwrap();
        for z in 0..CHUNK_DEPTH {
            for x in 0..CHUNK_WIDTH {
                assert_eq!(chunk.get(x, 0, z), Some(Block::BEDROCK));
            }
        }
    }

    #[test]
    fn terrain_v9_adds_deterministic_aquifers_without_changing_v8_caves() {
        let seed = 0x5255_5354_4F52_4941;
        let current = TerrainGenerator::new(seed);
        let repeated = TerrainGenerator::new(seed);
        let previous = TerrainGenerator::with_config_and_version(
            seed,
            TerrainConfig::default(),
            EIGHTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        let mut candidate = None;
        'search: for chunk_z in -4..=4 {
            for chunk_x in -4..=4 {
                let position = ChunkPosition {
                    x: chunk_x,
                    z: chunk_z,
                };
                for local_z in 0..CHUNK_DEPTH {
                    for local_x in 0..CHUNK_WIDTH {
                        let world_x = chunk_x * CHUNK_WIDTH as i32 + local_x as i32;
                        let world_z = chunk_z * CHUNK_DEPTH as i32 + local_z as i32;
                        let surface = usize::from(current.height_at(world_x, world_z));
                        for y in 6_usize..=18 {
                            if y.saturating_add(4) >= surface
                                || !current.is_cave_network(world_x, y, world_z, surface)
                                || !current
                                    .aquifer_water_level(world_x, world_z)
                                    .is_some_and(|waterline| y <= waterline)
                            {
                                continue;
                            }
                            candidate = Some((position, world_x, y, world_z));
                            break 'search;
                        }
                    }
                }
            }
        }
        let (position, world_x, y, world_z) =
            candidate.expect("the fixed seed contains an underground aquifer cave");
        assert_eq!(
            current.aquifer_water_level(world_x, world_z),
            repeated.aquifer_water_level(world_x, world_z)
        );
        let current_chunk = current.generate_chunk(position).unwrap();
        let previous_chunk = previous.generate_chunk(position).unwrap();
        assert_eq!(
            current_chunk.get_world(world_x, y, world_z),
            Some(Block::WATER)
        );
        assert_eq!(
            previous_chunk.get_world(world_x, y, world_z),
            Some(Block::AIR)
        );
    }

    #[test]
    fn terrain_v5_cave_networks_are_seeded_and_distinct_from_v4() {
        let legacy_modern = TerrainGenerator::with_config_and_version(
            0x5255_5354_4F52_4941,
            TerrainConfig::default(),
            FOURTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        let current = TerrainGenerator::new(0x5255_5354_4F52_4941);
        let position = ChunkPosition { x: -1, z: 2 };
        let first = current.generate_chunk(position).unwrap();
        let second = current.generate_chunk(position).unwrap();
        let previous = legacy_modern.generate_chunk(position).unwrap();

        let mut current_cave_air = 0usize;
        let mut previous_cave_air = 0usize;
        for z in 0..CHUNK_DEPTH {
            for x in 0..CHUNK_WIDTH {
                let world_x = position.x * CHUNK_WIDTH as i32 + x as i32;
                let world_z = position.z * CHUNK_DEPTH as i32 + z as i32;
                let surface = usize::from(current.height_at(world_x, world_z));
                for y in 5..surface.saturating_sub(4) {
                    if first.get(x, y, z) == Some(Block::AIR) {
                        current_cave_air += 1;
                    }
                    if previous.get(x, y, z) == Some(Block::AIR) {
                        previous_cave_air += 1;
                    }
                }
            }
        }

        assert!(current_cave_air > 0);
        assert!(current_cave_air > previous_cave_air);
        for y in 0..CHUNK_HEIGHT {
            for z in 0..CHUNK_DEPTH {
                for x in 0..CHUNK_WIDTH {
                    assert_eq!(first.get(x, y, z), second.get(x, y, z));
                }
            }
        }
    }

    #[test]
    fn unsupported_terrain_algorithm_versions_are_rejected() {
        assert_eq!(
            TerrainGenerator::with_config_and_version(1, TerrainConfig::default(), 99),
            Err(TerrainConfigError::UnsupportedAlgorithmVersion { version: 99 })
        );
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
            base_height: 250,
            amplitude: 8,
            ..TerrainConfig::default()
        };
        assert_eq!(
            TerrainGenerator::with_config(1, config),
            Err(TerrainConfigError::HeightRangeOutOfBounds {
                minimum: 242,
                maximum: 258,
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
        let generator = TerrainGenerator::with_config_and_version(
            1234,
            TerrainConfig {
                base_height: 64,
                amplitude: 16,
                cell_size: 24,
            },
            THIRD_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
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
    fn v7_tree_species_are_biome_specific_and_v6_keeps_oak_trees() {
        assert_eq!(
            tree_blocks_for_biome(TerrainBiome::Taiga, SEVENTH_TERRAIN_ALGORITHM_VERSION),
            (Block::SPRUCE_LOG, Block::SPRUCE_LEAVES)
        );
        assert_eq!(
            tree_blocks_for_biome(TerrainBiome::Savanna, SEVENTH_TERRAIN_ALGORITHM_VERSION),
            (Block::ACACIA_LOG, Block::ACACIA_LEAVES)
        );
        assert_eq!(
            tree_blocks_for_biome(TerrainBiome::Forest, SEVENTH_TERRAIN_ALGORITHM_VERSION),
            (Block::OAK_LOG, Block::OAK_LEAVES)
        );
        assert_eq!(
            tree_blocks_for_biome(TerrainBiome::Plains, SEVENTH_TERRAIN_ALGORITHM_VERSION),
            (Block::OAK_LOG, Block::OAK_LEAVES)
        );
        assert_eq!(
            tree_blocks_for_biome(TerrainBiome::Taiga, SIXTH_TERRAIN_ALGORITHM_VERSION),
            (Block::OAK_LOG, Block::OAK_LEAVES)
        );
        assert_eq!(
            tree_blocks_for_biome(TerrainBiome::Savanna, SIXTH_TERRAIN_ALGORITHM_VERSION),
            (Block::OAK_LOG, Block::OAK_LEAVES)
        );
    }

    #[test]
    fn terrain_v7_places_spruce_and_acacia_trunks_in_their_biomes() {
        let find_tree = |target: TerrainBiome| {
            for seed in 0..2_000_u64 {
                let generator = TerrainGenerator::with_config_and_version(
                    seed,
                    TerrainConfig::default(),
                    SEVENTH_TERRAIN_ALGORITHM_VERSION,
                )
                .unwrap();
                for grid_z in -2_i32..=2 {
                    for grid_x in -2_i32..=2 {
                        let hash = splitmix64(
                            seed ^ (grid_x as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
                                ^ (grid_z as u64).wrapping_mul(0xA5A3_564E_27F8_862B),
                        );
                        let tree_x = grid_x * 8 + 1 + ((hash >> 8) % 6) as i32;
                        let tree_z = grid_z * 8 + 1 + ((hash >> 16) % 6) as i32;
                        let biome = generator.biome_at(tree_x, tree_z);
                        let chance = match biome {
                            TerrainBiome::Desert => continue,
                            TerrainBiome::Taiga => 5,
                            TerrainBiome::Forest => 3,
                            TerrainBiome::Plains => 11,
                            TerrainBiome::Savanna => 23,
                        };
                        if biome == target && hash % chance == 0 {
                            return (generator, tree_x, tree_z);
                        }
                    }
                }
            }
            panic!("expected deterministic {target:?} tree candidate");
        };

        for (biome, expected_log) in [
            (TerrainBiome::Taiga, Block::SPRUCE_LOG),
            (TerrainBiome::Savanna, Block::ACACIA_LOG),
        ] {
            let (generator, x, z) = find_tree(biome);
            let chunk_position = ChunkPosition::from_block(x, z);
            let chunk = generator.generate_chunk(chunk_position).unwrap();
            let surface = usize::from(generator.height_at(x, z));
            assert_eq!(chunk.get_world(x, surface + 1, z), Some(expected_log));
        }
    }

    #[test]
    fn terrain_v6_and_v7_add_savanna_and_taiga_without_changing_v5_biomes() {
        let v5 = TerrainGenerator::with_config_and_version(
            0x5255_5354_4F52_4941,
            TerrainConfig::default(),
            FIFTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        let v6 = TerrainGenerator::with_config_and_version(
            0x5255_5354_4F52_4941,
            TerrainConfig::default(),
            SIXTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        let v7 = TerrainGenerator::with_config_and_version(
            0x5255_5354_4F52_4941,
            TerrainConfig::default(),
            SEVENTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        let mut saw_savanna = false;
        let mut saw_taiga = false;
        for z in (-1024..=1024).step_by(31) {
            for x in (-1024..=1024).step_by(29) {
                let old = v5.biome_at(x, z);
                assert!(matches!(
                    old,
                    TerrainBiome::Plains | TerrainBiome::Forest | TerrainBiome::Desert
                ));
                let new = v6.biome_at(x, z);
                saw_savanna |= new == TerrainBiome::Savanna;
                saw_taiga |= new == TerrainBiome::Taiga;
                assert_eq!(new, v6.biome_at(x, z));
                assert_eq!(new, v7.biome_at(x, z));
            }
        }
        assert!(saw_savanna);
        assert!(saw_taiga);
    }

    #[test]
    fn terrain_v7_generates_copper_and_gold_veins_inside_their_depth_bands() {
        let generator = TerrainGenerator::new(0x5255_5354_4F52_4941);
        let mut found = [None, None];

        'search: for z in (-256..=256).step_by(3) {
            for x in (-256..=256).step_by(3) {
                for y in 6..=34 {
                    let Some(ore) = generator.ore_at_v7(x, y, z) else {
                        continue;
                    };
                    let target_index = match ore {
                        Block::GOLD_ORE => 0,
                        Block::COPPER_ORE => 1,
                        _ => continue,
                    };
                    if found[target_index].is_some() {
                        continue;
                    }
                    let surface = usize::from(generator.height_at(x, z));
                    if y.saturating_add(4) >= surface || generator.is_cave_network(x, y, z, surface)
                    {
                        continue;
                    }
                    found[target_index] = Some((x, y, z));
                    if found.iter().all(Option::is_some) {
                        break 'search;
                    }
                }
            }
        }

        for (position, expected) in [
            (
                found[0].expect("gold vein should be present"),
                Block::GOLD_ORE,
            ),
            (
                found[1].expect("copper vein should be present"),
                Block::COPPER_ORE,
            ),
        ] {
            let (x, y, z) = position;
            let chunk = generator
                .generate_chunk(ChunkPosition::from_block(x, z))
                .unwrap();
            assert_eq!(chunk.get_world(x, y, z), Some(expected));
        }
    }

    #[test]
    fn terrain_v5_and_v6_keep_the_same_cave_and_ore_policies() {
        let v5 = TerrainGenerator::with_config_and_version(
            0x5255_5354_4F52_4941,
            TerrainConfig::default(),
            FIFTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        let v6 = TerrainGenerator::with_config_and_version(
            0x5255_5354_4F52_4941,
            TerrainConfig::default(),
            SIXTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        for (x, z, y) in [(-31, 17, 12), (-1, -1, 18), (32, -48, 23), (79, 65, 9)] {
            let surface = usize::from(v6.height_at(x, z));
            assert_eq!(
                v5.is_cave_network(x, y, z, surface),
                v6.is_cave_network(x, y, z, surface)
            );
            assert_eq!(v5.ore_at_v5(x, y, z), v6.ore_at_v5(x, y, z));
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
    #[test]
    fn terrain_v8_generates_deterministic_water_and_sandy_shorelines() {
        let v7 = TerrainGenerator::with_config_and_version(
            0x5255_5354_4F52_4941,
            TerrainConfig::default(),
            SEVENTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        let v8 = TerrainGenerator::with_config_and_version(
            0x5255_5354_4F52_4941,
            TerrainConfig::default(),
            EIGHTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        let mut found_water = false;
        let mut found_shore = false;
        for chunk_z in -4..=4 {
            for chunk_x in -4..=4 {
                let position = ChunkPosition {
                    x: chunk_x,
                    z: chunk_z,
                };
                let chunk = v8.generate_chunk(position).unwrap();
                let legacy = v7.generate_chunk(position).unwrap();
                for z in 0..CHUNK_DEPTH {
                    for x in 0..CHUNK_WIDTH {
                        let world_x = chunk_x * CHUNK_WIDTH as i32 + x as i32;
                        let world_z = chunk_z * CHUNK_DEPTH as i32 + z as i32;
                        let surface = usize::from(v8.height_at(world_x, world_z));
                        let biome = v8.biome_at(world_x, world_z);
                        if surface < usize::from(SEA_LEVEL) {
                            found_water = true;
                            assert_eq!(chunk.get(x, surface + 1, z), Some(Block::WATER));
                            assert_eq!(chunk.get(x, usize::from(SEA_LEVEL), z), Some(Block::WATER));
                            assert_eq!(chunk.get(x, surface, z), Some(Block::SAND));
                        } else if surface <= usize::from(SEA_LEVEL) + 2
                            && biome != TerrainBiome::Desert
                        {
                            found_shore = true;
                            assert_eq!(chunk.get(x, surface, z), Some(Block::SAND));
                        }
                        assert!(
                            (0..CHUNK_HEIGHT).all(|y| legacy.get(x, y, z) != Some(Block::WATER))
                        );
                    }
                }
            }
        }
        assert!(
            found_water,
            "the sampled deterministic region must contain water"
        );
        assert!(
            found_shore,
            "the sampled deterministic region must contain shore sand"
        );
    }

    #[test]
    fn terrain_v8_water_is_stable_across_negative_chunk_boundaries() {
        let generator = TerrainGenerator::with_config_and_version(
            0xA11C_E5EA_2026,
            TerrainConfig::default(),
            EIGHTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        let west = generator
            .generate_chunk(ChunkPosition { x: -1, z: 0 })
            .unwrap();
        let east = generator
            .generate_chunk(ChunkPosition { x: 0, z: 0 })
            .unwrap();
        for z in 0..CHUNK_DEPTH {
            let surface = usize::from(generator.height_at(-1, z as i32));
            if surface < usize::from(SEA_LEVEL) {
                assert_eq!(
                    west.get(CHUNK_WIDTH - 1, surface + 1, z),
                    Some(Block::WATER)
                );
            }
            let surface = usize::from(generator.height_at(0, z as i32));
            if surface < usize::from(SEA_LEVEL) {
                assert_eq!(east.get(0, surface + 1, z), Some(Block::WATER));
            }
        }
    }
}
