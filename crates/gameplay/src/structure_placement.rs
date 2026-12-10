//! Deterministic, region-based structure placement planning.
//!
//! The planner chooses one bounded structure anchor per 128-block region.
//! Terrain generation supplies the environment and a validated terrain site;
//! chunk generators can then request the same plan from any chunk without
//! depending on generation order.

use std::collections::BTreeMap;

use crate::{GameplayWorldAccess, GameplayWorldEditError};
use rustoria_content_registry::villages::{
    Profession, VillageBiome, VillageRegistry, VillagerAppearance,
};
use rustoria_content_registry::{AdventureRegistry, ContentKey, StructureEnvironment};
use rustoria_world::{
    Block, BlockEditOutcome, ChunkPosition, TerrainBiome, TerrainGenerator, CHUNK_HEIGHT,
    SEA_LEVEL, TERRAIN_ALGORITHM_VERSION,
};

pub const STRUCTURE_REGION_BLOCKS: i64 = 128;
pub const MAX_PLANNED_STRUCTURE_FOOTPRINT: u16 = 63;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructureTerrainSite {
    pub ground_y: u16,
    /// Caller reports whether the candidate region has enough stable,
    /// non-fluid terrain and acceptable slope for a structure foundation.
    pub suitable: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructurePlacement {
    pub structure_key: ContentKey,
    pub origin_x: i64,
    pub origin_z: i64,
    pub ground_y: u16,
    pub width: u16,
    pub depth: u16,
    /// Quarter-turns clockwise from the catalogue's authored orientation.
    pub rotation_quarters: u8,
    pub region_x: i64,
    pub region_z: i64,
}

/// Pure deterministic planner. The caller must use the same world seed,
/// region coordinates, environment, and terrain-site facts on every chunk
/// generation attempt. No world blocks are mutated by this planning stage.
pub fn plan_structure_region(
    registry: &AdventureRegistry,
    world_seed: u64,
    region_x: i64,
    region_z: i64,
    environment: StructureEnvironment,
    site: StructureTerrainSite,
) -> Option<StructurePlacement> {
    if !site.suitable || site.ground_y == 0 || site.ground_y >= CHUNK_HEIGHT as u16 - 64 {
        return None;
    }
    let region_origin_x = region_x.checked_mul(STRUCTURE_REGION_BLOCKS)?;
    let region_origin_z = region_z.checked_mul(STRUCTURE_REGION_BLOCKS)?;
    let mut candidates: Vec<_> = registry
        .structures()
        .filter(|entry| entry.environment == environment)
        .filter(|entry| entry.placement_weight_permille > 0)
        .filter(|entry| {
            entry.max_footprint[0] <= MAX_PLANNED_STRUCTURE_FOOTPRINT
                && entry.max_footprint[1] <= MAX_PLANNED_STRUCTURE_FOOTPRINT
        })
        .collect();
    candidates.sort_by(|a, b| a.key.cmp(&b.key));
    let total_weight: u64 = candidates
        .iter()
        .map(|entry| u64::from(entry.placement_weight_permille))
        .sum();
    if total_weight == 0 {
        return None;
    }

    let seed = mix64(
        world_seed
            ^ (region_x as u64).rotate_left(17)
            ^ (region_z as u64).rotate_left(41)
            ^ environment_tag(environment),
    );
    let mut roll = seed % total_weight;
    let chosen = candidates.into_iter().find(|entry| {
        let weight = u64::from(entry.placement_weight_permille);
        if roll < weight {
            true
        } else {
            roll -= weight;
            false
        }
    })?;

    let width_span = u64::from(chosen.max_footprint[0] - chosen.min_footprint[0] + 1);
    let depth_span = u64::from(chosen.max_footprint[1] - chosen.min_footprint[1] + 1);
    let width = chosen.min_footprint[0] + (mix64(seed ^ 0xA076_1D64_78BD_642F) % width_span) as u16;
    let depth = chosen.min_footprint[1] + (mix64(seed ^ 0xE703_7ED1_A0B4_28DB) % depth_span) as u16;
    // Keep the complete footprint inside its region so neighboring region
    // plans cannot overlap, even when generation is requested out of order.
    let max_offset_x = STRUCTURE_REGION_BLOCKS - i64::from(width);
    let max_offset_z = STRUCTURE_REGION_BLOCKS - i64::from(depth);
    let offset_x = (mix64(seed ^ 0x8EBC_6AF0_9C88_C6E3) % (max_offset_x as u64 + 1)) as i64;
    let offset_z = (mix64(seed ^ 0x5899_65CC_7537_4CC3) % (max_offset_z as u64 + 1)) as i64;

    Some(StructurePlacement {
        structure_key: chosen.key.clone(),
        origin_x: region_origin_x.checked_add(offset_x)?,
        origin_z: region_origin_z.checked_add(offset_z)?,
        ground_y: site.ground_y,
        width,
        depth,
        rotation_quarters: (mix64(seed ^ 0x1D8E_4E27_C47D_124F) & 3) as u8,
        region_x,
        region_z,
    })
}

fn terrain_samples_are_dry(terrain: &TerrainGenerator, heights: &[u8]) -> bool {
    terrain.algorithm_version() < TERRAIN_ALGORITHM_VERSION
        || heights
            .iter()
            .all(|height| *height > SEA_LEVEL.saturating_add(2))
}

/// Derives a deterministic structure placement from the world's saved terrain
/// generator. A nine-point height sample rejects steep sites and the centre
/// biome selects the existing built-in structure environment family.
pub fn plan_structure_region_from_terrain(
    registry: &AdventureRegistry,
    terrain: &TerrainGenerator,
    region_x: i64,
    region_z: i64,
) -> Option<StructurePlacement> {
    let origin_x = region_x.checked_mul(STRUCTURE_REGION_BLOCKS)?;
    let origin_z = region_z.checked_mul(STRUCTURE_REGION_BLOCKS)?;
    if origin_x.unsigned_abs() > 30_000_000 || origin_z.unsigned_abs() > 30_000_000 {
        return None;
    }
    let sample_offsets = [16_i64, 64, 112];
    let mut heights = Vec::with_capacity(9);
    for offset_x in sample_offsets {
        for offset_z in sample_offsets {
            let x = i32::try_from(origin_x.checked_add(offset_x)?).ok()?;
            let z = i32::try_from(origin_z.checked_add(offset_z)?).ok()?;
            heights.push(terrain.height_at(x, z));
        }
    }
    let dry_site = terrain_samples_are_dry(terrain, &heights);
    let minimum = *heights.iter().min()?;
    let maximum = *heights.iter().max()?;
    if maximum.saturating_sub(minimum) > 8 {
        return None;
    }
    heights.sort_unstable();
    let ground_y = u16::from(heights[heights.len() / 2]);
    let center_x = i32::try_from(origin_x.checked_add(64)?).ok()?;
    let center_z = i32::try_from(origin_z.checked_add(64)?).ok()?;
    let environment = match terrain.biome_at(center_x, center_z) {
        TerrainBiome::Plains | TerrainBiome::Savanna => StructureEnvironment::Surface,
        TerrainBiome::Forest | TerrainBiome::Taiga => StructureEnvironment::Forest,
        TerrainBiome::Desert => StructureEnvironment::Desert,
    };
    plan_structure_region(
        registry,
        terrain.seed(),
        region_x,
        region_z,
        environment,
        StructureTerrainSite {
            ground_y,
            suitable: dry_site && ground_y > 1 && ground_y < CHUNK_HEIGHT as u16 - 64,
        },
    )
}

/// Applies deterministic settlement precedence: a region selected for a
/// village is reserved for that village and cannot also host a structure.
pub fn plan_structure_region_with_village_precedence(
    registry: &AdventureRegistry,
    villages: &VillageRegistry,
    terrain: &TerrainGenerator,
    region_x: i64,
    region_z: i64,
) -> Option<StructurePlacement> {
    if plan_village_region_from_terrain(villages, terrain, region_x, region_z).is_some() {
        return None;
    }
    plan_structure_region_from_terrain(registry, terrain, region_x, region_z)
}

fn environment_tag(environment: StructureEnvironment) -> u64 {
    match environment {
        StructureEnvironment::Surface => 1,
        StructureEnvironment::Forest => 2,
        StructureEnvironment::Desert => 3,
        StructureEnvironment::Mountain => 4,
        StructureEnvironment::Underground => 5,
        StructureEnvironment::Nether => 6,
        StructureEnvironment::End => 7,
    }
}

fn mix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[derive(Clone, Debug, PartialEq)]
pub struct VillageBuildingPlan {
    pub origin_x: i64,
    pub origin_z: i64,
    pub width: u8,
    pub depth: u8,
    pub profession: Profession,
    pub job_site: ContentKey,
    pub home_spawn: [f32; 3],
    pub workstation: [f32; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct VillageVillagerSpawn {
    pub profession: Profession,
    pub appearance: Option<VillagerAppearance>,
    pub home: [f32; 3],
    pub workstation: [f32; 3],
    pub gathering_point: [f32; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct VillagePlacementPlan {
    pub biome: VillageBiome,
    pub region_x: i64,
    pub region_z: i64,
    pub origin_x: i64,
    pub origin_z: i64,
    pub ground_y: u16,
    pub building_set: ContentKey,
    pub road_set: ContentKey,
    pub landmark: ContentKey,
    pub gathering_point: [f32; 3],
    pub buildings: Vec<VillageBuildingPlan>,
    pub villagers: Vec<VillageVillagerSpawn>,
}

/// A village region is exactly 8x8 chunks at the current 128-block region size.
pub const MAX_VILLAGE_PLAN_CHUNKS: usize = 64;

/// Returns the bounded chunk set a village region may touch, in stable X/Z order.
///
/// The planner keeps each village inside its 128x128 region. Callers can use
/// this list to request or stage the required chunks before stamping; the
/// function does not load chunks or mutate world state. Negative regions use
/// Euclidean chunk coordinates, matching the world/chunk coordinate contract.
pub fn village_plan_chunk_positions(plan: &VillagePlacementPlan) -> Option<Vec<ChunkPosition>> {
    let expected_x = plan.region_x.checked_mul(STRUCTURE_REGION_BLOCKS)?;
    let expected_z = plan.region_z.checked_mul(STRUCTURE_REGION_BLOCKS)?;
    if plan.origin_x != expected_x || plan.origin_z != expected_z {
        return None;
    }
    let start_x = i32::try_from(plan.region_x.checked_mul(8)?).ok()?;
    let start_z = i32::try_from(plan.region_z.checked_mul(8)?).ok()?;
    let end_x = start_x.checked_add(7)?;
    let end_z = start_z.checked_add(7)?;
    let mut positions = Vec::with_capacity(MAX_VILLAGE_PLAN_CHUNKS);
    for x in start_x..=end_x {
        for z in start_z..=end_z {
            positions.push(ChunkPosition { x, z });
        }
    }
    Some(positions)
}

/// Plans a bounded village layout and population from the registry. The same
/// seed/region/biome inputs always produce identical building and villager sites.
pub fn plan_village_region(
    registry: &VillageRegistry,
    world_seed: u64,
    region_x: i64,
    region_z: i64,
    biome: VillageBiome,
    site: StructureTerrainSite,
) -> Option<VillagePlacementPlan> {
    if !site.suitable || site.ground_y == 0 || site.ground_y >= CHUNK_HEIGHT as u16 - 32 {
        return None;
    }
    let definition = registry.village(biome)?;
    let professions: Vec<_> = registry
        .professions()
        .filter(|entry| entry.profession != Profession::None)
        .collect();
    if professions.is_empty() {
        return None;
    }
    let region_origin_x = region_x.checked_mul(STRUCTURE_REGION_BLOCKS)?;
    let region_origin_z = region_z.checked_mul(STRUCTURE_REGION_BLOCKS)?;
    if region_origin_x.unsigned_abs() > 30_000_000 || region_origin_z.unsigned_abs() > 30_000_000 {
        return None;
    }
    let seed = mix64(
        world_seed
            ^ (region_x as u64).rotate_left(13)
            ^ (region_z as u64).rotate_left(37)
            ^ village_biome_tag(biome),
    );
    let building_span = u64::from(definition.max_buildings - definition.min_buildings + 1);
    let building_count = usize::from(
        definition.min_buildings + (mix64(seed ^ 0xA076_1D64_78BD_642F) % building_span) as u8,
    );
    let villager_span = u64::from(definition.max_villagers - definition.min_villagers + 1);
    let villager_count = usize::from(
        definition.min_villagers + (mix64(seed ^ 0xE703_7ED1_A0B4_28DB) % villager_span) as u8,
    );
    let gathering_point = [
        region_origin_x as f32 + 64.0,
        f32::from(site.ground_y) + 1.0,
        region_origin_z as f32 + 64.0,
    ];
    let mut buildings = Vec::with_capacity(building_count);
    for index in 0..building_count {
        let index_seed = mix64(seed ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let column = index % 5;
        let row = index / 5;
        let jitter_x = (index_seed & 3) as i64;
        let jitter_z = ((index_seed >> 8) & 3) as i64;
        let origin_x = region_origin_x.checked_add(8 + column as i64 * 22 + jitter_x)?;
        let origin_z = region_origin_z.checked_add(8 + row as i64 * 27 + jitter_z)?;
        let width = 9 + (index_seed >> 16) as u8 % 5;
        let depth = 9 + (index_seed >> 24) as u8 % 5;
        let profession = if definition.has_farms && index == 0 {
            Profession::Farmer
        } else {
            professions[(index_seed % professions.len() as u64) as usize].profession
        };
        let job_site = registry.profession(profession)?.job_site.clone();
        let center_x = origin_x as f32 + f32::from(width) * 0.5;
        let center_z = origin_z as f32 + f32::from(depth) * 0.5;
        let y = f32::from(site.ground_y) + 1.0;
        buildings.push(VillageBuildingPlan {
            origin_x,
            origin_z,
            width,
            depth,
            profession,
            job_site,
            home_spawn: [center_x, y, center_z],
            workstation: [center_x, y, origin_z as f32 + f32::from(depth) - 2.0],
        });
    }

    let appearances = registry.appearances();
    let mut villagers = Vec::with_capacity(villager_count);
    for index in 0..villager_count {
        let index_seed = mix64(seed ^ 0x5899_65CC_7537_4CC3 ^ index as u64);
        let building = &buildings[index % buildings.len()];
        let appearance = if appearances.is_empty() {
            None
        } else {
            Some(appearances[(index_seed % appearances.len() as u64) as usize].clone())
        };
        villagers.push(VillageVillagerSpawn {
            profession: building.profession,
            appearance,
            home: building.home_spawn,
            workstation: building.workstation,
            gathering_point,
        });
    }

    Some(VillagePlacementPlan {
        biome,
        region_x,
        region_z,
        origin_x: region_origin_x,
        origin_z: region_origin_z,
        ground_y: site.ground_y,
        building_set: definition.building_set.clone(),
        road_set: definition.road_set.clone(),
        landmark: definition.landmark.clone(),
        gathering_point,
        buildings,
        villagers,
    })
}

/// Derives a village plan from the saved terrain generator instead of
/// requiring callers to guess biome and elevation. Forest currently maps to
/// the registered Taiga settlement family until terrain exposes finer forest types.
pub fn plan_village_region_from_terrain(
    registry: &VillageRegistry,
    terrain: &TerrainGenerator,
    region_x: i64,
    region_z: i64,
) -> Option<VillagePlacementPlan> {
    let origin_x = region_x.checked_mul(STRUCTURE_REGION_BLOCKS)?;
    let origin_z = region_z.checked_mul(STRUCTURE_REGION_BLOCKS)?;
    if origin_x.unsigned_abs() > 30_000_000 || origin_z.unsigned_abs() > 30_000_000 {
        return None;
    }
    let sample_offsets = [16_i64, 64, 112];
    let mut heights = Vec::with_capacity(9);
    for offset_x in sample_offsets {
        for offset_z in sample_offsets {
            let x = i32::try_from(origin_x.checked_add(offset_x)?).ok()?;
            let z = i32::try_from(origin_z.checked_add(offset_z)?).ok()?;
            heights.push(terrain.height_at(x, z));
        }
    }
    let dry_site = terrain_samples_are_dry(terrain, &heights);
    let minimum = *heights.iter().min()?;
    let maximum = *heights.iter().max()?;
    if maximum.saturating_sub(minimum) > 10 {
        return None;
    }
    heights.sort_unstable();
    let ground_y = u16::from(heights[heights.len() / 2]);
    let center_x = i32::try_from(origin_x.checked_add(64)?).ok()?;
    let center_z = i32::try_from(origin_z.checked_add(64)?).ok()?;
    let biome = match terrain.biome_at(center_x, center_z) {
        TerrainBiome::Plains | TerrainBiome::Savanna => VillageBiome::Plains,
        TerrainBiome::Forest | TerrainBiome::Taiga => VillageBiome::Taiga,
        TerrainBiome::Desert => VillageBiome::Desert,
    };
    plan_village_region(
        registry,
        terrain.seed(),
        region_x,
        region_z,
        biome,
        StructureTerrainSite {
            ground_y,
            suitable: dry_site && ground_y > 1 && ground_y < CHUNK_HEIGHT as u16 - 32,
        },
    )
}

fn village_biome_tag(biome: VillageBiome) -> u64 {
    match biome {
        VillageBiome::Plains => 0x101,
        VillageBiome::Desert => 0x202,
        VillageBiome::Savanna => 0x303,
        VillageBiome::Taiga => 0x404,
        VillageBiome::Snowy => 0x505,
    }
}

pub const MAX_VILLAGE_STAMP_EDITS: usize = 50_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VillageStampError {
    InvalidPlan,
    SiteObstructed,
    TooManyEdits,
    MissingChunk { position: ChunkPosition },
    Edit(GameplayWorldEditError),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VillageStampReport {
    pub changed_blocks: usize,
    pub unchanged_blocks: usize,
    pub building_count: usize,
    pub villager_count: usize,
}

/// Produces only the edits belonging to one chunk of a deterministic village.
////// This bounded feed lets a streaming owner stage/stamp a region incrementally;
/// it does not require all 64 region chunks to be resident at once. The caller
/// persists completion per region/chunk before spawning the village population.
pub fn village_plan_chunk_edits(
    plan: &VillagePlacementPlan,
    position: ChunkPosition,
) -> Result<Vec<(i32, usize, i32, Block)>, VillageStampError> {
    if plan.buildings.is_empty()
        || plan.villagers.is_empty()
        || plan.villagers.len() > 64
        || plan.ground_y as usize + 5 >= CHUNK_HEIGHT
        || plan.buildings.iter().any(|building| {
            !(9..=13).contains(&building.width)
                || !(9..=13).contains(&building.depth)
                || building.origin_x < plan.origin_x
                || building.origin_z < plan.origin_z
                || building.origin_x + i64::from(building.width) > plan.origin_x + 128
                || building.origin_z + i64::from(building.depth) > plan.origin_z + 128
        })
    {
        return Err(VillageStampError::InvalidPlan);
    }
    let (wall_block, roof_block, path_block) = village_material_palette(plan.biome);
    let mut edits = BTreeMap::new();
    let ground = i64::from(plan.ground_y);
    let gather_x = plan.origin_x + 64;
    let gather_z = plan.origin_z + 64;

    // Biome-colored paths connect the central square to each house before floors
    // and the landmark are added on top.
    for building in &plan.buildings {
        let center_x = building.origin_x + i64::from(building.width) / 2;
        let center_z = building.origin_z + i64::from(building.depth) / 2;
        let x_start = gather_x.min(center_x);
        let x_end = gather_x.max(center_x);
        for x in x_start..=x_end {
            push_village_chunk_edit(&mut edits, position, x, ground, gather_z, path_block)?;
        }
        let z_start = gather_z.min(center_z);
        let z_end = gather_z.max(center_z);
        for z in z_start..=z_end {
            push_village_chunk_edit(&mut edits, position, center_x, ground, z, path_block)?;
        }
    }

    for building in &plan.buildings {
        let x_end = building.origin_x + i64::from(building.width) - 1;
        let z_end = building.origin_z + i64::from(building.depth) - 1;
        let center_x = building.origin_x + i64::from(building.width) / 2;
        for x in building.origin_x..=x_end {
            for z in building.origin_z..=z_end {
                push_village_chunk_edit(&mut edits, position, x, ground, z, wall_block)?;
                push_village_chunk_edit(&mut edits, position, x, ground + 4, z, roof_block)?;
            }
        }
        for y in ground + 1..=ground + 3 {
            for x in building.origin_x..=x_end {
                let door_opening = x == center_x && y <= ground + 2;
                let side_window = y == ground + 2 && (x == building.origin_x + 2 || x == x_end - 2);
                if !door_opening && !side_window {
                    push_village_chunk_edit(
                        &mut edits,
                        position,
                        x,
                        y,
                        building.origin_z,
                        wall_block,
                    )?;
                    push_village_chunk_edit(&mut edits, position, x, y, z_end, wall_block)?;
                }
            }
            for z in building.origin_z + 1..z_end {
                push_village_chunk_edit(&mut edits, position, building.origin_x, y, z, wall_block)?;
                push_village_chunk_edit(&mut edits, position, x_end, y, z, wall_block)?;
            }
        }
        let workstation_x = building.origin_x + i64::from(building.width) / 2;
        let workstation_z = building.origin_z + i64::from(building.depth) - 2;
        push_village_chunk_edit(
            &mut edits,
            position,
            workstation_x,
            ground + 1,
            workstation_z,
            roof_block,
        )?;
    }

    // A biome-specific landmark marks the shared gathering point.
    for dx in -2_i64..=2 {
        for dz in -2_i64..=2 {
            if dx.abs() == 2 || dz.abs() == 2 {
                push_village_chunk_edit(
                    &mut edits,
                    position,
                    gather_x + dx,
                    ground + 1,
                    gather_z + dz,
                    roof_block,
                )?;
            }
        }
    }
    push_village_chunk_edit(
        &mut edits,
        position,
        gather_x,
        ground + 1,
        gather_z,
        Block::AIR,
    )?;

    Ok(edits
        .into_iter()
        .map(|((x, y, z), block)| (x, y, z, block))
        .collect())
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VillageChunkStampReport {
    pub chunk: ChunkPosition,
    pub changed_blocks: usize,
    pub unchanged_blocks: usize,
}

/// Atomically stamps only one resident chunk from a deterministic village plan.
/// This is the streaming entry point: neighboring chunks need not be loaded.
pub fn stamp_village_plan_chunk(
    world: &mut impl GameplayWorldAccess,
    plan: &VillagePlacementPlan,
    position: ChunkPosition,
) -> Result<VillageChunkStampReport, VillageStampError> {
    let positions = village_plan_chunk_positions(plan).ok_or(VillageStampError::InvalidPlan)?;
    if !positions.contains(&position) {
        return Err(VillageStampError::InvalidPlan);
    }
    let edits = village_plan_chunk_edits(plan, position)?;
    let mut prepared = Vec::with_capacity(edits.len());
    for (x, y, z, block) in edits {
        let previous = world
            .world()
            .get_block(x, y, z)
            .ok_or(VillageStampError::MissingChunk { position })?;
        if y > plan.ground_y as usize && !previous.is_air() && previous != block {
            return Err(VillageStampError::SiteObstructed);
        }
        prepared.push((x, y, z, block, previous));
    }
    let mut applied = Vec::with_capacity(prepared.len());
    let mut report = VillageChunkStampReport {
        chunk: position,
        ..VillageChunkStampReport::default()
    };
    for (x, y, z, block, previous) in prepared {
        match world.edit_block(x, y, z, block) {
            Ok(BlockEditOutcome::Changed { .. }) => {
                applied.push((x, y, z, previous));
                report.changed_blocks += 1;
            }
            Ok(BlockEditOutcome::Unchanged { .. }) => report.unchanged_blocks += 1,
            Err(error) => {
                for (rollback_x, rollback_y, rollback_z, rollback_block) in
                    applied.into_iter().rev()
                {
                    let _ = world.edit_block(rollback_x, rollback_y, rollback_z, rollback_block);
                }
                return Err(VillageStampError::Edit(error));
            }
        }
    }
    Ok(report)
}

/// Stamps a deterministic low-poly village shell into already-loaded chunks.
/// All target blocks are preflighted before the first edit; edit failures roll
/// back prior changes in reverse order.
pub fn stamp_village_plan(
    world: &mut impl GameplayWorldAccess,
    plan: &VillagePlacementPlan,
) -> Result<VillageStampReport, VillageStampError> {
    let mut edits = BTreeMap::new();
    for position in village_plan_chunk_positions(plan).ok_or(VillageStampError::InvalidPlan)? {
        for (x, y, z, block) in village_plan_chunk_edits(plan, position)? {
            edits.insert((x, y, z), block);
        }
    }
    if edits.is_empty() || edits.len() > MAX_VILLAGE_STAMP_EDITS {
        return Err(VillageStampError::TooManyEdits);
    }
    let mut prepared = Vec::with_capacity(edits.len());
    for ((x, y, z), block) in edits {
        let previous =
            world
                .world()
                .get_block(x, y, z)
                .ok_or_else(|| VillageStampError::MissingChunk {
                    position: ChunkPosition::from_block(x, z),
                })?;
        if y > plan.ground_y as usize && !previous.is_air() && previous != block {
            return Err(VillageStampError::SiteObstructed);
        }
        prepared.push((x, y, z, block, previous));
    }
    let mut applied = Vec::with_capacity(prepared.len());
    let mut report = VillageStampReport {
        building_count: plan.buildings.len(),
        villager_count: plan.villagers.len(),
        ..VillageStampReport::default()
    };
    for (x, y, z, block, previous) in prepared {
        match world.edit_block(x, y, z, block) {
            Ok(BlockEditOutcome::Changed { .. }) => {
                applied.push((x, y, z, previous));
                report.changed_blocks += 1;
            }
            Ok(BlockEditOutcome::Unchanged { .. }) => report.unchanged_blocks += 1,
            Err(error) => {
                for (rollback_x, rollback_y, rollback_z, rollback_block) in
                    applied.into_iter().rev()
                {
                    let _ = world.edit_block(rollback_x, rollback_y, rollback_z, rollback_block);
                }
                return Err(VillageStampError::Edit(error));
            }
        }
    }
    Ok(report)
}

fn village_material_palette(biome: VillageBiome) -> (Block, Block, Block) {
    match biome {
        VillageBiome::Plains => (Block::OAK_LOG, Block::STONE, Block::DIRT),
        VillageBiome::Desert => (Block::SAND, Block::STONE, Block::SAND),
        VillageBiome::Savanna => (Block::OAK_LOG, Block::SAND, Block::SAND),
        VillageBiome::Taiga => (Block::STONE, Block::OAK_LOG, Block::DIRT),
        VillageBiome::Snowy => (Block::STONE, Block::OAK_LOG, Block::STONE),
    }
}

fn push_village_chunk_edit(
    edits: &mut BTreeMap<(i32, usize, i32), Block>,
    position: ChunkPosition,
    x: i64,
    y: i64,
    z: i64,
    block: Block,
) -> Result<(), VillageStampError> {
    let block_x = i32::try_from(x).map_err(|_| VillageStampError::InvalidPlan)?;
    let block_z = i32::try_from(z).map_err(|_| VillageStampError::InvalidPlan)?;
    if ChunkPosition::from_block(block_x, block_z) != position {
        return Ok(());
    }
    push_village_edit(edits, x, y, z, block)
}

fn push_village_edit(
    edits: &mut BTreeMap<(i32, usize, i32), Block>,
    x: i64,
    y: i64,
    z: i64,
    block: Block,
) -> Result<(), VillageStampError> {
    let x = i32::try_from(x).map_err(|_| VillageStampError::InvalidPlan)?;
    let z = i32::try_from(z).map_err(|_| VillageStampError::InvalidPlan)?;
    let y = usize::try_from(y).map_err(|_| VillageStampError::InvalidPlan)?;
    if y >= CHUNK_HEIGHT {
        return Err(VillageStampError::InvalidPlan);
    }
    edits.insert((x, y, z), block);
    if edits.len() > MAX_VILLAGE_STAMP_EDITS {
        return Err(VillageStampError::TooManyEdits);
    }
    Ok(())
}

/// Result of applying a deterministic built-in structure shell to loaded chunks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructureStampReport {
    pub blocks_written: u32,
    pub footprint: [u16; 2],
    pub height: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BuiltinStructureTemplate {
    AbandonedCamp,
    ShallowMine,
    RuinedTower,
    DesertTemple,
    AncientCrypt,
    MountainFortress,
    ObsidianKeep,
    EndSanctum,
    ForestShrine,
    CoastalLighthouse,
    FrozenObservatory,
    JungleRuins,
}

impl BuiltinStructureTemplate {
    fn from_key(key: &ContentKey) -> Option<Self> {
        match key.as_str() {
            "rustoria:abandoned_camp" => Some(Self::AbandonedCamp),
            "rustoria:shallow_mine" => Some(Self::ShallowMine),
            "rustoria:ruined_tower" => Some(Self::RuinedTower),
            "rustoria:desert_temple" => Some(Self::DesertTemple),
            "rustoria:ancient_crypt" => Some(Self::AncientCrypt),
            "rustoria:mountain_fortress" => Some(Self::MountainFortress),
            "rustoria:obsidian_keep" => Some(Self::ObsidianKeep),
            "rustoria:end_sanctum" => Some(Self::EndSanctum),
            "rustoria:forest_shrine" => Some(Self::ForestShrine),
            "rustoria:coastal_lighthouse" => Some(Self::CoastalLighthouse),
            "rustoria:frozen_observatory" => Some(Self::FrozenObservatory),
            "rustoria:jungle_ruins" => Some(Self::JungleRuins),
            _ => None,
        }
    }

    const fn materials(self) -> (Block, Block) {
        match self {
            Self::AbandonedCamp => (Block::OAK_LOG, Block::STONE),
            Self::DesertTemple => (Block::SAND, Block::STONE),
            Self::ShallowMine
            | Self::RuinedTower
            | Self::AncientCrypt
            | Self::MountainFortress
            | Self::ObsidianKeep
            | Self::EndSanctum
            | Self::ForestShrine
            | Self::CoastalLighthouse
            | Self::FrozenObservatory => (Block::STONE, Block::OAK_LOG),
            Self::JungleRuins => (Block::OAK_LOG, Block::STONE),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StructureStampError {
    CoordinateOutOfRange,
    VerticalOutOfRange,
    TooManyEdits,
    UnknownTemplate,
    MissingChunk { x: i32, z: i32 },
    WorldEdit(GameplayWorldEditError),
    SiteObstructed,
}

/// Builds a compact original shell template for a planned structure. This is
/// intentionally a deterministic first-pass block stamp, not a claim that
/// every catalogue entry already has a hand-authored interior or loot table.
/// All target chunks are preflighted before the first edit to avoid partial
/// writes caused by ordinary missing-chunk boundaries.
type StructureEditMap = BTreeMap<(i32, u16, i32), Block>;
type StructureEditPlan = (StructureEditMap, [u16; 2], u16);

fn build_structure_edit_plan(
    placement: &StructurePlacement,
) -> Result<StructureEditPlan, StructureStampError> {
    let template = BuiltinStructureTemplate::from_key(&placement.structure_key)
        .ok_or(StructureStampError::UnknownTemplate)?;
    if placement.rotation_quarters > 3 {
        return Err(StructureStampError::CoordinateOutOfRange);
    }
    let origin_x =
        i32::try_from(placement.origin_x).map_err(|_| StructureStampError::CoordinateOutOfRange)?;
    let origin_z =
        i32::try_from(placement.origin_z).map_err(|_| StructureStampError::CoordinateOutOfRange)?;
    let width = placement.width.max(7);
    let depth = placement.depth.max(7);
    if width > MAX_PLANNED_STRUCTURE_FOOTPRINT || depth > MAX_PLANNED_STRUCTURE_FOOTPRINT {
        return Err(StructureStampError::CoordinateOutOfRange);
    }
    let base_y = placement.ground_y;
    let height = (width.min(depth) / 5 + 4).clamp(5, 9);
    let roof_y = base_y
        .checked_add(height)
        .ok_or(StructureStampError::VerticalOutOfRange)?;
    if roof_y as usize >= CHUNK_HEIGHT {
        return Err(StructureStampError::VerticalOutOfRange);
    }
    let (wall, trim) = template.materials();
    let mut edits = StructureEditMap::new();
    // Reserve the interior volume as air so trees, rock, or pre-existing
    // player blocks cannot be silently embedded inside the authored structure.
    for dx in 1..width - 1 {
        for dz in 1..depth - 1 {
            let x = origin_x
                .checked_add(i32::from(dx))
                .ok_or(StructureStampError::CoordinateOutOfRange)?;
            let z = origin_z
                .checked_add(i32::from(dz))
                .ok_or(StructureStampError::CoordinateOutOfRange)?;
            for dy in 1..height {
                let y = base_y
                    .checked_add(dy)
                    .ok_or(StructureStampError::VerticalOutOfRange)?;
                edits.insert((x, y, z), Block::AIR);
            }
        }
    }
    for dx in 0..width {
        for dz in 0..depth {
            let x = origin_x
                .checked_add(i32::from(dx))
                .ok_or(StructureStampError::CoordinateOutOfRange)?;
            let z = origin_z
                .checked_add(i32::from(dz))
                .ok_or(StructureStampError::CoordinateOutOfRange)?;
            edits.insert((x, base_y, z), wall);
            let edge = dx == 0 || dz == 0 || dx + 1 == width || dz + 1 == depth;
            if edge {
                for dy in 1..height {
                    let y = base_y
                        .checked_add(dy)
                        .ok_or(StructureStampError::VerticalOutOfRange)?;
                    let is_corner = (dx == 0 || dx + 1 == width) && (dz == 0 || dz + 1 == depth);
                    let is_doorway = match placement.rotation_quarters {
                        0 => dz == 0 && dx == width / 2,
                        1 => dx + 1 == width && dz == depth / 2,
                        2 => dz + 1 == depth && dx == width / 2,
                        _ => dx == 0 && dz == depth / 2,
                    };
                    let is_door = is_doorway && (dy == 1 || dy == 2);
                    let is_window = (2..=3).contains(&dy)
                        && ((dx == 0 || dx + 1 == width) && dz % 4 == 2
                            || (dz == 0 || dz + 1 == depth) && dx % 4 == 2);
                    if is_door || is_window {
                        edits.insert((x, y, z), Block::AIR);
                    } else {
                        edits.insert((x, y, z), if is_corner { trim } else { wall });
                    }
                }
            }
            if dx == 0 || dz == 0 || dx + 1 == width || dz + 1 == depth {
                edits.insert((x, roof_y, z), trim);
            }
        }
    }
    // A small raised central roof ridge distinguishes the silhouette.
    let ridge_y = roof_y
        .checked_add(1)
        .ok_or(StructureStampError::VerticalOutOfRange)?;
    if placement.rotation_quarters % 2 == 0 {
        let ridge_x = origin_x
            .checked_add(i32::from(width / 2))
            .ok_or(StructureStampError::CoordinateOutOfRange)?;
        for dz in 1..depth - 1 {
            let z = origin_z
                .checked_add(i32::from(dz))
                .ok_or(StructureStampError::CoordinateOutOfRange)?;
            edits.insert((ridge_x, ridge_y, z), trim);
        }
    } else {
        let ridge_z = origin_z
            .checked_add(i32::from(depth / 2))
            .ok_or(StructureStampError::CoordinateOutOfRange)?;
        for dx in 1..width - 1 {
            let x = origin_x
                .checked_add(i32::from(dx))
                .ok_or(StructureStampError::CoordinateOutOfRange)?;
            edits.insert((x, ridge_y, ridge_z), trim);
        }
    }
    let mut stamped_height = height + 1;
    let mut writer = StructureStampWriter::new(&mut edits, origin_x, origin_z, width, depth);
    let center_x = width / 2;
    let center_z = depth / 2;
    match template {
        BuiltinStructureTemplate::AbandonedCamp => {
            for dx in [center_x.saturating_sub(2), center_x + 2] {
                for dz in [center_z.saturating_sub(2), center_z + 2] {
                    writer.column(dx, dz, base_y + 1, 3, Block::OAK_LOG)?;
                }
            }
            for (dx, dz) in [(0, 0), (1, 0), (0, 1), (-1, 0), (0, -1)] {
                let x = i32::from(center_x) + dx;
                let z = i32::from(center_z) + dz;
                if x >= 0 && z >= 0 {
                    writer.set(x as u16, base_y + 1, z as u16, Block::STONE)?;
                }
            }
        }
        BuiltinStructureTemplate::ShallowMine => {
            let along_x = placement.rotation_quarters % 2 == 1;
            let span = if along_x { width } else { depth };
            for offset in (2..span.saturating_sub(2)).step_by(4) {
                if along_x {
                    for dz in [center_z.saturating_sub(2), center_z + 2] {
                        writer.column(offset, dz, base_y + 1, 3, Block::OAK_LOG)?;
                    }
                    for dx in offset.saturating_sub(1)..=(offset + 1).min(width - 1) {
                        writer.set(dx, base_y + 3, center_z, Block::OAK_LOG)?;
                    }
                } else {
                    for dx in [center_x.saturating_sub(2), center_x + 2] {
                        writer.column(dx, offset, base_y + 1, 3, Block::OAK_LOG)?;
                    }
                    for dz in offset.saturating_sub(1)..=(offset + 1).min(depth - 1) {
                        writer.set(center_x, base_y + 3, dz, Block::OAK_LOG)?;
                    }
                }
            }
        }
        BuiltinStructureTemplate::RuinedTower => {
            writer.column(center_x, center_z, base_y + 1, height + 2, Block::OAK_LOG)?;
            stamped_height = stamped_height.max(height + 3);
            for (dx, dz) in [
                (1, 1),
                (width - 2, 1),
                (1, depth - 2),
                (width - 2, depth - 2),
            ] {
                writer.column(dx, dz, base_y + 1, 3, trim)?;
            }
        }
        BuiltinStructureTemplate::DesertTemple => {
            for dx in center_x.saturating_sub(1)..=(center_x + 1).min(width - 1) {
                for dz in center_z.saturating_sub(1)..=(center_z + 1).min(depth - 1) {
                    writer.set(dx, base_y + 1, dz, Block::STONE)?;
                }
            }
            writer.column(center_x, center_z, base_y + 2, 3, trim)?;
        }
        BuiltinStructureTemplate::AncientCrypt => {
            for dx in center_x.saturating_sub(1)..=(center_x + 1).min(width - 1) {
                for dz in center_z.saturating_sub(1)..=center_z.min(depth - 1) {
                    writer.set(dx, base_y + 1, dz, Block::OAK_LOG)?;
                    writer.set(dx, base_y + 2, dz, Block::STONE)?;
                }
            }
            for (dx, dz) in [
                (2, 2),
                (width - 3, 2),
                (2, depth - 3),
                (width - 3, depth - 3),
            ] {
                writer.column(dx, dz, base_y + 1, 3, trim)?;
            }
        }
        BuiltinStructureTemplate::MountainFortress => {
            for (dx, dz) in [
                (1, 1),
                (width - 2, 1),
                (1, depth - 2),
                (width - 2, depth - 2),
            ] {
                writer.column(dx, dz, base_y + 1, height + 2, trim)?;
            }
            stamped_height = stamped_height.max(height + 3);
        }
        BuiltinStructureTemplate::ObsidianKeep => {
            for (dx, dz) in [
                (2, center_z),
                (width - 3, center_z),
                (center_x, 2),
                (center_x, depth - 3),
            ] {
                writer.column(dx, dz, base_y + 1, height, Block::STONE)?;
            }
            for dx in center_x.saturating_sub(1)..=(center_x + 1).min(width - 1) {
                for dz in center_z.saturating_sub(1)..=(center_z + 1).min(depth - 1) {
                    writer.set(dx, base_y + 1, dz, Block::OAK_LOG)?;
                }
            }
        }
        BuiltinStructureTemplate::EndSanctum => {
            for (dx, dz) in [
                (2, 2),
                (width - 3, 2),
                (2, depth - 3),
                (width - 3, depth - 3),
            ] {
                writer.column(dx, dz, base_y + 1, height + 3, Block::OAK_LOG)?;
            }
            stamped_height = stamped_height.max(height + 4);
            writer.column(center_x, center_z, base_y + 1, 3, Block::STONE)?;
        }
        BuiltinStructureTemplate::ForestShrine => {
            for (dx, dz) in [
                (2, 2),
                (width - 3, 2),
                (2, depth - 3),
                (width - 3, depth - 3),
            ] {
                writer.column(dx, dz, base_y + 1, 4, Block::OAK_LOG)?;
            }
            writer.column(center_x, center_z, base_y + 1, 2, Block::STONE)?;
            stamped_height = stamped_height.max(5);
        }
        BuiltinStructureTemplate::CoastalLighthouse => {
            writer.column(center_x, center_z, base_y + 1, height + 4, Block::STONE)?;
            for offset in 1..=3 {
                let y = base_y + height + offset;
                writer.set(center_x - 1, y, center_z, Block::OAK_LOG)?;
                writer.set(center_x + 1, y, center_z, Block::OAK_LOG)?;
                writer.set(center_x, y, center_z - 1, Block::OAK_LOG)?;
                writer.set(center_x, y, center_z + 1, Block::OAK_LOG)?;
            }
            stamped_height = stamped_height.max(height + 5);
        }
        BuiltinStructureTemplate::FrozenObservatory => {
            for (dx, dz) in [
                (2, 2),
                (width - 3, 2),
                (2, depth - 3),
                (width - 3, depth - 3),
            ] {
                writer.column(dx, dz, base_y + 1, height + 1, Block::STONE)?;
            }
            for dx in center_x.saturating_sub(2)..=(center_x + 2).min(width - 1) {
                writer.set(dx, base_y + 2, center_z, Block::OAK_LOG)?;
            }
            for dz in center_z.saturating_sub(2)..=(center_z + 2).min(depth - 1) {
                writer.set(center_x, base_y + 2, dz, Block::OAK_LOG)?;
            }
            stamped_height = stamped_height.max(height + 2);
        }
        BuiltinStructureTemplate::JungleRuins => {
            for (dx, dz, column_height) in [
                (1, 1, 3),
                (width - 2, 1, 5),
                (1, depth - 2, 4),
                (width - 2, depth - 2, 6),
            ] {
                writer.column(dx, dz, base_y + 1, column_height, Block::STONE)?;
                stamped_height = stamped_height.max(column_height + 1);
            }
            for dx in 2..width - 2 {
                if dx % 2 == 0 {
                    writer.set(dx, base_y + 1, center_z, Block::OAK_LOG)?;
                }
            }
        }
    }
    let top_y = base_y
        .checked_add(stamped_height)
        .ok_or(StructureStampError::VerticalOutOfRange)?;
    if top_y as usize >= CHUNK_HEIGHT {
        return Err(StructureStampError::VerticalOutOfRange);
    }
    if edits.len() > 50_000 {
        return Err(StructureStampError::TooManyEdits);
    }
    Ok((edits, [width, depth], stamped_height))
}

pub fn stamp_structure<W: GameplayWorldAccess>(
    world: &mut W,
    placement: &StructurePlacement,
) -> Result<StructureStampReport, StructureStampError> {
    let (edits, footprint, height) = build_structure_edit_plan(placement)?;
    for (&(x, y, z), &block) in &edits {
        let previous = world
            .world()
            .get_block(x, usize::from(y), z)
            .ok_or(StructureStampError::MissingChunk { x, z })?;
        let natural_surface = matches!(
            previous,
            Block::STONE | Block::DIRT | Block::GRASS | Block::SAND
        );
        if previous != block && !previous.is_air() && ((y > placement.ground_y) || !natural_surface)
        {
            return Err(StructureStampError::SiteObstructed);
        }
    }
    let mut blocks_written = 0u32;
    for ((x, y, z), block) in edits {
        world
            .edit_block(x, usize::from(y), z, block)
            .map_err(StructureStampError::WorldEdit)?;
        blocks_written = blocks_written.saturating_add(1);
    }
    Ok(StructureStampReport {
        blocks_written,
        footprint,
        height,
    })
}

struct StructureStampWriter<'a> {
    edits: &'a mut BTreeMap<(i32, u16, i32), Block>,
    origin_x: i32,
    origin_z: i32,
    width: u16,
    depth: u16,
}

impl<'a> StructureStampWriter<'a> {
    fn new(
        edits: &'a mut BTreeMap<(i32, u16, i32), Block>,
        origin_x: i32,
        origin_z: i32,
        width: u16,
        depth: u16,
    ) -> Self {
        Self {
            edits,
            origin_x,
            origin_z,
            width,
            depth,
        }
    }

    fn set(
        &mut self,
        local_x: u16,
        y: u16,
        local_z: u16,
        block: Block,
    ) -> Result<(), StructureStampError> {
        if local_x >= self.width || local_z >= self.depth {
            return Err(StructureStampError::CoordinateOutOfRange);
        }
        if y as usize >= CHUNK_HEIGHT {
            return Err(StructureStampError::VerticalOutOfRange);
        }
        let x = self
            .origin_x
            .checked_add(i32::from(local_x))
            .ok_or(StructureStampError::CoordinateOutOfRange)?;
        let z = self
            .origin_z
            .checked_add(i32::from(local_z))
            .ok_or(StructureStampError::CoordinateOutOfRange)?;
        self.edits.insert((x, y, z), block);
        Ok(())
    }

    fn column(
        &mut self,
        local_x: u16,
        local_z: u16,
        start_y: u16,
        height: u16,
        block: Block,
    ) -> Result<(), StructureStampError> {
        for offset in 0..height {
            let y = start_y
                .checked_add(offset)
                .ok_or(StructureStampError::VerticalOutOfRange)?;
            self.set(local_x, y, local_z, block)?;
        }
        Ok(())
    }
}

/// Builds the existing authored structure template in a bounded scratch world,
/// then returns only authored edits owned by one requested resident chunk, including air cells for obstruction preflight.
///
/// This is a staging primitive for the native generation scheduler. It never
/// loads or mutates the caller's world and is deterministic across chunk order.
pub fn structure_plan_chunk_edits(
    placement: &StructurePlacement,
    position: ChunkPosition,
) -> Result<Vec<(i32, u16, i32, Block)>, StructureStampError> {
    let (edits, _, _) = build_structure_edit_plan(placement)?;
    let mut chunk_edits = Vec::new();
    for ((x, y, z), block) in edits {
        if ChunkPosition::from_block(x, z) == position {
            chunk_edits.push((x, y, z, block));
        }
    }
    Ok(chunk_edits)
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StructureChunkStampReport {
    pub chunk: ChunkPosition,
    pub changed_blocks: usize,
    pub unchanged_blocks: usize,
}

/// Atomically stamps the portion of a structure owned by one resident chunk.
/// Neighboring chunks need not be loaded; non-air terrain above the foundation
/// rejects the chunk before any edit so player builds are not silently replaced.
pub fn stamp_structure_plan_chunk(
    world: &mut impl GameplayWorldAccess,
    placement: &StructurePlacement,
    position: ChunkPosition,
) -> Result<StructureChunkStampReport, StructureStampError> {
    let positions = structure_plan_chunk_positions(placement)?;
    if !positions.contains(&position) {
        return Err(StructureStampError::CoordinateOutOfRange);
    }
    let edits = structure_plan_chunk_edits(placement, position)?;
    let mut prepared = Vec::with_capacity(edits.len());
    for (x, y, z, block) in edits {
        let previous = world
            .world()
            .get_block(x, usize::from(y), z)
            .ok_or(StructureStampError::MissingChunk { x, z })?;
        let natural_surface = matches!(
            previous,
            Block::STONE | Block::DIRT | Block::GRASS | Block::SAND
        );
        if previous != block && !previous.is_air() && ((y > placement.ground_y) || !natural_surface)
        {
            return Err(StructureStampError::SiteObstructed);
        }
        prepared.push((x, usize::from(y), z, block, previous));
    }

    let mut applied = Vec::with_capacity(prepared.len());
    let mut report = StructureChunkStampReport {
        chunk: position,
        ..StructureChunkStampReport::default()
    };
    for (x, y, z, block, previous) in prepared {
        match world.edit_block(x, y, z, block) {
            Ok(BlockEditOutcome::Changed { .. }) => {
                applied.push((x, y, z, previous));
                report.changed_blocks += 1;
            }
            Ok(BlockEditOutcome::Unchanged { .. }) => report.unchanged_blocks += 1,
            Err(error) => {
                for (rollback_x, rollback_y, rollback_z, rollback_block) in
                    applied.into_iter().rev()
                {
                    let _ = world.edit_block(rollback_x, rollback_y, rollback_z, rollback_block);
                }
                return Err(StructureStampError::WorldEdit(error));
            }
        }
    }
    Ok(report)
}

/// Stable chunk footprint for a structure plan, in X-major/Z-minor order.
pub fn structure_plan_chunk_positions(
    placement: &StructurePlacement,
) -> Result<Vec<ChunkPosition>, StructureStampError> {
    if placement.width < 7
        || placement.depth < 7
        || placement.width > MAX_PLANNED_STRUCTURE_FOOTPRINT
        || placement.depth > MAX_PLANNED_STRUCTURE_FOOTPRINT
    {
        return Err(StructureStampError::CoordinateOutOfRange);
    }
    let origin_x =
        i32::try_from(placement.origin_x).map_err(|_| StructureStampError::CoordinateOutOfRange)?;
    let origin_z =
        i32::try_from(placement.origin_z).map_err(|_| StructureStampError::CoordinateOutOfRange)?;
    let end_x = origin_x
        .checked_add(i32::from(placement.width) - 1)
        .ok_or(StructureStampError::CoordinateOutOfRange)?;
    let end_z = origin_z
        .checked_add(i32::from(placement.depth) - 1)
        .ok_or(StructureStampError::CoordinateOutOfRange)?;
    let first = ChunkPosition::from_block(origin_x, origin_z);
    let last = ChunkPosition::from_block(end_x, end_z);
    let count = (last.x - first.x + 1) as usize * (last.z - first.z + 1) as usize;
    if count > 25 {
        return Err(StructureStampError::TooManyEdits);
    }
    let mut positions = Vec::with_capacity(count);
    for x in first.x..=last.x {
        for z in first.z..=last.z {
            positions.push(ChunkPosition { x, z });
        }
    }
    Ok(positions)
}

#[cfg(test)]
mod village_plan_tests {
    use super::*;
    use rustoria_content_registry::villages::base_game_village_registry;

    #[test]
    fn v8_structure_and_village_planners_reject_waterline_sites() {
        let adventure = rustoria_content_registry::base_game_adventure_registry();
        let villages = base_game_village_registry();
        let terrain = TerrainGenerator::with_config(
            0x5741_5445_525F_5638,
            rustoria_world::TerrainConfig {
                base_height: SEA_LEVEL,
                amplitude: 0,
                cell_size: 24,
            },
        )
        .unwrap();
        assert!(plan_structure_region_from_terrain(&adventure, &terrain, 0, 0).is_none());
        assert!(plan_village_region_from_terrain(&villages, &terrain, 0, 0).is_none());

        let dry = [SEA_LEVEL.saturating_add(3); 9];
        assert!(terrain_samples_are_dry(&terrain, &dry));
        let wet = [SEA_LEVEL; 9];
        assert!(!terrain_samples_are_dry(&terrain, &wet));

        let legacy = TerrainGenerator::with_config_and_version(
            0x5741_5445_525F_5638,
            rustoria_world::TerrainConfig {
                base_height: SEA_LEVEL,
                amplitude: 0,
                cell_size: 24,
            },
            rustoria_world::SEVENTH_TERRAIN_ALGORITHM_VERSION,
        )
        .unwrap();
        assert!(terrain_samples_are_dry(&legacy, &wet));
    }

    #[test]
    fn village_regions_take_deterministic_precedence_over_structures() {
        let adventure = rustoria_content_registry::base_game_adventure_registry();
        let villages = base_game_village_registry();
        let terrain = TerrainGenerator::with_config(
            0x00C0_FFEE,
            rustoria_world::TerrainConfig {
                base_height: 64,
                amplitude: 0,
                cell_size: 24,
            },
        )
        .unwrap();
        let region = (-2, 5);
        assert!(
            plan_village_region_from_terrain(&villages, &terrain, region.0, region.1).is_some()
        );
        assert!(plan_structure_region_with_village_precedence(
            &adventure, &villages, &terrain, region.0, region.1,
        )
        .is_none());
    }

    #[test]
    fn terrain_structure_plans_are_deterministic_and_reject_extreme_regions() {
        let registry = rustoria_content_registry::base_game_adventure_registry();
        let terrain =
            TerrainGenerator::with_config(0x5255_5354, rustoria_world::TerrainConfig::default())
                .unwrap();
        let first = plan_structure_region_from_terrain(&registry, &terrain, 0, 0);
        let second = plan_structure_region_from_terrain(&registry, &terrain, 0, 0);
        assert_eq!(first, second);
        assert!(plan_structure_region_from_terrain(&registry, &terrain, i64::MAX, 0).is_none());
    }

    #[test]
    fn structure_chunk_staging_is_deterministic_bounded_and_negative_coordinate_safe() {
        let placement = StructurePlacement {
            structure_key: ContentKey::new("rustoria:forest_shrine".to_owned()).unwrap(),
            origin_x: -19,
            origin_z: -7,
            ground_y: 64,
            width: 16,
            depth: 18,
            rotation_quarters: 3,
            region_x: -1,
            region_z: -1,
        };
        let positions = structure_plan_chunk_positions(&placement).unwrap();
        assert_eq!(
            positions,
            vec![
                ChunkPosition { x: -2, z: -1 },
                ChunkPosition { x: -2, z: 0 },
                ChunkPosition { x: -1, z: -1 },
                ChunkPosition { x: -1, z: 0 },
            ]
        );

        let mut all = BTreeMap::new();
        for position in positions {
            let first = structure_plan_chunk_edits(&placement, position).unwrap();
            let second = structure_plan_chunk_edits(&placement, position).unwrap();
            assert_eq!(first, second);
            assert!(first
                .iter()
                .all(|(x, _, z, _)| { ChunkPosition::from_block(*x, *z) == position }));
            for (x, y, z, block) in first {
                assert!(all.insert((x, y, z), block).is_none());
            }
        }
        assert!(!all.is_empty());
        assert!(all.len() <= 50_000);
    }

    #[test]
    fn structure_chunk_stamp_is_atomic_obstruction_safe_and_retryable() {
        let placement = StructurePlacement {
            structure_key: ContentKey::new("rustoria:forest_shrine".to_owned()).unwrap(),
            origin_x: 4,
            origin_z: 4,
            ground_y: 64,
            width: 9,
            depth: 9,
            rotation_quarters: 0,
            region_x: 0,
            region_z: 0,
        };
        let position = ChunkPosition { x: 0, z: 0 };
        let mut obstructed = rustoria_world::World::new();
        obstructed.insert_chunk(rustoria_world::Chunk::new(position));
        obstructed
            .set_block_with_impact(4, 66, 4, Block::DIRT)
            .unwrap();
        assert_eq!(
            stamp_structure_plan_chunk(&mut obstructed, &placement, position),
            Err(StructureStampError::SiteObstructed)
        );
        assert_eq!(obstructed.get_block(4, 64, 4), Some(Block::AIR));

        let mut foundation_obstructed = rustoria_world::World::new();
        foundation_obstructed.insert_chunk(rustoria_world::Chunk::new(position));
        foundation_obstructed
            .set_block_with_impact(4, 64, 4, Block::OAK_LOG)
            .unwrap();
        assert_eq!(
            stamp_structure_plan_chunk(&mut foundation_obstructed, &placement, position),
            Err(StructureStampError::SiteObstructed)
        );
        assert_eq!(
            foundation_obstructed.get_block(4, 64, 4),
            Some(Block::OAK_LOG)
        );

        let mut world = rustoria_world::World::new();
        world.insert_chunk(rustoria_world::Chunk::new(position));
        let first = stamp_structure_plan_chunk(&mut world, &placement, position).unwrap();
        assert!(first.changed_blocks > 0);
        let retry = stamp_structure_plan_chunk(&mut world, &placement, position).unwrap();
        assert_eq!(retry.changed_blocks, 0);
        assert_eq!(
            retry.unchanged_blocks,
            first.changed_blocks + first.unchanged_blocks
        );
    }

    #[test]
    fn structure_chunk_staging_rejects_invalid_dimensions_and_rotation() {
        let mut placement = StructurePlacement {
            structure_key: ContentKey::new("rustoria:forest_shrine".to_owned()).unwrap(),
            origin_x: 0,
            origin_z: 0,
            ground_y: 64,
            width: 6,
            depth: 9,
            rotation_quarters: 0,
            region_x: 0,
            region_z: 0,
        };
        assert_eq!(
            structure_plan_chunk_positions(&placement),
            Err(StructureStampError::CoordinateOutOfRange)
        );
        placement.width = 9;
        placement.rotation_quarters = 4;
        assert_eq!(
            structure_plan_chunk_edits(&placement, ChunkPosition { x: 0, z: 0 }),
            Err(StructureStampError::CoordinateOutOfRange)
        );
    }

    #[test]
    fn built_in_structure_templates_stamp_distinct_shells_and_authored_features() {
        let cases = [
            ("abandoned_camp", Block::OAK_LOG),
            ("shallow_mine", Block::STONE),
            ("ruined_tower", Block::STONE),
            ("desert_temple", Block::SAND),
            ("ancient_crypt", Block::STONE),
            ("mountain_fortress", Block::STONE),
            ("obsidian_keep", Block::STONE),
            ("end_sanctum", Block::STONE),
            ("forest_shrine", Block::STONE),
            ("coastal_lighthouse", Block::STONE),
            ("frozen_observatory", Block::STONE),
            ("jungle_ruins", Block::OAK_LOG),
        ];
        for (index, (name, expected_wall)) in cases.into_iter().enumerate() {
            let mut world = world_with_village_chunks();
            let placement = StructurePlacement {
                structure_key: ContentKey::new(format!("rustoria:{name}")).unwrap(),
                origin_x: 4,
                origin_z: 4,
                ground_y: 65,
                width: 9,
                depth: 9,
                rotation_quarters: (index % 4) as u8,
                region_x: 0,
                region_z: 0,
            };
            let report = stamp_structure(&mut world, &placement).unwrap();
            assert!(report.blocks_written > 9 * 9);
            assert_eq!(world.world().get_block(4, 65, 4), Some(expected_wall));
            assert!(report.height >= 6);
        }
    }

    #[test]
    fn structure_entry_door_follows_planned_rotation() {
        for rotation in 0..4 {
            let mut world = world_with_village_chunks();
            let placement = StructurePlacement {
                structure_key: ContentKey::new("rustoria:abandoned_camp").unwrap(),
                origin_x: 4,
                origin_z: 4,
                ground_y: 65,
                width: 9,
                depth: 9,
                rotation_quarters: rotation,
                region_x: 0,
                region_z: 0,
            };
            let doors = [(8, 4), (12, 8), (8, 12), (4, 8)];
            stamp_structure(&mut world, &placement).unwrap();
            let (door_x, door_z) = doors[usize::from(rotation)];
            assert_eq!(
                world.world().get_block(door_x, 66, door_z),
                Some(Block::AIR)
            );
            assert_eq!(
                world.world().get_block(door_x, 67, door_z),
                Some(Block::AIR)
            );
            for (index, (other_x, other_z)) in doors.iter().copied().enumerate() {
                if index != usize::from(rotation) {
                    assert_ne!(
                        world.world().get_block(other_x, 66, other_z),
                        Some(Block::AIR)
                    );
                    assert_ne!(
                        world.world().get_block(other_x, 67, other_z),
                        Some(Block::AIR)
                    );
                }
            }
        }
    }

    #[test]
    fn terrain_aware_village_planning_uses_saved_biome_and_stable_surface_height() {
        let registry = base_game_village_registry();
        let terrain = TerrainGenerator::with_config(
            0x00C0_FFEE,
            rustoria_world::TerrainConfig {
                base_height: 64,
                amplitude: 0,
                cell_size: 24,
            },
        )
        .unwrap();
        let first = plan_village_region_from_terrain(&registry, &terrain, -2, 5).unwrap();
        let second = plan_village_region_from_terrain(&registry, &terrain, -2, 5).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.region_x, -2);
        assert_eq!(first.region_z, 5);
        assert_eq!(first.ground_y, 64);
        assert!(registry.village(first.biome).is_some());
    }

    #[test]
    fn village_layout_and_population_are_deterministic_and_bounded() {
        let registry = base_game_village_registry();
        let site = StructureTerrainSite {
            ground_y: 64,
            suitable: true,
        };
        let first =
            plan_village_region(&registry, 0x0A11_CE55, 3, -2, VillageBiome::Plains, site).unwrap();
        let second =
            plan_village_region(&registry, 0x0A11_CE55, 3, -2, VillageBiome::Plains, site).unwrap();
        assert_eq!(first, second);
        let definition = registry.village(VillageBiome::Plains).unwrap();
        assert!(
            (usize::from(definition.min_buildings)..=usize::from(definition.max_buildings))
                .contains(&first.buildings.len())
        );
        assert!(
            (usize::from(definition.min_villagers)..=usize::from(definition.max_villagers))
                .contains(&first.villagers.len())
        );
        assert!(first.buildings.iter().all(|building| {
            (9..=13).contains(&building.width) && (9..=13).contains(&building.depth)
        }));
        assert!(first.villagers.iter().all(|villager| {
            villager.appearance.is_some()
                && villager.home[1] == 65.0
                && villager.gathering_point == first.gathering_point
        }));
        for (index, building) in first.buildings.iter().enumerate() {
            for other in first.buildings.iter().skip(index + 1) {
                let separated = building.origin_x + i64::from(building.width) <= other.origin_x
                    || other.origin_x + i64::from(other.width) <= building.origin_x
                    || building.origin_z + i64::from(building.depth) <= other.origin_z
                    || other.origin_z + i64::from(other.depth) <= building.origin_z;
                assert!(separated);
            }
        }
    }

    fn world_with_village_chunks() -> rustoria_world::World {
        let mut world = rustoria_world::World::new();
        for x in 0..8 {
            for z in 0..8 {
                world.insert_chunk(rustoria_world::Chunk::new(ChunkPosition { x, z }));
            }
        }
        world
    }

    #[test]
    fn village_chunk_footprint_is_bounded_stable_and_handles_negative_regions() {
        let registry = base_game_village_registry();
        let plan = plan_village_region(
            &registry,
            0x0A11_CE55,
            -3,
            2,
            VillageBiome::Plains,
            StructureTerrainSite {
                ground_y: 64,
                suitable: true,
            },
        )
        .unwrap();
        let positions = village_plan_chunk_positions(&plan).unwrap();
        assert_eq!(positions.len(), MAX_VILLAGE_PLAN_CHUNKS);
        assert_eq!(positions.first(), Some(&ChunkPosition { x: -24, z: 16 }));
        assert_eq!(positions.last(), Some(&ChunkPosition { x: -17, z: 23 }));
        assert_eq!(positions, village_plan_chunk_positions(&plan).unwrap());

        let mut invalid = plan.clone();
        invalid.origin_x += 1;
        assert!(village_plan_chunk_positions(&invalid).is_none());
    }

    #[test]
    fn village_stamp_builds_houses_roads_and_gathering_well() {
        let registry = base_game_village_registry();
        let plan = plan_village_region(
            &registry,
            0x0A11_CE55,
            0,
            0,
            VillageBiome::Plains,
            StructureTerrainSite {
                ground_y: 64,
                suitable: true,
            },
        )
        .unwrap();
        let mut world = world_with_village_chunks();
        let report = stamp_village_plan(&mut world, &plan).unwrap();
        assert!(report.changed_blocks > 0);
        assert_eq!(report.building_count, plan.buildings.len());
        assert_eq!(report.villager_count, plan.villagers.len());

        // Retrying the same deterministic plan must not fail as obstructed or
        // rewrite already-correct blocks.
        let retry = stamp_village_plan(&mut world, &plan).unwrap();
        assert_eq!(retry.changed_blocks, 0);
        assert_eq!(
            retry.unchanged_blocks,
            report.changed_blocks + report.unchanged_blocks
        );

        let first = &plan.buildings[0];
        assert_eq!(
            world.get_block(first.origin_x as i32, 64, first.origin_z as i32),
            Some(Block::OAK_LOG)
        );
        assert_eq!(
            world.get_block(first.origin_x as i32, 68, first.origin_z as i32),
            Some(Block::STONE)
        );
        assert_eq!(world.get_block(66, 65, 64), Some(Block::STONE));
    }

    #[test]
    fn village_stamps_use_distinct_biome_material_palettes() {
        let registry = base_game_village_registry();
        let cases = [
            (
                VillageBiome::Plains,
                Block::OAK_LOG,
                Block::STONE,
                Block::DIRT,
            ),
            (VillageBiome::Desert, Block::SAND, Block::STONE, Block::SAND),
            (
                VillageBiome::Savanna,
                Block::OAK_LOG,
                Block::SAND,
                Block::SAND,
            ),
            (
                VillageBiome::Taiga,
                Block::STONE,
                Block::OAK_LOG,
                Block::DIRT,
            ),
            (
                VillageBiome::Snowy,
                Block::STONE,
                Block::OAK_LOG,
                Block::STONE,
            ),
        ];
        for (biome, wall, roof, path) in cases {
            let plan = plan_village_region(
                &registry,
                0xB10E,
                0,
                0,
                biome,
                StructureTerrainSite {
                    ground_y: 64,
                    suitable: true,
                },
            )
            .unwrap();
            let all_edits: Vec<_> = village_plan_chunk_positions(&plan)
                .unwrap()
                .into_iter()
                .flat_map(|position| village_plan_chunk_edits(&plan, position).unwrap())
                .collect();
            let first = &plan.buildings[0];
            assert!(all_edits.contains(&(first.origin_x as i32, 64, first.origin_z as i32, wall)));
            assert!(all_edits.contains(&(first.origin_x as i32, 68, first.origin_z as i32, roof)));
            assert!(all_edits
                .iter()
                .any(|(_, y, _, block)| *y == 64 && *block == path));
        }
    }

    #[test]
    fn village_stamp_preflights_chunks_and_obstructions_before_editing() {
        let registry = base_game_village_registry();
        let plan = plan_village_region(
            &registry,
            0x0A11_CE55,
            0,
            0,
            VillageBiome::Plains,
            StructureTerrainSite {
                ground_y: 64,
                suitable: true,
            },
        )
        .unwrap();
        let mut partial_world = rustoria_world::World::new();
        partial_world.insert_chunk(rustoria_world::Chunk::new(ChunkPosition { x: 0, z: 0 }));
        assert!(matches!(
            stamp_village_plan(&mut partial_world, &plan),
            Err(VillageStampError::MissingChunk { .. })
        ));
        let first = &plan.buildings[0];
        assert_eq!(
            partial_world.get_block(first.origin_x as i32, 64, first.origin_z as i32),
            Some(Block::AIR)
        );

        let mut obstructed_world = world_with_village_chunks();
        obstructed_world
            .set_block_with_impact(
                first.origin_x as i32,
                65,
                first.origin_z as i32,
                Block::STONE,
            )
            .unwrap();
        assert_eq!(
            stamp_village_plan(&mut obstructed_world, &plan),
            Err(VillageStampError::SiteObstructed)
        );
        assert_eq!(
            obstructed_world.get_block(first.origin_x as i32, 64, first.origin_z as i32),
            Some(Block::AIR)
        );
    }

    #[test]
    fn village_planner_rejects_unsuitable_sites_and_extreme_regions() {
        let registry = base_game_village_registry();
        assert!(plan_village_region(
            &registry,
            5,
            0,
            0,
            VillageBiome::Plains,
            StructureTerrainSite {
                ground_y: 64,
                suitable: false,
            },
        )
        .is_none());
        assert!(plan_village_region(
            &registry,
            5,
            i64::MAX,
            0,
            VillageBiome::Plains,
            StructureTerrainSite {
                ground_y: 64,
                suitable: true,
            },
        )
        .is_none());
    }
    #[test]
    fn village_chunk_stamp_does_not_require_neighbor_chunks_and_is_retry_safe() {
        let registry = base_game_village_registry();
        let plan = plan_village_region(
            &registry,
            0x0A11_CE55,
            0,
            0,
            VillageBiome::Plains,
            StructureTerrainSite {
                ground_y: 64,
                suitable: true,
            },
        )
        .unwrap();
        let position = ChunkPosition { x: 0, z: 0 };
        let mut world = rustoria_world::World::new();
        world.insert_chunk(rustoria_world::Chunk::new(position));

        let first = stamp_village_plan_chunk(&mut world, &plan, position).unwrap();
        assert!(first.changed_blocks > 0);
        let second = stamp_village_plan_chunk(&mut world, &plan, position).unwrap();
        assert_eq!(second.changed_blocks, 0);
        assert_eq!(second.unchanged_blocks, first.changed_blocks);
    }

    #[test]
    fn village_chunk_edit_staging_is_bounded_stable_and_covers_the_full_plan() {
        let registry = base_game_village_registry();
        let plan = plan_village_region(
            &registry,
            0x0A11_CE55,
            -3,
            2,
            VillageBiome::Plains,
            StructureTerrainSite {
                ground_y: 64,
                suitable: true,
            },
        )
        .unwrap();
        let positions = village_plan_chunk_positions(&plan).unwrap();
        let mut staged = BTreeMap::new();
        for position in positions {
            let first = village_plan_chunk_edits(&plan, position).unwrap();
            let second = village_plan_chunk_edits(&plan, position).unwrap();
            assert_eq!(first, second);
            assert!(first
                .iter()
                .all(|(x, _, z, _)| { ChunkPosition::from_block(*x, *z) == position }));
            for (x, y, z, block) in first {
                assert!(staged.insert((x, y, z), block).is_none());
            }
        }
        assert!(!staged.is_empty());
        assert!(staged.len() <= MAX_VILLAGE_STAMP_EDITS);
    }
}
