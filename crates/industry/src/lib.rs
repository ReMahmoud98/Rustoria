//! Built-in industrial simulation systems for Rustoria.
//!
//! This crate is an optional extension of the base survival sandbox, not a
//! replacement for its exploration, building, farming, or combat loops.
#![forbid(unsafe_code)]

pub mod machines;
pub mod power;

pub use machines::{
    machine_definition, MachineDefinition, MachineKind, MachineRole, MachineRuntime,
    MachineStatus, MachineTickInput, MachineTickReport, MACHINE_DEFINITIONS,
};

pub use power::{
    PowerGrid, PowerGridError, PowerGridSnapshot, PowerNode, PowerNodeId, PowerNodeKind,
    PowerTickReport, PowerWire, MAX_POWER_NODES, MAX_POWER_WIRES, MAX_WIRE_LOSS_PERMILLE,
    POWER_TICKS_PER_SECOND,
};
