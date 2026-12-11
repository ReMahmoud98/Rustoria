//! Built-in industrial simulation systems for Rustoria.
//!
//! This crate is an optional extension of the base survival sandbox, not a
//! replacement for its exploration, building, farming, or combat loops.
#![forbid(unsafe_code)]

pub mod conveyor;
pub mod fluids;
pub mod machines;
pub mod power;

pub use conveyor::{
    ConveyorBelt, ConveyorError, ConveyorStack, CONVEYOR_END_POSITION, MAX_CONVEYOR_STACKS,
    MAX_CONVEYOR_STACK_SIZE,
};
pub use fluids::{
    FluidKind, FluidNetwork, FluidNetworkError, FluidPipe, FluidTank, FluidTankId, FluidTickReport,
    FluidTransferRequest, MAX_FLUID_PIPES, MAX_FLUID_REQUESTS_PER_TICK, MAX_FLUID_TANKS,
};
pub use machines::{
    machine_definition, machine_recipe, MachineDefinition, MachineIngredient, MachineKind,
    MachineRecipeDefinition, MachineRole, MachineRuntime, MachineStatus, MachineTickInput,
    MachineTickReport, MACHINE_DEFINITIONS, MACHINE_RECIPES,
};

pub use power::{
    PowerGrid, PowerGridError, PowerGridSnapshot, PowerNode, PowerNodeId, PowerNodeKind,
    PowerTickReport, PowerWire, MAX_POWER_NODES, MAX_POWER_WIRES, MAX_WIRE_LOSS_PERMILLE,
    POWER_TICKS_PER_SECOND,
};
