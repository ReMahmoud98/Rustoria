//! Deterministic, region-based structure placement planning.
//!
//! The planner chooses one bounded structure anchor per 128-block region.
//! Terrain generation supplies the environment and a validated terrain site;
//! chunk generators can then request the same plan from any chunk without
//! depending on generation order.

use rustoria_content_registry::{AdventureRegistry, ContentKey, StructureEnvironment};
use rustoria_world::CHUNK_HEIGHT;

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
        .filter(|entry| entry.max_footprint[0] <= MAX_PLANNED_STRUCTURE_FOOTPRINT
            && entry.max_footprint[1] <= MAX_PLANNED_STRUCTURE_FOOTPRINT)
        .collect();
    candidates.sort_by(|a, b| a.key.cmp(&b.key));
    let total_weight: u64 = candidates
        .iter()
        .map(|entry| u64::from(entry.placement_weight_permille))
        .sum();
    if total_weight == 0 { return None; }

    let seed = mix64(
        world_seed
            ^ (region_x as u64).rotate_left(17)
            ^ (region_z as u64).rotate_left(41)
            ^ environment_tag(environment),
    );
    let mut roll = seed % total_weight;
    let chosen = candidates.into_iter().find(|entry| {
        let weight = u64::from(entry.placement_weight_permille);
        if roll < weight { true } else { roll -= weight; false }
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
