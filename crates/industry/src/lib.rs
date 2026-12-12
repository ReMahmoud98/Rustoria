//! Built-in industrial simulation systems for Rustoria.
//!
//! This crate is an optional extension of the base survival sandbox, not a
//! replacement for its exploration, building, farming, or combat loops.
#![forbid(unsafe_code)]

pub mod conveyor;
pub mod fluids;
pub mod handbook;
pub mod machines;
pub mod multiblock;
pub mod power;
pub mod units;

pub use conveyor::{
    ConveyorBelt, ConveyorBeltSnapshot, ConveyorError, ConveyorStack, CONVEYOR_END_POSITION,
    MAX_CONVEYOR_STACKS,
    MAX_CONVEYOR_STACK_SIZE,
};
pub use fluids::{
    FluidFlowDirection, FluidKind, FluidNetwork, FluidNetworkError, FluidNetworkSnapshot,
    FluidPipe, FluidTank, FluidTankId, FluidTickReport, FluidTransferRequest, MAX_FLUID_PIPES,
    MAX_FLUID_REQUESTS_PER_TICK, MAX_FLUID_TANKS,
};
pub use handbook::{
    handbook_build_guide, handbook_catalogue_is_complete, handbook_entries, handbook_entry,
    handbook_layer, handbook_layer_facing, handbook_machine_page, handbook_power_diagram,
    handbook_recipe, handbook_recipes, handbook_structure, handbook_topic, handbook_topics,
    HandbookBuildGuide, HandbookBuildKind, HandbookCategory, HandbookCell, HandbookEntry,
    HandbookError, HandbookMachinePage, HandbookPowerConnection, HandbookPowerDiagram,
    HandbookPowerNode, HandbookPowerNodeKind, HandbookState, HandbookTopic, HandbookTopicEntry,
};
pub use machines::{
    generator_definition, machine_definition, machine_recipe, machine_recipes, storage_definition,
    validate_machine_catalogue, GeneratorDefinition, GeneratorOperatingInput, GeneratorSource,
    GeneratorTier, MachineCatalogueIssue, MachineDefinition, MachineIngredient, MachineKind,
    MachineRecipeDefinition, MachineRole, MachineRuntime, MachineRuntimeSnapshot, MachineStatus,
    MachineTickInput, MachineTickReport, StorageDefinition, GENERATOR_DEFINITIONS,
    MACHINE_DEFINITIONS, MACHINE_RECIPES, STORAGE_DEFINITIONS,
};
pub use multiblock::{
    multiblock_definition, validate_machine_multiblock, validate_multiblock, BlockLookup, BlockPos,
    HorizontalFacing, MultiblockDefinition, MultiblockError, MultiblockPart, ValidatedMultiblock,
    WireWorld, MAX_MULTIBLOCK_DIMENSION, MAX_MULTIBLOCK_PARTS, MULTIBLOCK_DEFINITIONS,
};
pub use power::{
    BatteryPowerState, PowerGrid, PowerGridError, PowerGridSnapshot, PowerNode, PowerNodeId,
    PowerNodeKind, PowerTickReport, PowerWire, MAX_POWER_NODES, MAX_POWER_WIRES,
    MAX_WIRE_LOSS_PERMILLE, POWER_TICKS_PER_SECOND,
};
pub use units::{EnergyWattTicks, PowerWatts};
