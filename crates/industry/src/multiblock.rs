//! Deterministic validation for built-in industrial multiblock structures.

use std::collections::BTreeSet;

use crate::MachineKind;

pub const MAX_MULTIBLOCK_PARTS: usize = 64;
pub const MAX_MULTIBLOCK_DIMENSION: u8 = 16;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    fn offset(self, offset: [i8; 3]) -> Self {
        Self {
            x: self.x + i32::from(offset[0]),
            y: self.y + i32::from(offset[1]),
            z: self.z + i32::from(offset[2]),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HorizontalFacing {
    North,
    East,
    South,
    West,
}

impl HorizontalFacing {
    fn rotate(self, offset: [i8; 3]) -> [i8; 3] {
        let [x, y, z] = offset;
        match self {
            Self::North => [x, y, z],
            Self::East => [-z, y, x],
            Self::South => [-x, y, -z],
            Self::West => [z, y, -x],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MultiblockPart {
    pub offset: [i8; 3],
    pub block_key: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MultiblockDefinition {
    pub machine: MachineKind,
    pub stable_key: &'static str,
    pub dimensions: [u8; 3],
    pub controller_offset: [i8; 3],
    pub controller_block_key: &'static str,
    pub parts: &'static [MultiblockPart],
}

pub trait BlockLookup {
    fn block_key_at(&self, position: BlockPos) -> Option<&str>;
}

/// Extends block lookup with the collision query used for overhead power wires.
pub trait WireWorld: BlockLookup {
    fn blocks_wire(&self, position: BlockPos) -> bool;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MultiblockError {
    InvalidDefinition,
    MissingOrMismatchedPart {
        position: BlockPos,
        expected_block_key: &'static str,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidatedMultiblock {
    pub machine: MachineKind,
    pub stable_key: &'static str,
    pub origin: BlockPos,
    pub facing: HorizontalFacing,
    pub controller_position: BlockPos,
    pub occupied_parts: Vec<BlockPos>,
}

const fn part(x: i8, y: i8, z: i8, block_key: &'static str) -> MultiblockPart {
    MultiblockPart {
        offset: [x, y, z],
        block_key,
    }
}

const ORE_CRUSHER_PARTS: [MultiblockPart; 9] = [
    part(0, 0, 0, "rustoria:ore_crusher"),
    part(-1, 0, 0, "rustoria:machine_casing"),
    part(1, 0, 0, "rustoria:machine_casing"),
    part(0, 0, -1, "rustoria:machine_casing"),
    part(0, 0, 1, "rustoria:machine_casing"),
    part(-1, 1, 0, "rustoria:machine_casing"),
    part(1, 1, 0, "rustoria:machine_casing"),
    part(0, 1, -1, "rustoria:machine_casing"),
    part(0, 1, 1, "rustoria:machine_casing"),
];

const METAL_PRESS_PARTS: [MultiblockPart; 9] = [
    part(0, 0, 0, "rustoria:metal_press"),
    part(-1, 0, 0, "rustoria:machine_casing"),
    part(1, 0, 0, "rustoria:machine_casing"),
    part(0, 0, -1, "rustoria:machine_casing"),
    part(0, 0, 1, "rustoria:machine_casing"),
    part(-1, 1, 0, "rustoria:steel_block"),
    part(1, 1, 0, "rustoria:steel_block"),
    part(0, 1, -1, "rustoria:machine_casing"),
    part(0, 1, 1, "rustoria:machine_casing"),
];

const ALLOY_SMELTER_PARTS: [MultiblockPart; 9] = [
    part(0, 0, 0, "rustoria:alloy_smelter"),
    part(-1, 0, 0, "rustoria:machine_casing"),
    part(1, 0, 0, "rustoria:machine_casing"),
    part(0, 0, -1, "rustoria:machine_casing"),
    part(0, 0, 1, "rustoria:machine_casing"),
    part(-1, 1, 0, "rustoria:steel_block"),
    part(1, 1, 0, "rustoria:steel_block"),
    part(0, 1, -1, "rustoria:steel_block"),
    part(0, 1, 1, "rustoria:steel_block"),
];

const COKE_KILN_PARTS: [MultiblockPart; 9] = [
    part(0, 0, 0, "rustoria:coke_kiln"),
    part(-1, 0, 0, "rustoria:stone"),
    part(1, 0, 0, "rustoria:stone"),
    part(0, 0, -1, "rustoria:stone"),
    part(0, 0, 1, "rustoria:stone"),
    part(-1, 1, 0, "rustoria:stone"),
    part(1, 1, 0, "rustoria:stone"),
    part(0, 1, -1, "rustoria:stone"),
    part(0, 1, 1, "rustoria:stone"),
];

const STEEL_FURNACE_PARTS: [MultiblockPart; 11] = [
    part(0, 0, 0, "rustoria:steel_furnace"),
    part(-1, 0, 0, "rustoria:machine_casing"),
    part(1, 0, 0, "rustoria:machine_casing"),
    part(0, 0, -1, "rustoria:machine_casing"),
    part(0, 0, 1, "rustoria:machine_casing"),
    part(-1, 1, 0, "rustoria:steel_block"),
    part(1, 1, 0, "rustoria:steel_block"),
    part(0, 1, -1, "rustoria:steel_block"),
    part(0, 1, 1, "rustoria:steel_block"),
    part(-1, 2, 0, "rustoria:machine_casing"),
    part(1, 2, 0, "rustoria:machine_casing"),
];

pub const MULTIBLOCK_DEFINITIONS: [MultiblockDefinition; 5] = [
    MultiblockDefinition {
        machine: MachineKind::OreCrusher,
        stable_key: "rustoria:ore_crusher_multiblock",
        dimensions: [3, 2, 3],
        controller_offset: [0, 0, 0],
        controller_block_key: "rustoria:ore_crusher",
        parts: &ORE_CRUSHER_PARTS,
    },
    MultiblockDefinition {
        machine: MachineKind::MetalPress,
        stable_key: "rustoria:metal_press_multiblock",
        dimensions: [3, 2, 3],
        controller_offset: [0, 0, 0],
        controller_block_key: "rustoria:metal_press",
        parts: &METAL_PRESS_PARTS,
    },
    MultiblockDefinition {
        machine: MachineKind::AlloySmelter,
        stable_key: "rustoria:alloy_smelter_multiblock",
        dimensions: [3, 2, 3],
        controller_offset: [0, 0, 0],
        controller_block_key: "rustoria:alloy_smelter",
        parts: &ALLOY_SMELTER_PARTS,
    },
    MultiblockDefinition {
        machine: MachineKind::CokeKiln,
        stable_key: "rustoria:coke_kiln_multiblock",
        dimensions: [3, 2, 3],
        controller_offset: [0, 0, 0],
        controller_block_key: "rustoria:coke_kiln",
        parts: &COKE_KILN_PARTS,
    },
    MultiblockDefinition {
        machine: MachineKind::SteelFurnace,
        stable_key: "rustoria:steel_furnace_multiblock",
        dimensions: [3, 3, 3],
        controller_offset: [0, 0, 0],
        controller_block_key: "rustoria:steel_furnace",
        parts: &STEEL_FURNACE_PARTS,
    },
];

pub fn multiblock_definition(kind: MachineKind) -> Option<&'static MultiblockDefinition> {
    MULTIBLOCK_DEFINITIONS
        .iter()
        .find(|definition| definition.machine == kind)
}

pub fn validate_machine_multiblock<L: BlockLookup + ?Sized>(
    kind: MachineKind,
    origin: BlockPos,
    facing: HorizontalFacing,
    world: &L,
) -> Result<ValidatedMultiblock, MultiblockError> {
    let definition = multiblock_definition(kind).ok_or(MultiblockError::InvalidDefinition)?;
    validate_multiblock(definition, origin, facing, world)
}

pub fn validate_multiblock<L: BlockLookup + ?Sized>(
    definition: &'static MultiblockDefinition,
    origin: BlockPos,
    facing: HorizontalFacing,
    world: &L,
) -> Result<ValidatedMultiblock, MultiblockError> {
    if definition.parts.is_empty()
        || definition.parts.len() > MAX_MULTIBLOCK_PARTS
        || definition
            .dimensions
            .iter()
            .any(|dimension| *dimension == 0 || *dimension > MAX_MULTIBLOCK_DIMENSION)
        || !definition.stable_key.starts_with("rustoria:")
        || !definition.controller_block_key.starts_with("rustoria:")
    {
        return Err(MultiblockError::InvalidDefinition);
    }

    let mut offsets = BTreeSet::new();
    let mut controller_count = 0;
    let mut occupied_parts = Vec::with_capacity(definition.parts.len());
    for required in definition.parts {
        if !required.block_key.starts_with("rustoria:")
            || !offsets.insert(required.offset)
            || i16::from(required.offset[0]).abs() > i16::from(definition.dimensions[0] / 2)
            || required.offset[1] < 0
            || required.offset[1] >= i8::try_from(definition.dimensions[1]).unwrap_or(i8::MAX)
            || i16::from(required.offset[2]).abs() > i16::from(definition.dimensions[2] / 2)
        {
            return Err(MultiblockError::InvalidDefinition);
        }
        if required.offset == definition.controller_offset
            && required.block_key == definition.controller_block_key
        {
            controller_count += 1;
        }
        let world_offset = facing.rotate(required.offset);
        let position = origin.offset(world_offset);
        if world.block_key_at(position) != Some(required.block_key) {
            return Err(MultiblockError::MissingOrMismatchedPart {
                position,
                expected_block_key: required.block_key,
            });
        }
        occupied_parts.push(position);
    }
    if controller_count != 1 {
        return Err(MultiblockError::InvalidDefinition);
    }
    Ok(ValidatedMultiblock {
        machine: definition.machine,
        stable_key: definition.stable_key,
        origin,
        facing,
        controller_position: origin.offset(facing.rotate(definition.controller_offset)),
        occupied_parts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct TestWorld(BTreeMap<BlockPos, &'static str>);

    impl BlockLookup for TestWorld {
        fn block_key_at(&self, position: BlockPos) -> Option<&str> {
            self.0.get(&position).copied()
        }
    }

    fn filled_world(
        definition: &MultiblockDefinition,
        origin: BlockPos,
        facing: HorizontalFacing,
    ) -> TestWorld {
        let mut world = TestWorld::default();
        for required in definition.parts {
            world.0.insert(
                origin.offset(facing.rotate(required.offset)),
                required.block_key,
            );
        }
        world
    }

    #[test]
    fn every_multiblock_has_bounded_unique_parts_and_one_controller() {
        for definition in MULTIBLOCK_DEFINITIONS {
            assert!(!definition.parts.is_empty());
            assert!(definition.parts.len() <= MAX_MULTIBLOCK_PARTS);
            let mut offsets = BTreeSet::new();
            assert!(definition
                .parts
                .iter()
                .all(|part| offsets.insert(part.offset)));
            assert_eq!(
                definition
                    .parts
                    .iter()
                    .filter(|part| {
                        part.offset == definition.controller_offset
                            && part.block_key == definition.controller_block_key
                    })
                    .count(),
                1
            );
        }
    }

    #[test]
    fn coke_kiln_validates_against_a_complete_stone_shell() {
        let definition = multiblock_definition(MachineKind::CokeKiln).unwrap();
        let origin = BlockPos::new(12, 64, -8);
        let world = filled_world(definition, origin, HorizontalFacing::North);
        let validated =
            validate_multiblock(definition, origin, HorizontalFacing::North, &world).unwrap();
        assert_eq!(validated.machine, MachineKind::CokeKiln);
        assert_eq!(validated.controller_position, origin);
        assert_eq!(validated.occupied_parts.len(), 9);
    }

    #[test]
    fn missing_or_wrong_part_rejects_the_whole_structure() {
        let definition = multiblock_definition(MachineKind::OreCrusher).unwrap();
        let origin = BlockPos::new(0, 20, 0);
        let mut world = filled_world(definition, origin, HorizontalFacing::North);
        world.0.remove(&BlockPos::new(1, 20, 0));
        assert_eq!(
            validate_multiblock(definition, origin, HorizontalFacing::North, &world),
            Err(MultiblockError::MissingOrMismatchedPart {
                position: BlockPos::new(1, 20, 0),
                expected_block_key: "rustoria:machine_casing",
            })
        );
    }

    #[test]
    fn facing_rotates_the_complete_structure_without_changing_its_parts() {
        let definition = multiblock_definition(MachineKind::CokeKiln).unwrap();
        let origin = BlockPos::new(4, 30, 9);
        let world = filled_world(definition, origin, HorizontalFacing::East);
        let validated =
            validate_multiblock(definition, origin, HorizontalFacing::East, &world).unwrap();
        assert!(validated.occupied_parts.contains(&BlockPos::new(4, 30, 10)));
        assert_eq!(validated.controller_position, origin);
    }

    #[test]
    fn non_multiblock_machines_do_not_claim_a_structure_pattern() {
        assert!(multiblock_definition(MachineKind::WaterWheel).is_none());
        assert!(multiblock_definition(MachineKind::WindRotor).is_none());
        assert!(multiblock_definition(MachineKind::CapacitorBank).is_none());
    }
}
