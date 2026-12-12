//! Fixed-tick owner for Rustoria's built-in industrial simulation.
//!
//! Power, fluids, machines, and conveyor lanes are coordinated here. Player
//! inventory commits remain owned by the existing gameplay/content systems.

use std::collections::{BTreeMap, BTreeSet};

use rustoria_content_registry::ContentKey;
use rustoria_industry::{
    generator_definition, machine_definition, machine_recipe, machine_recipes, storage_definition,
    validate_machine_multiblock, BatteryPowerState, BlockLookup, BlockPos, ConveyorBelt,
    ConveyorBeltSnapshot, ConveyorError, ConveyorStack, EnergyWattTicks, FluidKind, FluidNetwork,
    FluidNetworkError, FluidTankId, FluidTickReport, GeneratorOperatingInput, GeneratorTier,
    HorizontalFacing, MachineKind, MachineRuntime, MachineRuntimeSnapshot, MachineStatus,
    MachineTickInput, MultiblockError, PowerGrid, PowerGridError, PowerGridSnapshot, PowerNodeId,
    PowerTickReport, WireWorld, MAX_CONVEYOR_STACKS, MAX_CONVEYOR_STACK_SIZE,
};

pub const MAX_INDUSTRIAL_MACHINES: usize = 64;
pub const MAX_CONVEYOR_LANES: usize = 16;
pub const MAX_POWER_POLES: usize = 128;
pub const MAX_WIRE_SPAN_BLOCKS: u16 = 16;
pub const MAX_PENDING_CONVEYOR_OUTPUTS: usize = MAX_CONVEYOR_LANES * MAX_CONVEYOR_STACKS;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct MachineInstanceId(pub u32);

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ConveyorLaneId(pub u32);

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PowerPoleId(pub u32);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PowerEndpoint {
    Machine(MachineInstanceId),
    Pole(PowerPoleId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IndustrialError {
    MachineLimitReached,
    ConveyorLimitReached,
    UnknownMachine,
    UnknownConveyor,
    InvalidRecipe,
    RequiresMultiblockValidation,
    InvalidStructure(MultiblockError),
    MachineHasNoPowerPort,
    MachineIsNotConveyorDrive,
    InvalidPump,
    InvalidFluidPumpOrder,
    PowerPoleLimitReached,
    DuplicatePowerPolePosition,
    UnknownPowerPole,
    InvalidPowerPolePlacement,
    InvalidMachinePlacement,
    EndpointHasNoPosition,
    SamePowerEndpoint,
    WireSpanExceeded,
    WireObstructed,
    Power(PowerGridError),
    Fluid(FluidNetworkError),
    Conveyor(ConveyorError),
    InvalidSnapshot,
}

impl From<PowerGridError> for IndustrialError {
    fn from(error: PowerGridError) -> Self {
        Self::Power(error)
    }
}

impl From<FluidNetworkError> for IndustrialError {
    fn from(error: FluidNetworkError) -> Self {
        Self::Fluid(error)
    }
}

impl From<ConveyorError> for IndustrialError {
    fn from(error: ConveyorError) -> Self {
        Self::Conveyor(error)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MachineWorkOrder {
    pub recipe_key: &'static str,
    pub has_required_inputs: bool,
    pub has_output_space: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FluidPumpOrder {
    pub source: FluidTankId,
    pub destination: FluidTankId,
    pub amount_mb: u32,
    pub priority: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MachineCompletion {
    pub machine: MachineInstanceId,
    pub recipe_key: &'static str,
    pub output_item: &'static str,
    pub output_count: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConveyorOutput {
    pub lane: ConveyorLaneId,
    pub stack: ConveyorStack,
}

/// Lifetime energy totals for this industrial simulation, accumulated in
/// exact fixed-tick units and convertible to Wh/kWh for display.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IndustrialEnergyTotals {
    pub generated: EnergyWattTicks,
    pub available_generation: EnergyWattTicks,
    pub curtailed_generation: EnergyWattTicks,
    pub delivered_to_consumers: EnergyWattTicks,
    pub battery_discharged: EnergyWattTicks,
    pub battery_charged: EnergyWattTicks,
    pub wire_losses: EnergyWattTicks,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IndustrialTickReport {
    pub tick: u64,
    pub power: PowerTickReport,
    pub energy_totals: IndustrialEnergyTotals,
    pub fluids: FluidTickReport,
    pub completed_machine_batches: u16,
    pub conveyor_outputs_this_tick: u16,
    pub powered_pumps: u16,
    pub unpowered_pumps: u16,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GeneratorEnergyTotals {
    pub available: EnergyWattTicks,
    pub generated: EnergyWattTicks,
    pub curtailed: EnergyWattTicks,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StorageEnergyTotals {
    pub charged: EnergyWattTicks,
    pub discharged: EnergyWattTicks,
}

/// Configured demand and most-recent-tick delivery for a powered machine.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MachinePowerState {
    pub demand_per_tick: u32,
    pub priority: u8,
    pub received_last_tick: u64,
    pub unmet_last_tick: u64,
    pub is_fully_powered: bool,
    /// Delivered share of configured demand, from 0 to 1000 permille.
    /// A zero-demand consumer is considered fully supplied.
    pub power_ratio_permille: u16,
}

#[derive(Clone, Debug)]
struct MachineInstance {
    runtime: MachineRuntime,
    position: Option<BlockPos>,
    power_node: Option<PowerNodeId>,
    work_order: Option<MachineWorkOrder>,
    generator_tier: GeneratorTier,
    generator_input: GeneratorOperatingInput,
    generator_enabled: bool,
    generator_output_limit_per_tick: u32,
    generator_energy_total: EnergyWattTicks,
    generator_available_energy_total: EnergyWattTicks,
    generator_curtailed_energy_total: EnergyWattTicks,
    storage_energy_totals: StorageEnergyTotals,
}

#[derive(Clone, Debug)]
struct ConveyorLane {
    drive: MachineInstanceId,
    belt: ConveyorBelt,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct PowerPoleInstance {
    position: BlockPos,
    power_node: PowerNodeId,
}

/// Versioned aggregate snapshot of all authoritative industrial state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndustrialSimulationSnapshot {
    pub version: u16,
    pub power: PowerGridSnapshot,
    pub fluids: rustoria_industry::FluidNetworkSnapshot,
    pub machines: Vec<MachineInstanceSnapshot>,
    pub conveyors: Vec<ConveyorLaneSnapshot>,
    pub power_poles: Vec<PowerPoleSnapshot>,
    pub fluid_pumps: Vec<(MachineInstanceId, FluidPumpOrder)>,
    pub pending_machine_completions: Vec<MachineCompletion>,
    pub pending_conveyor_outputs: Vec<ConveyorOutput>,
    pub next_machine_id: u32,
    pub next_conveyor_id: u32,
    pub next_power_pole_id: u32,
    pub tick: u64,
    pub energy_totals: IndustrialEnergyTotals,
}
pub const INDUSTRIAL_SNAPSHOT_VERSION: u16 = 1;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MachineInstanceSnapshot {
    pub id: MachineInstanceId,
    pub runtime: MachineRuntimeSnapshot,
    pub position: Option<BlockPos>,
    pub power_node: Option<PowerNodeId>,
    pub work_order: Option<MachineWorkOrder>,
    pub generator_tier: GeneratorTier,
    pub generator_input: GeneratorOperatingInput,
    pub generator_enabled: bool,
    pub generator_output_limit_per_tick: u32,
    pub generator_energy_total: EnergyWattTicks,
    pub generator_available_energy_total: EnergyWattTicks,
    pub generator_curtailed_energy_total: EnergyWattTicks,
    pub storage_energy_totals: StorageEnergyTotals,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConveyorLaneSnapshot {
    pub id: ConveyorLaneId,
    pub drive: MachineInstanceId,
    pub belt: ConveyorBeltSnapshot,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PowerPoleSnapshot {
    pub id: PowerPoleId,
    pub position: BlockPos,
    pub power_node: PowerNodeId,
}

#[derive(Clone, Debug, Default)]
pub struct IndustrialSimulation {
    power: PowerGrid,
    fluids: FluidNetwork,
    machines: BTreeMap<MachineInstanceId, MachineInstance>,
    conveyors: BTreeMap<ConveyorLaneId, ConveyorLane>,
    power_poles: BTreeMap<PowerPoleId, PowerPoleInstance>,
    fluid_pumps: BTreeMap<MachineInstanceId, FluidPumpOrder>,
    pending_machine_completions: Vec<MachineCompletion>,
    pending_conveyor_outputs: Vec<ConveyorOutput>,
    next_machine_id: u32,
    next_conveyor_id: u32,
    next_power_pole_id: u32,
    tick: u64,
    energy_totals: IndustrialEnergyTotals,
}

impl IndustrialSimulation {
    /// Captures every industrial subsystem and queued output in stable ID order.
    pub fn snapshot(&self) -> IndustrialSimulationSnapshot {
        IndustrialSimulationSnapshot {
            version: INDUSTRIAL_SNAPSHOT_VERSION,
            power: self.power.snapshot(),
            fluids: self.fluids.snapshot(),
            machines: self
                .machines
                .iter()
                .map(|(id, v)| MachineInstanceSnapshot {
                    id: *id,
                    runtime: v.runtime.snapshot(),
                    position: v.position,
                    power_node: v.power_node,
                    work_order: v.work_order,
                    generator_tier: v.generator_tier,
                    generator_input: v.generator_input,
                    generator_enabled: v.generator_enabled,
                    generator_output_limit_per_tick: v.generator_output_limit_per_tick,
                    generator_energy_total: v.generator_energy_total,
                    generator_available_energy_total: v.generator_available_energy_total,
                    generator_curtailed_energy_total: v.generator_curtailed_energy_total,
                    storage_energy_totals: v.storage_energy_totals,
                })
                .collect(),
            conveyors: self
                .conveyors
                .iter()
                .map(|(id, v)| ConveyorLaneSnapshot {
                    id: *id,
                    drive: v.drive,
                    belt: v.belt.snapshot(),
                })
                .collect(),
            power_poles: self
                .power_poles
                .iter()
                .map(|(id, v)| PowerPoleSnapshot {
                    id: *id,
                    position: v.position,
                    power_node: v.power_node,
                })
                .collect(),
            fluid_pumps: self.fluid_pumps.iter().map(|(id, v)| (*id, *v)).collect(),
            pending_machine_completions: self.pending_machine_completions.clone(),
            pending_conveyor_outputs: self.pending_conveyor_outputs.clone(),
            next_machine_id: self.next_machine_id,
            next_conveyor_id: self.next_conveyor_id,
            next_power_pole_id: self.next_power_pole_id,
            tick: self.tick,
            energy_totals: self.energy_totals,
        }
    }

    /// Restores a snapshot only when all cross-system IDs and queued outputs agree.
    pub fn from_snapshot(s: IndustrialSimulationSnapshot) -> Result<Self, IndustrialError> {
        if s.version != INDUSTRIAL_SNAPSHOT_VERSION
            || s.machines.len() > MAX_INDUSTRIAL_MACHINES
            || s.conveyors.len() > MAX_CONVEYOR_LANES
            || s.power_poles.len() > MAX_POWER_POLES
            || s.pending_machine_completions.len() > MAX_INDUSTRIAL_MACHINES
            || s.pending_conveyor_outputs.len() > MAX_PENDING_CONVEYOR_OUTPUTS
        {
            return Err(IndustrialError::InvalidSnapshot);
        }

        let power = PowerGrid::from_snapshot(s.power)?;
        let fluids = FluidNetwork::from_snapshot(s.fluids)?;
        let mut machines = BTreeMap::new();
        let mut nodes = BTreeSet::new();
        let mut max_machine = None;
        for v in s.machines {
            let runtime =
                MachineRuntime::from_snapshot(v.runtime).ok_or(IndustrialError::InvalidSnapshot)?;
            let def = machine_definition(runtime.kind());
            if v.generator_input.water_flow_permille > 1000
                || v.generator_input.wind_strength_permille > 1000
                || v.work_order.is_some_and(|o| {
                    machine_recipe(o.recipe_key).map_or(true, |r| r.machine != runtime.kind())
                })
            {
                return Err(IndustrialError::InvalidSnapshot);
            }
            match (def.role, v.power_node) {
                (rustoria_industry::MachineRole::Generator, Some(n))
                    if generator_definition(runtime.kind()).is_some() =>
                {
                    if power.node(n).is_none() || !nodes.insert(n) {
                        return Err(IndustrialError::InvalidSnapshot);
                    }
                }
                (rustoria_industry::MachineRole::Storage, Some(n))
                    if storage_definition(runtime.kind()).is_some() =>
                {
                    if power.node(n).is_none() || !nodes.insert(n) {
                        return Err(IndustrialError::InvalidSnapshot);
                    }
                }
                (_, Some(n)) if def.power_demand_per_tick > 0 => {
                    if power.node(n).is_none() || !nodes.insert(n) {
                        return Err(IndustrialError::InvalidSnapshot);
                    }
                }
                (_, None)
                    if def.role != rustoria_industry::MachineRole::Generator
                        && def.role != rustoria_industry::MachineRole::Storage
                        && def.power_demand_per_tick == 0 => {}
                _ => return Err(IndustrialError::InvalidSnapshot),
            }
            if generator_definition(runtime.kind()).is_none()
                && (v.generator_input != GeneratorOperatingInput::default()
                    || v.generator_output_limit_per_tick != 0
                    || v.generator_energy_total != EnergyWattTicks::ZERO
                    || v.generator_available_energy_total != EnergyWattTicks::ZERO
                    || v.generator_curtailed_energy_total != EnergyWattTicks::ZERO)
            {
                return Err(IndustrialError::InvalidSnapshot);
            }
            if storage_definition(runtime.kind()).is_none()
                && v.storage_energy_totals != StorageEnergyTotals::default()
            {
                return Err(IndustrialError::InvalidSnapshot);
            }
            max_machine = Some(max_machine.map_or(v.id.0, |m: u32| m.max(v.id.0)));
            let instance = MachineInstance {
                runtime,
                position: v.position,
                power_node: v.power_node,
                work_order: v.work_order,
                generator_tier: v.generator_tier,
                generator_input: v.generator_input,
                generator_enabled: v.generator_enabled,
                generator_output_limit_per_tick: v.generator_output_limit_per_tick,
                generator_energy_total: v.generator_energy_total,
                generator_available_energy_total: v.generator_available_energy_total,
                generator_curtailed_energy_total: v.generator_curtailed_energy_total,
                storage_energy_totals: v.storage_energy_totals,
            };
            if machines.insert(v.id, instance).is_some() {
                return Err(IndustrialError::InvalidSnapshot);
            }
        }
        if max_machine.is_some_and(|m| s.next_machine_id <= m) {
            return Err(IndustrialError::InvalidSnapshot);
        }

        let mut conveyors = BTreeMap::new();
        let mut max_conveyor = None;
        for v in s.conveyors {
            if machines.get(&v.drive).map_or(true, |m| {
                m.runtime.kind() != MachineKind::ConveyorDrive || m.power_node.is_none()
            }) {
                return Err(IndustrialError::InvalidSnapshot);
            }
            let belt = ConveyorBelt::from_snapshot(v.belt)
                .map_err(|_| IndustrialError::InvalidSnapshot)?;
            max_conveyor = Some(max_conveyor.map_or(v.id.0, |m: u32| m.max(v.id.0)));
            if conveyors
                .insert(
                    v.id,
                    ConveyorLane {
                        drive: v.drive,
                        belt,
                    },
                )
                .is_some()
            {
                return Err(IndustrialError::InvalidSnapshot);
            }
        }
        if max_conveyor.is_some_and(|m| s.next_conveyor_id <= m) {
            return Err(IndustrialError::InvalidSnapshot);
        }

        let mut power_poles = BTreeMap::new();
        let mut positions = BTreeSet::new();
        let mut max_pole = None;
        for v in s.power_poles {
            if power.node(v.power_node).is_none()
                || !nodes.insert(v.power_node)
                || !positions.insert(v.position)
            {
                return Err(IndustrialError::InvalidSnapshot);
            }
            max_pole = Some(max_pole.map_or(v.id.0, |m: u32| m.max(v.id.0)));
            if power_poles
                .insert(
                    v.id,
                    PowerPoleInstance {
                        position: v.position,
                        power_node: v.power_node,
                    },
                )
                .is_some()
            {
                return Err(IndustrialError::InvalidSnapshot);
            }
        }
        if max_pole.is_some_and(|m| s.next_power_pole_id <= m)
            || nodes.len() != power.snapshot().nodes.len()
        {
            return Err(IndustrialError::InvalidSnapshot);
        }

        let mut fluid_pumps = BTreeMap::new();
        for (id, order) in s.fluid_pumps {
            if machines.get(&id).map_or(true, |m| {
                m.runtime.kind() != MachineKind::WaterPump || m.power_node.is_none()
            }) || order.source == order.destination
                || order.amount_mb == 0
                || fluids.tank(order.source).is_none()
                || fluids.tank(order.destination).is_none()
                || fluid_pumps.insert(id, order).is_some()
            {
                return Err(IndustrialError::InvalidSnapshot);
            }
        }

        let mut completed = BTreeSet::new();
        for v in &s.pending_machine_completions {
            let Some(m) = machines.get(&v.machine) else {
                return Err(IndustrialError::InvalidSnapshot);
            };
            let Some(recipe) = machine_recipe(v.recipe_key) else {
                return Err(IndustrialError::InvalidSnapshot);
            };
            if recipe.machine != m.runtime.kind()
                || recipe.output_item != v.output_item
                || recipe.output_count != v.output_count
                || !m.runtime.snapshot().pending_output
                || !completed.insert(v.machine)
            {
                return Err(IndustrialError::InvalidSnapshot);
            }
        }
        for v in &s.pending_conveyor_outputs {
            if !conveyors.contains_key(&v.lane)
                || v.stack.count == 0
                || v.stack.count > MAX_CONVEYOR_STACK_SIZE
                || v.stack.position_milli >= rustoria_industry::CONVEYOR_END_POSITION
            {
                return Err(IndustrialError::InvalidSnapshot);
            }
        }

        Ok(Self {
            power,
            fluids,
            machines,
            conveyors,
            power_poles,
            fluid_pumps,
            pending_machine_completions: s.pending_machine_completions,
            pending_conveyor_outputs: s.pending_conveyor_outputs,
            next_machine_id: s.next_machine_id,
            next_conveyor_id: s.next_conveyor_id,
            next_power_pole_id: s.next_power_pole_id,
            tick: s.tick,
            energy_totals: s.energy_totals,
        })
    }

    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a single-block machine. Multiblock machines must use
    /// register_machine_with_structure so incomplete builds cannot operate.
    #[cfg(test)]
    pub(crate) fn register_machine(
        &mut self,
        kind: MachineKind,
    ) -> Result<MachineInstanceId, IndustrialError> {
        if rustoria_industry::multiblock_definition(kind).is_some() {
            return Err(IndustrialError::RequiresMultiblockValidation);
        }
        self.register_machine_unchecked(kind)
    }

    pub fn register_machine_with_structure<L: BlockLookup + ?Sized>(
        &mut self,
        kind: MachineKind,
        origin: BlockPos,
        facing: HorizontalFacing,
        world: &L,
    ) -> Result<MachineInstanceId, IndustrialError> {
        let validated = validate_machine_multiblock(kind, origin, facing, world)
            .map_err(IndustrialError::InvalidStructure)?;
        self.register_machine_unchecked_at(kind, Some(validated.controller_position))
    }

    pub fn register_machine_at<L: BlockLookup + ?Sized>(
        &mut self,
        kind: MachineKind,
        position: BlockPos,
        world: &L,
    ) -> Result<MachineInstanceId, IndustrialError> {
        if rustoria_industry::multiblock_definition(kind).is_some() {
            return Err(IndustrialError::RequiresMultiblockValidation);
        }
        if world.block_key_at(position) != Some(machine_definition(kind).stable_key) {
            return Err(IndustrialError::InvalidMachinePlacement);
        }
        self.register_machine_unchecked_at(kind, Some(position))
    }

    #[cfg(test)]
    fn register_machine_unchecked(
        &mut self,
        kind: MachineKind,
    ) -> Result<MachineInstanceId, IndustrialError> {
        self.register_machine_unchecked_at(kind, None)
    }

    fn register_machine_unchecked_at(
        &mut self,
        kind: MachineKind,
        position: Option<BlockPos>,
    ) -> Result<MachineInstanceId, IndustrialError> {
        if self.machines.len() >= MAX_INDUSTRIAL_MACHINES {
            return Err(IndustrialError::MachineLimitReached);
        }
        let definition = machine_definition(kind);
        let power_node = match definition.role {
            rustoria_industry::MachineRole::Generator => {
                let generator = generator_definition(kind).ok_or(IndustrialError::InvalidRecipe)?;
                Some(self.power.add_generator(generator.max_output_per_tick)?)
            }
            rustoria_industry::MachineRole::Storage => {
                let storage = storage_definition(kind).ok_or(IndustrialError::InvalidRecipe)?;
                Some(self.power.add_battery(
                    storage.capacity,
                    0,
                    storage.max_charge_per_tick,
                    storage.max_discharge_per_tick,
                    true,
                )?)
            }
            _ if definition.power_demand_per_tick > 0 => Some(
                self.power
                    .add_consumer(definition.power_demand_per_tick, definition.power_priority)?,
            ),
            _ => None,
        };
        let id = MachineInstanceId(self.next_machine_id);
        self.next_machine_id = self.next_machine_id.saturating_add(1);
        self.machines.insert(
            id,
            MachineInstance {
                runtime: MachineRuntime::new(kind),
                position,
                power_node,
                work_order: None,
                generator_tier: GeneratorTier::Basic,
                generator_input: GeneratorOperatingInput::default(),
                generator_enabled: true,
                generator_output_limit_per_tick: generator_definition(kind)
                    .map(|generator| generator.max_output_per_tick)
                    .unwrap_or(0),
                generator_energy_total: EnergyWattTicks::ZERO,
                generator_available_energy_total: EnergyWattTicks::ZERO,
                generator_curtailed_energy_total: EnergyWattTicks::ZERO,
                storage_energy_totals: StorageEnergyTotals::default(),
            },
        );
        Ok(id)
    }

    /// Selects a built-in generator upgrade tier. Higher tiers increase the
    /// rated output but do not bypass the generator's environmental input.
    pub fn set_generator_tier(
        &mut self,
        machine: MachineInstanceId,
        tier: GeneratorTier,
    ) -> Result<(), IndustrialError> {
        let instance = self
            .machines
            .get_mut(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if generator_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        instance.generator_tier = tier;
        Ok(())
    }

    /// Caps generator output in watts for each fixed tick. Zero pauses production
    /// without changing the enabled state, tier, or sampled environmental input.
    pub fn set_generator_output_limit(
        &mut self,
        machine: MachineInstanceId,
        max_output_per_tick: u32,
    ) -> Result<(), IndustrialError> {
        let instance = self
            .machines
            .get_mut(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if generator_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        instance.generator_output_limit_per_tick = max_output_per_tick;
        Ok(())
    }

    /// Returns the configured output ceiling for a built-in generator.
    pub fn generator_output_limit(
        &self,
        machine: MachineInstanceId,
    ) -> Result<u32, IndustrialError> {
        let instance = self
            .machines
            .get(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if generator_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        Ok(instance.generator_output_limit_per_tick)
    }

    /// Starts or stops a built-in generator without changing its tier or source state.
    pub fn set_generator_enabled(
        &mut self,
        machine: MachineInstanceId,
        enabled: bool,
    ) -> Result<(), IndustrialError> {
        let instance = self
            .machines
            .get_mut(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if generator_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        instance.generator_enabled = enabled;
        Ok(())
    }

    pub fn generator_is_enabled(
        &self,
        machine: MachineInstanceId,
    ) -> Result<bool, IndustrialError> {
        let instance = self
            .machines
            .get(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if generator_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        Ok(instance.generator_enabled)
    }

    pub fn storage_energy_totals(
        &self,
        machine: MachineInstanceId,
    ) -> Result<StorageEnergyTotals, IndustrialError> {
        let instance = self
            .machines
            .get(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if storage_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        Ok(instance.storage_energy_totals)
    }

    /// Adjusts the maximum charging rate of a built-in storage machine.
    pub fn set_storage_charge_limit(
        &mut self,
        machine: MachineInstanceId,
        max_charge_per_tick: u32,
    ) -> Result<(), IndustrialError> {
        let instance = self
            .machines
            .get(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if storage_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        let node = instance
            .power_node
            .ok_or(IndustrialError::MachineHasNoPowerPort)?;
        self.power
            .set_battery_charge_limit(node, max_charge_per_tick)?;
        Ok(())
    }

    /// Adjusts the maximum discharge rate of a built-in storage machine.
    pub fn set_storage_discharge_limit(
        &mut self,
        machine: MachineInstanceId,
        max_discharge_per_tick: u32,
    ) -> Result<(), IndustrialError> {
        let instance = self
            .machines
            .get(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if storage_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        let node = instance
            .power_node
            .ok_or(IndustrialError::MachineHasNoPowerPort)?;
        self.power
            .set_battery_discharge_limit(node, max_discharge_per_tick)?;
        Ok(())
    }

    /// Enables or disables battery contribution to consumer supply.
    pub fn set_storage_discharge_enabled(
        &mut self,
        machine: MachineInstanceId,
        enabled: bool,
    ) -> Result<(), IndustrialError> {
        let instance = self
            .machines
            .get(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if storage_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        let node = instance
            .power_node
            .ok_or(IndustrialError::MachineHasNoPowerPort)?;
        self.power.set_battery_discharge(node, enabled)?;
        Ok(())
    }

    /// Returns the live capacity, stored energy, rate limits, and discharge state.
    pub fn storage_power_state(
        &self,
        machine: MachineInstanceId,
    ) -> Result<BatteryPowerState, IndustrialError> {
        let instance = self
            .machines
            .get(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if storage_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        let node = instance
            .power_node
            .ok_or(IndustrialError::MachineHasNoPowerPort)?;
        Ok(self.power.battery_state(node)?)
    }

    /// Supplies the sampled physical source condition for the next fixed tick.
    /// Values are clamped to 1000 permille by the generator definition.
    pub fn set_generator_operating_input(
        &mut self,
        machine: MachineInstanceId,
        input: GeneratorOperatingInput,
    ) -> Result<(), IndustrialError> {
        let instance = self
            .machines
            .get_mut(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if generator_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        instance.generator_input = input;
        Ok(())
    }

    /// Lifetime energy supplied by this generator, in exact watt-tick units.
    pub fn generator_energy_total(
        &self,
        machine: MachineInstanceId,
    ) -> Result<EnergyWattTicks, IndustrialError> {
        let instance = self
            .machines
            .get(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if generator_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        Ok(instance.generator_energy_total)
    }

    /// Lifetime available, generated, and curtailed energy for this generator.
    pub fn generator_energy_totals(
        &self,
        machine: MachineInstanceId,
    ) -> Result<GeneratorEnergyTotals, IndustrialError> {
        let instance = self
            .machines
            .get(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        if generator_definition(instance.runtime.kind()).is_none() {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        Ok(GeneratorEnergyTotals {
            available: instance.generator_available_energy_total,
            generated: instance.generator_energy_total,
            curtailed: instance.generator_curtailed_energy_total,
        })
    }

    /// Average generator output in physical watts (W).
    pub fn generator_output_watts(
        &self,
        machine: MachineInstanceId,
    ) -> Result<rustoria_industry::PowerWatts, IndustrialError> {
        self.generator_output_per_tick(machine)
            .map(|watts| rustoria_industry::PowerWatts(u64::from(watts)))
    }

    /// Fixed-tick output budget; numerically equal to watts at 20 Hz.
    pub fn generator_output_per_tick(
        &self,
        machine: MachineInstanceId,
    ) -> Result<u32, IndustrialError> {
        let instance = self
            .machines
            .get(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        let definition = generator_definition(instance.runtime.kind())
            .ok_or(IndustrialError::MachineHasNoPowerPort)?;
        Ok(if instance.generator_enabled {
            definition
                .output_for(instance.generator_tier, instance.generator_input)
                .min(instance.generator_output_limit_per_tick)
        } else {
            0
        })
    }

    pub fn machine_position(
        &self,
        machine: MachineInstanceId,
    ) -> Result<Option<BlockPos>, IndustrialError> {
        self.machines
            .get(&machine)
            .map(|instance| instance.position)
            .ok_or(IndustrialError::UnknownMachine)
    }

    pub fn machine_power_node(
        &self,
        machine: MachineInstanceId,
    ) -> Result<Option<PowerNodeId>, IndustrialError> {
        self.machines
            .get(&machine)
            .map(|instance| instance.power_node)
            .ok_or(IndustrialError::UnknownMachine)
    }

    /// Changes the per-tick electrical demand and dispatch priority of a powered consumer.
    /// Higher priorities are served before lower-priority consumers when generation is limited.
    pub fn set_machine_power_demand(
        &mut self,
        machine: MachineInstanceId,
        demand_per_tick: u32,
        priority: u8,
    ) -> Result<(), IndustrialError> {
        let node = self
            .machine_power_node(machine)?
            .ok_or(IndustrialError::MachineHasNoPowerPort)?;
        if !matches!(
            self.power.node(node).map(|node| node.kind),
            Some(rustoria_industry::PowerNodeKind::Consumer { .. })
        ) {
            return Err(IndustrialError::MachineHasNoPowerPort);
        }
        self.power
            .set_consumer_demand(node, demand_per_tick, priority)?;
        Ok(())
    }

    /// Returns a powered consumer's configured demand per tick and dispatch priority.
    pub fn machine_power_demand(
        &self,
        machine: MachineInstanceId,
    ) -> Result<(u32, u8), IndustrialError> {
        let node = self
            .machine_power_node(machine)?
            .ok_or(IndustrialError::MachineHasNoPowerPort)?;
        match self.power.node(node).map(|node| node.kind) {
            Some(rustoria_industry::PowerNodeKind::Consumer {
                demand_per_tick,
                priority,
            }) => Ok((demand_per_tick, priority)),
            _ => Err(IndustrialError::MachineHasNoPowerPort),
        }
    }

    /// Returns configured demand and the latest fixed-tick delivery/shortfall.
    pub fn machine_power_state(
        &self,
        machine: MachineInstanceId,
    ) -> Result<MachinePowerState, IndustrialError> {
        let node = self
            .machine_power_node(machine)?
            .ok_or(IndustrialError::MachineHasNoPowerPort)?;
        match self.power.node(node).map(|node| node.kind) {
            Some(rustoria_industry::PowerNodeKind::Consumer {
                demand_per_tick,
                priority,
            }) => {
                let received_last_tick = self.power.delivered_to(node);
                Ok(MachinePowerState {
                    demand_per_tick,
                    priority,
                    received_last_tick,
                    unmet_last_tick: u64::from(demand_per_tick).saturating_sub(received_last_tick),
                    is_fully_powered: received_last_tick >= u64::from(demand_per_tick),
                    power_ratio_permille: if demand_per_tick == 0 {
                        1_000
                    } else {
                        ((received_last_tick.min(u64::from(demand_per_tick)) * 1_000)
                            / u64::from(demand_per_tick)) as u16
                    },
                })
            }
            _ => Err(IndustrialError::MachineHasNoPowerPort),
        }
    }

    #[cfg(test)]
    pub(crate) fn connect_machines_power(
        &mut self,
        a: MachineInstanceId,
        b: MachineInstanceId,
        capacity_per_tick: u32,
        loss_permille: u16,
    ) -> Result<(), IndustrialError> {
        let a = self
            .machine_power_node(a)?
            .ok_or(IndustrialError::MachineHasNoPowerPort)?;
        let b = self
            .machine_power_node(b)?
            .ok_or(IndustrialError::MachineHasNoPowerPort)?;
        self.power.connect(a, b, capacity_per_tick, loss_permille)?;
        Ok(())
    }

    pub(crate) fn register_power_pole(
        &mut self,
        position: BlockPos,
    ) -> Result<PowerPoleId, IndustrialError> {
        if self.power_poles.len() >= MAX_POWER_POLES {
            return Err(IndustrialError::PowerPoleLimitReached);
        }
        if self
            .power_poles
            .values()
            .any(|pole| pole.position == position)
        {
            return Err(IndustrialError::DuplicatePowerPolePosition);
        }
        let power_node = self.power.add_junction()?;
        let id = PowerPoleId(self.next_power_pole_id);
        self.next_power_pole_id = self.next_power_pole_id.saturating_add(1);
        self.power_poles.insert(
            id,
            PowerPoleInstance {
                position,
                power_node,
            },
        );
        Ok(id)
    }

    pub fn power_pole_position(&self, pole: PowerPoleId) -> Result<BlockPos, IndustrialError> {
        self.power_poles
            .get(&pole)
            .map(|instance| instance.position)
            .ok_or(IndustrialError::UnknownPowerPole)
    }

    #[cfg(test)]
    pub(crate) fn connect_power_endpoints(
        &mut self,
        a: PowerEndpoint,
        b: PowerEndpoint,
        capacity_per_tick: u32,
        loss_permille: u16,
    ) -> Result<(), IndustrialError> {
        self.connect_power_endpoints_with_span(
            a,
            b,
            capacity_per_tick,
            loss_permille,
            MAX_WIRE_SPAN_BLOCKS,
        )
    }

    #[cfg(test)]
    pub(crate) fn connect_power_endpoints_with_span(
        &mut self,
        a: PowerEndpoint,
        b: PowerEndpoint,
        capacity_per_tick: u32,
        loss_permille: u16,
        max_span_blocks: u16,
    ) -> Result<(), IndustrialError> {
        let (a_node, a_position) = self.power_endpoint_details(a)?;
        let (b_node, b_position) = self.power_endpoint_details(b)?;
        if a == b {
            return Err(IndustrialError::SamePowerEndpoint);
        }
        if !within_wire_span(a_position, b_position, max_span_blocks) {
            return Err(IndustrialError::WireSpanExceeded);
        }
        self.power
            .connect(a_node, b_node, capacity_per_tick, loss_permille)?;
        Ok(())
    }

    pub fn connect_power_endpoints_in_world<W: WireWorld + ?Sized>(
        &mut self,
        a: PowerEndpoint,
        b: PowerEndpoint,
        capacity_per_tick: u32,
        loss_permille: u16,
        world: &W,
    ) -> Result<(), IndustrialError> {
        let (a_node, a_position) = self.power_endpoint_details(a)?;
        let (b_node, b_position) = self.power_endpoint_details(b)?;
        if a == b {
            return Err(IndustrialError::SamePowerEndpoint);
        }
        if !within_wire_span(a_position, b_position, MAX_WIRE_SPAN_BLOCKS) {
            return Err(IndustrialError::WireSpanExceeded);
        }
        if !wire_line_is_clear(a_position, b_position, world) {
            return Err(IndustrialError::WireObstructed);
        }
        self.power
            .connect(a_node, b_node, capacity_per_tick, loss_permille)?;
        Ok(())
    }

    fn power_endpoint_details(
        &self,
        endpoint: PowerEndpoint,
    ) -> Result<(PowerNodeId, BlockPos), IndustrialError> {
        match endpoint {
            PowerEndpoint::Machine(machine) => {
                let instance = self
                    .machines
                    .get(&machine)
                    .ok_or(IndustrialError::UnknownMachine)?;
                let node = instance
                    .power_node
                    .ok_or(IndustrialError::MachineHasNoPowerPort)?;
                let position = instance
                    .position
                    .ok_or(IndustrialError::EndpointHasNoPosition)?;
                Ok((node, position))
            }
            PowerEndpoint::Pole(pole) => {
                let instance = self
                    .power_poles
                    .get(&pole)
                    .ok_or(IndustrialError::UnknownPowerPole)?;
                Ok((instance.power_node, instance.position))
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn connect_power_poles(
        &mut self,
        a: PowerPoleId,
        b: PowerPoleId,
        capacity_per_tick: u32,
        loss_permille: u16,
    ) -> Result<(), IndustrialError> {
        let a = self
            .power_poles
            .get(&a)
            .ok_or(IndustrialError::UnknownPowerPole)?
            .power_node;
        let b = self
            .power_poles
            .get(&b)
            .ok_or(IndustrialError::UnknownPowerPole)?
            .power_node;
        self.power.connect(a, b, capacity_per_tick, loss_permille)?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn connect_machine_to_power_pole(
        &mut self,
        machine: MachineInstanceId,
        pole: PowerPoleId,
        capacity_per_tick: u32,
        loss_permille: u16,
    ) -> Result<(), IndustrialError> {
        let machine_node = self
            .machine_power_node(machine)?
            .ok_or(IndustrialError::MachineHasNoPowerPort)?;
        let pole_node = self
            .power_poles
            .get(&pole)
            .ok_or(IndustrialError::UnknownPowerPole)?
            .power_node;
        self.power
            .connect(machine_node, pole_node, capacity_per_tick, loss_permille)?;
        Ok(())
    }

    pub fn power_grid(&self) -> &PowerGrid {
        &self.power
    }

    pub fn power_grid_mut(&mut self) -> &mut PowerGrid {
        &mut self.power
    }

    pub fn set_machine_work_order(
        &mut self,
        machine: MachineInstanceId,
        recipe_key: &'static str,
        has_required_inputs: bool,
        has_output_space: bool,
    ) -> Result<(), IndustrialError> {
        let instance = self
            .machines
            .get_mut(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        let recipe = machine_recipe(recipe_key).ok_or(IndustrialError::InvalidRecipe)?;
        if recipe.machine != instance.runtime.kind()
            || instance.runtime.status() == MachineStatus::OutputReady
            || instance
                .work_order
                .is_some_and(|current| current.recipe_key != recipe_key)
                && instance.runtime.progress_ticks() > 0
        {
            return Err(IndustrialError::InvalidRecipe);
        }
        instance.work_order = Some(MachineWorkOrder {
            recipe_key,
            has_required_inputs,
            has_output_space,
        });
        Ok(())
    }

    pub fn update_machine_inventory_state(
        &mut self,
        machine: MachineInstanceId,
        has_required_inputs: bool,
        has_output_space: bool,
    ) -> Result<(), IndustrialError> {
        let instance = self
            .machines
            .get_mut(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        let order = instance
            .work_order
            .as_mut()
            .ok_or(IndustrialError::InvalidRecipe)?;
        order.has_required_inputs = has_required_inputs;
        order.has_output_space = has_output_space;
        Ok(())
    }

    /// Returns every built-in recipe supported by a registered machine.
    ///
    /// This is catalogue metadata only; inventory validation and item
    /// consumption remain the responsibility of the gameplay layer.
    pub fn machine_supported_recipes(
        &self,
        machine: MachineInstanceId,
    ) -> Result<Vec<&'static rustoria_industry::MachineRecipeDefinition>, IndustrialError> {
        let instance = self
            .machines
            .get(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        Ok(machine_recipes(instance.runtime.kind()).collect())
    }

    pub fn machine_runtime(
        &self,
        machine: MachineInstanceId,
    ) -> Result<&MachineRuntime, IndustrialError> {
        self.machines
            .get(&machine)
            .map(|instance| &instance.runtime)
            .ok_or(IndustrialError::UnknownMachine)
    }

    /// Confirms that the gameplay inventory has committed a completed output.
    pub fn acknowledge_machine_output(
        &mut self,
        machine: MachineInstanceId,
    ) -> Result<bool, IndustrialError> {
        let instance = self
            .machines
            .get_mut(&machine)
            .ok_or(IndustrialError::UnknownMachine)?;
        Ok(instance.runtime.acknowledge_output())
    }

    pub fn fluid_network(&self) -> &FluidNetwork {
        &self.fluids
    }

    pub fn fluid_network_mut(&mut self) -> &mut FluidNetwork {
        &mut self.fluids
    }

    pub fn add_fluid_tank(
        &mut self,
        capacity_mb: u32,
        fluid: Option<FluidKind>,
        amount_mb: u32,
        max_in_per_tick_mb: u32,
        max_out_per_tick_mb: u32,
    ) -> Result<FluidTankId, IndustrialError> {
        Ok(self.fluids.add_tank(
            capacity_mb,
            fluid,
            amount_mb,
            max_in_per_tick_mb,
            max_out_per_tick_mb,
        )?)
    }

    pub fn set_fluid_pump_order(
        &mut self,
        pump: MachineInstanceId,
        source: FluidTankId,
        destination: FluidTankId,
        amount_mb: u32,
        priority: u8,
    ) -> Result<(), IndustrialError> {
        let instance = self
            .machines
            .get(&pump)
            .ok_or(IndustrialError::UnknownMachine)?;
        if instance.runtime.kind() != MachineKind::WaterPump || instance.power_node.is_none() {
            return Err(IndustrialError::InvalidPump);
        }
        if source == destination
            || amount_mb == 0
            || self.fluids.tank(source).is_none()
            || self.fluids.tank(destination).is_none()
        {
            return Err(IndustrialError::InvalidFluidPumpOrder);
        }
        self.fluid_pumps.insert(
            pump,
            FluidPumpOrder {
                source,
                destination,
                amount_mb,
                priority,
            },
        );
        Ok(())
    }

    pub fn clear_fluid_pump_order(
        &mut self,
        pump: MachineInstanceId,
    ) -> Result<bool, IndustrialError> {
        if !self.machines.contains_key(&pump) {
            return Err(IndustrialError::UnknownMachine);
        }
        Ok(self.fluid_pumps.remove(&pump).is_some())
    }

    pub fn add_conveyor_lane(
        &mut self,
        drive: MachineInstanceId,
        speed_milli_per_tick: u16,
        max_stacks: u8,
    ) -> Result<ConveyorLaneId, IndustrialError> {
        if self.conveyors.len() >= MAX_CONVEYOR_LANES {
            return Err(IndustrialError::ConveyorLimitReached);
        }
        let drive_instance = self
            .machines
            .get(&drive)
            .ok_or(IndustrialError::UnknownMachine)?;
        if drive_instance.runtime.kind() != MachineKind::ConveyorDrive
            || drive_instance.power_node.is_none()
        {
            return Err(IndustrialError::MachineIsNotConveyorDrive);
        }
        let belt = ConveyorBelt::new(speed_milli_per_tick, max_stacks)?;
        let id = ConveyorLaneId(self.next_conveyor_id);
        self.next_conveyor_id = self.next_conveyor_id.saturating_add(1);
        self.conveyors.insert(id, ConveyorLane { drive, belt });
        Ok(id)
    }

    pub fn enqueue_conveyor(
        &mut self,
        lane: ConveyorLaneId,
        item: ContentKey,
        count: u16,
    ) -> Result<(), IndustrialError> {
        let lane = self
            .conveyors
            .get_mut(&lane)
            .ok_or(IndustrialError::UnknownConveyor)?;
        lane.belt.enqueue(item, count)?;
        Ok(())
    }

    pub fn drain_machine_completions(&mut self) -> Vec<MachineCompletion> {
        std::mem::take(&mut self.pending_machine_completions)
    }

    pub fn drain_conveyor_outputs(&mut self) -> Vec<ConveyorOutput> {
        std::mem::take(&mut self.pending_conveyor_outputs)
    }

    pub fn tick_number(&self) -> u64 {
        self.tick
    }

    pub fn energy_totals(&self) -> IndustrialEnergyTotals {
        self.energy_totals
    }

    /// Advances all industrial systems once. Called only from the authoritative
    /// gameplay fixed-step clock, never from render-frame frequency.
    pub fn tick(&mut self) -> IndustrialTickReport {
        self.tick = self.tick.saturating_add(1);
        // Refresh every generator's available output from its selected tier
        // and sampled source before power dispatch. No source means zero output.
        for instance in self.machines.values() {
            let Some(definition) = generator_definition(instance.runtime.kind()) else {
                continue;
            };
            let Some(power_node) = instance.power_node else {
                continue;
            };
            let output = if instance.generator_enabled {
                definition
                    .output_for(instance.generator_tier, instance.generator_input)
                    .min(instance.generator_output_limit_per_tick)
            } else {
                0
            };
            let _ = self.power.set_generator_output(power_node, output);
        }
        let power_report = self.power.tick();
        for instance in self.machines.values_mut() {
            if let Some(power_node) = instance.power_node {
                if let Some(definition) = generator_definition(instance.runtime.kind()) {
                    let available = if instance.generator_enabled {
                        definition
                            .output_for(instance.generator_tier, instance.generator_input)
                            .min(instance.generator_output_limit_per_tick)
                    } else {
                        0
                    };
                    let generated = self.power.generated_by(power_node);
                    let curtailed = u64::from(available).saturating_sub(generated);
                    instance.generator_energy_total = instance
                        .generator_energy_total
                        .saturating_add(EnergyWattTicks(generated));
                    instance.generator_available_energy_total = instance
                        .generator_available_energy_total
                        .saturating_add(EnergyWattTicks(u64::from(available)));
                    instance.generator_curtailed_energy_total = instance
                        .generator_curtailed_energy_total
                        .saturating_add(EnergyWattTicks(curtailed));
                }
                if storage_definition(instance.runtime.kind()).is_some() {
                    instance.storage_energy_totals.charged = instance
                        .storage_energy_totals
                        .charged
                        .saturating_add(EnergyWattTicks(self.power.battery_charged_by(power_node)));
                    instance.storage_energy_totals.discharged = instance
                        .storage_energy_totals
                        .discharged
                        .saturating_add(EnergyWattTicks(
                            self.power.battery_discharged_by(power_node),
                        ));
                }
            }
        }
        self.energy_totals.generated = self
            .energy_totals
            .generated
            .saturating_add(EnergyWattTicks(power_report.generator_energy));
        self.energy_totals.available_generation = self
            .energy_totals
            .available_generation
            .saturating_add(EnergyWattTicks(power_report.generator_capacity_available));
        self.energy_totals.curtailed_generation = self
            .energy_totals
            .curtailed_generation
            .saturating_add(EnergyWattTicks(power_report.generator_energy_curtailed));
        self.energy_totals.delivered_to_consumers = self
            .energy_totals
            .delivered_to_consumers
            .saturating_add(EnergyWattTicks(power_report.consumer_energy_received));
        self.energy_totals.battery_discharged = self
            .energy_totals
            .battery_discharged
            .saturating_add(EnergyWattTicks(power_report.battery_energy_discharged));
        self.energy_totals.battery_charged = self
            .energy_totals
            .battery_charged
            .saturating_add(EnergyWattTicks(power_report.battery_energy_stored));
        self.energy_totals.wire_losses = self
            .energy_totals
            .wire_losses
            .saturating_add(EnergyWattTicks(power_report.wire_energy_lost));
        let energy_totals = self.energy_totals;
        let mut powered_pumps = 0_u16;
        let mut unpowered_pumps = 0_u16;
        for (pump_id, order) in &self.fluid_pumps {
            let Some(pump) = self.machines.get(pump_id) else {
                continue;
            };
            let Some(power_node) = pump.power_node else {
                unpowered_pumps = unpowered_pumps.saturating_add(1);
                continue;
            };
            let required_power = machine_definition(MachineKind::WaterPump).power_demand_per_tick;
            if self.power.delivered_to(power_node) < u64::from(required_power) {
                unpowered_pumps = unpowered_pumps.saturating_add(1);
                continue;
            }
            if self
                .fluids
                .request_transfer(
                    order.source,
                    order.destination,
                    order.amount_mb,
                    order.priority,
                )
                .is_ok()
            {
                powered_pumps = powered_pumps.saturating_add(1);
            }
        }
        let fluid_report = self.fluids.tick();
        let mut completed_machine_batches = 0_u16;

        for (machine_id, instance) in &mut self.machines {
            let Some(order) = instance.work_order else {
                continue;
            };
            let Some(recipe) = machine_recipe(order.recipe_key) else {
                instance.work_order = None;
                continue;
            };
            let definition = machine_definition(instance.runtime.kind());
            let has_power = if definition.power_demand_per_tick == 0 {
                true
            } else {
                instance.power_node.is_some_and(|node| {
                    self.power.delivered_to(node) >= u64::from(definition.power_demand_per_tick)
                })
            };
            let report = instance.runtime.tick_recipe(
                recipe,
                MachineTickInput {
                    has_required_inputs: order.has_required_inputs,
                    has_output_space: order.has_output_space,
                    has_power,
                },
            );
            if report.batch_completed {
                self.pending_machine_completions.push(MachineCompletion {
                    machine: *machine_id,
                    recipe_key: recipe.key,
                    output_item: recipe.output_item,
                    output_count: recipe.output_count,
                });
                instance.work_order = None;
                completed_machine_batches = completed_machine_batches.saturating_add(1);
            }
        }

        let mut conveyor_outputs_this_tick = 0_u16;
        for (lane_id, lane) in &mut self.conveyors {
            let Some(drive) = self.machines.get(&lane.drive) else {
                continue;
            };
            let powered = drive.power_node.is_some_and(|node| {
                self.power.delivered_to(node)
                    >= u64::from(
                        machine_definition(MachineKind::ConveyorDrive).power_demand_per_tick,
                    )
            });
            if !powered
                || self.pending_conveyor_outputs.len() + lane.belt.len()
                    > MAX_PENDING_CONVEYOR_OUTPUTS
            {
                continue;
            }
            for stack in lane.belt.tick() {
                self.pending_conveyor_outputs.push(ConveyorOutput {
                    lane: *lane_id,
                    stack,
                });
                conveyor_outputs_this_tick = conveyor_outputs_this_tick.saturating_add(1);
            }
        }

        IndustrialTickReport {
            tick: self.tick,
            power: power_report,
            energy_totals,
            fluids: fluid_report,
            completed_machine_batches,
            conveyor_outputs_this_tick,
            powered_pumps,
            unpowered_pumps,
        }
    }
}

fn within_wire_span(a: BlockPos, b: BlockPos, max_span_blocks: u16) -> bool {
    let dx = i128::from(a.x) - i128::from(b.x);
    let dy = i128::from(a.y) - i128::from(b.y);
    let dz = i128::from(a.z) - i128::from(b.z);
    let distance_squared = dx * dx + dy * dy + dz * dz;
    let max_span = i128::from(max_span_blocks);
    distance_squared <= max_span * max_span
}

fn wire_line_is_clear<W: WireWorld + ?Sized>(a: BlockPos, b: BlockPos, world: &W) -> bool {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let dz = b.z - a.z;
    let steps = dx.abs().max(dy.abs()).max(dz.abs());
    if steps <= 1 {
        return true;
    }
    for step in 1..steps {
        let position = BlockPos::new(
            a.x + dx * step / steps,
            a.y + dy * step / steps,
            a.z + dz * step / steps,
        );
        if world.blocks_wire(position) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct TestBlockWorld {
        blocks: std::collections::BTreeMap<BlockPos, &'static str>,
        obstacles: std::collections::BTreeSet<BlockPos>,
    }

    impl BlockLookup for TestBlockWorld {
        fn block_key_at(&self, position: BlockPos) -> Option<&str> {
            self.blocks.get(&position).copied()
        }
    }

    impl WireWorld for TestBlockWorld {
        fn blocks_wire(&self, position: BlockPos) -> bool {
            self.obstacles.contains(&position)
        }
    }

    fn complete_multiblock_world(kind: MachineKind, origin: BlockPos) -> TestBlockWorld {
        let definition = rustoria_industry::multiblock_definition(kind).unwrap();
        let mut world = TestBlockWorld::default();
        for part in definition.parts {
            world.blocks.insert(
                BlockPos::new(
                    origin.x + i32::from(part.offset[0]),
                    origin.y + i32::from(part.offset[1]),
                    origin.z + i32::from(part.offset[2]),
                ),
                part.block_key,
            );
        }
        world
    }

    #[test]
    fn multiblock_machines_cannot_register_without_validated_world_parts() {
        let mut simulation = IndustrialSimulation::new();
        assert_eq!(
            simulation.register_machine(MachineKind::OreCrusher),
            Err(IndustrialError::RequiresMultiblockValidation)
        );

        let origin = BlockPos::new(10, 40, -5);
        let world = complete_multiblock_world(MachineKind::OreCrusher, origin);
        assert!(simulation
            .register_machine_with_structure(
                MachineKind::OreCrusher,
                origin,
                HorizontalFacing::North,
                &world,
            )
            .is_ok());
    }

    #[test]
    fn incomplete_multiblock_is_rejected_before_machine_registration() {
        let mut simulation = IndustrialSimulation::new();
        let origin = BlockPos::new(0, 30, 0);
        let mut world = complete_multiblock_world(MachineKind::CokeKiln, origin);
        world.blocks.remove(&BlockPos::new(-1, 30, 0));
        assert!(matches!(
            simulation.register_machine_with_structure(
                MachineKind::CokeKiln,
                origin,
                HorizontalFacing::North,
                &world,
            ),
            Err(IndustrialError::InvalidStructure(_))
        ));
    }

    #[test]
    fn physical_wire_connections_enforce_span_and_clearance() {
        let mut simulation = IndustrialSimulation::new();
        let wheel_position = BlockPos::new(0, 64, 0);
        let wheel = simulation
            .register_machine_unchecked_at(MachineKind::WaterWheel, Some(wheel_position))
            .unwrap();
        let pole = simulation
            .register_power_pole(BlockPos::new(8, 64, 0))
            .unwrap();
        let mut world = TestBlockWorld::default();
        world.obstacles.insert(BlockPos::new(4, 64, 0));

        assert_eq!(
            simulation.connect_power_endpoints_in_world(
                PowerEndpoint::Machine(wheel),
                PowerEndpoint::Pole(pole),
                100,
                0,
                &world,
            ),
            Err(IndustrialError::WireObstructed)
        );

        world.obstacles.clear();
        simulation
            .connect_power_endpoints_in_world(
                PowerEndpoint::Machine(wheel),
                PowerEndpoint::Pole(pole),
                100,
                0,
                &world,
            )
            .unwrap();

        let far_pole = simulation
            .register_power_pole(BlockPos::new(26, 64, 0))
            .unwrap();
        assert_eq!(
            simulation.connect_power_endpoints(
                PowerEndpoint::Pole(pole),
                PowerEndpoint::Pole(far_pole),
                100,
                0,
            ),
            Err(IndustrialError::WireSpanExceeded)
        );
    }

    #[test]
    fn single_block_machine_registration_checks_the_world_block_key() {
        let mut simulation = IndustrialSimulation::new();
        let position = BlockPos::new(2, 64, 2);
        let mut world = TestBlockWorld::default();
        world.blocks.insert(position, "rustoria:water_wheel");
        assert!(simulation
            .register_machine_at(MachineKind::WaterWheel, position, &world)
            .is_ok());
        assert_eq!(
            simulation.register_machine_at(MachineKind::WindRotor, position, &world,),
            Err(IndustrialError::InvalidMachinePlacement)
        );
    }

    #[test]
    fn power_poles_extend_a_grid_without_becoming_consumers() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        simulation
            .set_generator_operating_input(
                wheel,
                GeneratorOperatingInput {
                    water_flow_permille: 1_000,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        let crusher = simulation
            .register_machine_unchecked(MachineKind::OreCrusher)
            .unwrap();
        let first = simulation
            .register_power_pole(BlockPos::new(2, 64, 0))
            .unwrap();
        let second = simulation
            .register_power_pole(BlockPos::new(8, 64, 0))
            .unwrap();
        simulation
            .connect_machine_to_power_pole(wheel, first, 100, 0)
            .unwrap();
        simulation
            .connect_power_poles(first, second, 100, 0)
            .unwrap();
        simulation
            .connect_machine_to_power_pole(crusher, second, 100, 0)
            .unwrap();
        simulation
            .set_machine_work_order(crusher, "rustoria:crush_iron_ore", true, true)
            .unwrap();

        let report = simulation.tick();
        assert_eq!(report.power.consumer_energy_received, 12);
        assert_eq!(
            simulation
                .machine_runtime(crusher)
                .unwrap()
                .progress_ticks(),
            1
        );
        assert_eq!(
            simulation.power_pole_position(second).unwrap(),
            BlockPos::new(8, 64, 0)
        );
    }

    #[test]
    fn duplicate_power_pole_positions_are_rejected() {
        let mut simulation = IndustrialSimulation::new();
        let position = BlockPos::new(0, 64, 0);
        simulation.register_power_pole(position).unwrap();
        assert_eq!(
            simulation.register_power_pole(position),
            Err(IndustrialError::DuplicatePowerPolePosition)
        );
    }

    #[test]
    fn storage_controls_limit_charging_and_gate_discharge() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        let battery = simulation
            .register_machine(MachineKind::CapacitorBank)
            .unwrap();
        let pump = simulation.register_machine(MachineKind::WaterPump).unwrap();
        simulation
            .set_generator_operating_input(
                wheel,
                GeneratorOperatingInput {
                    water_flow_permille: 1_000,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        simulation.set_storage_charge_limit(battery, 5).unwrap();
        simulation.set_storage_discharge_limit(battery, 3).unwrap();
        simulation
            .connect_machines_power(wheel, battery, 100, 0)
            .unwrap();
        simulation.tick();
        assert_eq!(simulation.storage_power_state(battery).unwrap().stored, 5);
        assert_eq!(
            simulation
                .storage_power_state(battery)
                .unwrap()
                .max_charge_per_tick,
            5
        );

        simulation
            .connect_machines_power(battery, pump, 100, 0)
            .unwrap();
        simulation
            .set_generator_operating_input(wheel, GeneratorOperatingInput::default())
            .unwrap();
        simulation
            .set_storage_discharge_enabled(battery, false)
            .unwrap();
        let disabled = simulation.tick();
        assert_eq!(disabled.power.battery_energy_discharged, 0);
        assert_eq!(simulation.storage_power_state(battery).unwrap().stored, 5);

        simulation
            .set_storage_discharge_enabled(battery, true)
            .unwrap();
        let enabled = simulation.tick();
        assert_eq!(enabled.power.battery_energy_discharged, 3);
        assert_eq!(simulation.storage_power_state(battery).unwrap().stored, 2);
        assert_eq!(
            simulation.storage_energy_totals(battery).unwrap(),
            StorageEnergyTotals {
                charged: EnergyWattTicks(5),
                discharged: EnergyWattTicks(3),
            }
        );
    }

    #[test]
    fn storage_controls_reject_non_storage_machines() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        assert_eq!(
            simulation.set_storage_charge_limit(wheel, 1),
            Err(IndustrialError::MachineHasNoPowerPort)
        );
        assert_eq!(
            simulation.storage_power_state(wheel),
            Err(IndustrialError::MachineHasNoPowerPort)
        );
    }

    #[test]
    fn industrial_energy_totals_accumulate_across_fixed_ticks() {
        let mut simulation = IndustrialSimulation::new();
        let generator = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        let pump = simulation.register_machine(MachineKind::WaterPump).unwrap();
        simulation
            .set_generator_operating_input(
                generator,
                GeneratorOperatingInput {
                    water_flow_permille: 1_000,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        simulation
            .connect_machines_power(generator, pump, 32, 0)
            .unwrap();
        simulation.tick();
        simulation.tick();

        let totals = simulation.energy_totals();
        assert_eq!(totals.generated.as_watt_ticks(), 16);
        assert_eq!(totals.available_generation.as_watt_ticks(), 64);
        assert_eq!(totals.curtailed_generation.as_watt_ticks(), 48);
        assert_eq!(
            simulation
                .generator_energy_total(generator)
                .unwrap()
                .as_watt_ticks(),
            16
        );
        assert_eq!(totals.delivered_to_consumers.as_watt_ticks(), 16);
        assert!((totals.generated.as_watt_hours() - 16.0 / 72_000.0).abs() < f64::EPSILON);
    }

    #[test]
    fn generator_tier_and_environment_scale_actual_grid_supply() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        let crusher = simulation
            .register_machine_unchecked(MachineKind::OreCrusher)
            .unwrap();
        simulation
            .connect_machines_power(wheel, crusher, 200, 0)
            .unwrap();

        assert_eq!(simulation.generator_output_per_tick(wheel).unwrap(), 0);
        simulation
            .set_generator_operating_input(
                wheel,
                GeneratorOperatingInput {
                    water_flow_permille: 500,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        assert_eq!(simulation.generator_output_per_tick(wheel).unwrap(), 16);
        simulation
            .set_machine_work_order(crusher, "rustoria:crush_iron_ore", true, true)
            .unwrap();
        let basic = simulation.tick();
        assert_eq!(basic.power.generator_energy, 12);
        assert_eq!(basic.power.consumer_energy_received, 12);
        assert_eq!(basic.power.generator_capacity_available, 16);
        assert_eq!(basic.power.generator_energy_curtailed, 4);
        assert_eq!(
            simulation.generator_energy_totals(wheel).unwrap(),
            GeneratorEnergyTotals {
                available: EnergyWattTicks(16),
                generated: EnergyWattTicks(12),
                curtailed: EnergyWattTicks(4),
            }
        );

        simulation
            .set_generator_tier(wheel, GeneratorTier::Industrial)
            .unwrap();
        assert_eq!(simulation.generator_output_per_tick(wheel).unwrap(), 56);
        let industrial = simulation.tick();
        assert_eq!(industrial.power.generator_energy, 12);
        assert_eq!(industrial.power.consumer_energy_received, 12);
        assert_eq!(industrial.power.generator_capacity_available, 56);
        assert_eq!(industrial.power.generator_energy_curtailed, 44);
        assert_eq!(
            simulation.generator_energy_totals(wheel).unwrap(),
            GeneratorEnergyTotals {
                available: EnergyWattTicks(72),
                generated: EnergyWattTicks(24),
                curtailed: EnergyWattTicks(48),
            }
        );
    }

    #[test]
    fn generator_can_be_stopped_and_restarted_without_losing_its_configuration() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        let crusher = simulation
            .register_machine_unchecked(MachineKind::OreCrusher)
            .unwrap();
        simulation
            .set_generator_operating_input(
                wheel,
                GeneratorOperatingInput {
                    water_flow_permille: 1_000,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        simulation
            .set_generator_tier(wheel, GeneratorTier::Reinforced)
            .unwrap();
        simulation
            .connect_machines_power(wheel, crusher, 100, 0)
            .unwrap();
        simulation
            .set_machine_work_order(crusher, "rustoria:crush_iron_ore", true, true)
            .unwrap();

        assert!(simulation.generator_is_enabled(wheel).unwrap());
        assert_eq!(simulation.generator_output_per_tick(wheel).unwrap(), 64);
        simulation.set_generator_enabled(wheel, false).unwrap();
        assert!(!simulation.generator_is_enabled(wheel).unwrap());
        assert_eq!(simulation.generator_output_per_tick(wheel).unwrap(), 0);
        assert_eq!(simulation.tick().power.generator_energy, 0);

        simulation.set_generator_enabled(wheel, true).unwrap();
        assert!(simulation.generator_is_enabled(wheel).unwrap());
        assert_eq!(simulation.generator_output_per_tick(wheel).unwrap(), 64);
        assert_eq!(simulation.tick().power.generator_energy, 12);
    }

    #[test]
    fn generator_output_limit_caps_production_without_changing_source_input() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        let crusher = simulation
            .register_machine_unchecked(MachineKind::OreCrusher)
            .unwrap();
        simulation
            .set_generator_operating_input(
                wheel,
                GeneratorOperatingInput {
                    water_flow_permille: 1_000,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        simulation
            .connect_machines_power(wheel, crusher, 100, 0)
            .unwrap();
        simulation
            .set_machine_work_order(crusher, "rustoria:crush_iron_ore", true, true)
            .unwrap();

        assert_eq!(simulation.generator_output_limit(wheel).unwrap(), 112);
        simulation.set_generator_output_limit(wheel, 8).unwrap();
        assert_eq!(simulation.generator_output_per_tick(wheel).unwrap(), 8);
        let report = simulation.tick();
        assert_eq!(report.power.generator_capacity_available, 8);
        assert_eq!(report.power.generator_energy, 8);
        assert_eq!(report.power.generator_energy_curtailed, 0);
        assert_eq!(report.power.consumer_energy_received, 8);
        assert_eq!(report.power.unmet_consumer_demand, 4);

        simulation.set_generator_output_limit(wheel, 0).unwrap();
        assert_eq!(simulation.generator_output_per_tick(wheel).unwrap(), 0);
        assert_eq!(simulation.tick().power.generator_energy, 0);
    }

    #[test]
    fn registered_machine_exposes_its_supported_recipe_catalogue() {
        let mut simulation = IndustrialSimulation::new();
        let crusher = simulation
            .register_machine_unchecked(MachineKind::OreCrusher)
            .unwrap();
        let recipes = simulation.machine_supported_recipes(crusher).unwrap();
        assert_eq!(recipes.len(), 3);
        assert!(recipes
            .iter()
            .all(|recipe| recipe.machine == MachineKind::OreCrusher));
        assert_eq!(
            simulation.machine_supported_recipes(MachineInstanceId(u32::MAX)),
            Err(IndustrialError::UnknownMachine)
        );
    }

    #[test]
    fn machine_power_demand_and_priority_are_runtime_configurable() {
        let mut simulation = IndustrialSimulation::new();
        let crusher = simulation
            .register_machine_unchecked(MachineKind::OreCrusher)
            .unwrap();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();

        let definition = machine_definition(MachineKind::OreCrusher);
        assert_eq!(
            simulation.machine_power_demand(crusher).unwrap(),
            (definition.power_demand_per_tick, definition.power_priority)
        );
        simulation.set_machine_power_demand(crusher, 24, 9).unwrap();
        assert_eq!(simulation.machine_power_demand(crusher).unwrap(), (24, 9));
        assert_eq!(
            simulation.set_machine_power_demand(wheel, 10, 5),
            Err(IndustrialError::MachineHasNoPowerPort)
        );
        assert_eq!(
            simulation.machine_power_demand(wheel),
            Err(IndustrialError::MachineHasNoPowerPort)
        );
    }

    #[test]
    fn machine_power_state_reports_priority_dispatch_and_shortfall() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        let high_priority = simulation
            .register_machine_unchecked(MachineKind::OreCrusher)
            .unwrap();
        let low_priority = simulation
            .register_machine_unchecked(MachineKind::OreCrusher)
            .unwrap();
        simulation
            .set_generator_operating_input(
                wheel,
                GeneratorOperatingInput {
                    water_flow_permille: 1_000,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        simulation.set_generator_output_limit(wheel, 12).unwrap();
        simulation
            .set_machine_power_demand(high_priority, 12, 10)
            .unwrap();
        simulation
            .set_machine_power_demand(low_priority, 12, 1)
            .unwrap();
        simulation
            .connect_machines_power(wheel, high_priority, 100, 0)
            .unwrap();
        simulation
            .connect_machines_power(wheel, low_priority, 100, 0)
            .unwrap();

        simulation.tick();

        assert_eq!(
            simulation.machine_power_state(high_priority).unwrap(),
            MachinePowerState {
                demand_per_tick: 12,
                priority: 10,
                received_last_tick: 12,
                unmet_last_tick: 0,
                is_fully_powered: true,
                power_ratio_permille: 1_000,
            }
        );
        assert_eq!(
            simulation.machine_power_state(low_priority).unwrap(),
            MachinePowerState {
                demand_per_tick: 12,
                priority: 1,
                received_last_tick: 0,
                unmet_last_tick: 12,
                is_fully_powered: false,
                power_ratio_permille: 0,
            }
        );

        simulation.set_generator_output_limit(wheel, 6).unwrap();
        simulation.tick();

        assert_eq!(
            simulation.machine_power_state(high_priority).unwrap(),
            MachinePowerState {
                demand_per_tick: 12,
                priority: 10,
                received_last_tick: 6,
                unmet_last_tick: 6,
                is_fully_powered: false,
                power_ratio_permille: 500,
            }
        );
    }

    #[test]
    fn generator_controls_reject_non_generators() {
        let mut simulation = IndustrialSimulation::new();
        let crusher = simulation
            .register_machine_unchecked(MachineKind::OreCrusher)
            .unwrap();
        assert_eq!(
            simulation.set_generator_enabled(crusher, false),
            Err(IndustrialError::MachineHasNoPowerPort)
        );
        assert_eq!(
            simulation.generator_is_enabled(crusher),
            Err(IndustrialError::MachineHasNoPowerPort)
        );
        assert_eq!(
            simulation.set_generator_output_limit(crusher, 10),
            Err(IndustrialError::MachineHasNoPowerPort)
        );
        assert_eq!(
            simulation.generator_output_limit(crusher),
            Err(IndustrialError::MachineHasNoPowerPort)
        );
    }

    #[test]
    fn wind_rotor_uses_wind_strength_and_reinforced_tier() {
        let mut simulation = IndustrialSimulation::new();
        let rotor = simulation.register_machine(MachineKind::WindRotor).unwrap();
        assert_eq!(simulation.generator_output_per_tick(rotor).unwrap(), 0);
        simulation
            .set_generator_operating_input(
                rotor,
                GeneratorOperatingInput {
                    water_flow_permille: 0,
                    wind_strength_permille: 750,
                },
            )
            .unwrap();
        assert_eq!(simulation.generator_output_per_tick(rotor).unwrap(), 18);
        simulation
            .set_generator_tier(rotor, GeneratorTier::Reinforced)
            .unwrap();
        assert_eq!(simulation.generator_output_per_tick(rotor).unwrap(), 42);
    }

    #[test]
    fn water_wheel_powers_a_crusher_before_electric_processing() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        simulation
            .set_generator_operating_input(
                wheel,
                GeneratorOperatingInput {
                    water_flow_permille: 1_000,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        let crusher = simulation
            .register_machine_unchecked(MachineKind::OreCrusher)
            .unwrap();
        simulation
            .connect_machines_power(wheel, crusher, 100, 0)
            .unwrap();
        simulation
            .set_machine_work_order(crusher, "rustoria:crush_iron_ore", true, true)
            .unwrap();

        let report = simulation.tick();
        assert_eq!(report.power.consumer_energy_received, 12);
        assert_eq!(
            simulation
                .machine_runtime(crusher)
                .unwrap()
                .progress_ticks(),
            1
        );
    }

    #[test]
    fn disconnected_power_pauses_machine_progress() {
        let mut simulation = IndustrialSimulation::new();
        let _wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        let crusher = simulation
            .register_machine_unchecked(MachineKind::OreCrusher)
            .unwrap();
        simulation
            .set_machine_work_order(crusher, "rustoria:crush_iron_ore", true, true)
            .unwrap();

        let report = simulation.tick();
        assert_eq!(report.power.consumer_energy_received, 0);
        assert_eq!(
            simulation.machine_runtime(crusher).unwrap().status(),
            MachineStatus::WaitingForPower
        );
        assert_eq!(
            simulation
                .machine_runtime(crusher)
                .unwrap()
                .progress_ticks(),
            0
        );
    }

    #[test]
    fn water_pump_moves_fluid_only_when_its_power_demand_is_met() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        simulation
            .set_generator_operating_input(
                wheel,
                GeneratorOperatingInput {
                    water_flow_permille: 1_000,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        let pump = simulation.register_machine(MachineKind::WaterPump).unwrap();
        simulation
            .connect_machines_power(wheel, pump, 100, 0)
            .unwrap();
        let source = simulation
            .add_fluid_tank(500, Some(FluidKind::Water), 300, 300, 300)
            .unwrap();
        let destination = simulation.add_fluid_tank(500, None, 0, 300, 300).unwrap();
        simulation
            .fluid_network_mut()
            .connect(source, destination, 100)
            .unwrap();
        simulation
            .set_fluid_pump_order(pump, source, destination, 100, 2)
            .unwrap();

        let report = simulation.tick();
        assert_eq!(report.powered_pumps, 1);
        assert_eq!(report.unpowered_pumps, 0);
        assert_eq!(report.fluids.transferred_mb, 100);
        assert_eq!(
            simulation
                .fluid_network()
                .tank(destination)
                .unwrap()
                .amount_mb,
            100
        );
    }

    #[test]
    fn disconnected_water_pump_does_not_move_fluid() {
        let mut simulation = IndustrialSimulation::new();
        let pump = simulation.register_machine(MachineKind::WaterPump).unwrap();
        let source = simulation
            .add_fluid_tank(500, Some(FluidKind::Diesel), 300, 300, 300)
            .unwrap();
        let destination = simulation.add_fluid_tank(500, None, 0, 300, 300).unwrap();
        simulation
            .fluid_network_mut()
            .connect(source, destination, 100)
            .unwrap();
        simulation
            .set_fluid_pump_order(pump, source, destination, 100, 2)
            .unwrap();

        let report = simulation.tick();
        assert_eq!(report.powered_pumps, 0);
        assert_eq!(report.unpowered_pumps, 1);
        assert_eq!(report.fluids.transferred_mb, 0);
        assert_eq!(
            simulation.fluid_network().tank(source).unwrap().amount_mb,
            300
        );
    }

    #[test]
    fn conveyor_drive_requires_power_and_hands_items_to_gameplay() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        simulation
            .set_generator_operating_input(
                wheel,
                GeneratorOperatingInput {
                    water_flow_permille: 1_000,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        let drive = simulation
            .register_machine(MachineKind::ConveyorDrive)
            .unwrap();
        simulation
            .connect_machines_power(wheel, drive, 100, 0)
            .unwrap();
        let lane = simulation.add_conveyor_lane(drive, 1_000, 4).unwrap();
        simulation
            .enqueue_conveyor(lane, ContentKey::new("rustoria:iron_ingot").unwrap(), 3)
            .unwrap();

        let report = simulation.tick();
        assert_eq!(report.conveyor_outputs_this_tick, 1);
        let output = simulation.drain_conveyor_outputs();
        assert_eq!(output.len(), 1);
        assert_eq!(output[0].stack.count, 3);
    }

    #[test]
    fn completed_machine_output_waits_for_inventory_commit() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        simulation
            .set_generator_operating_input(
                wheel,
                GeneratorOperatingInput {
                    water_flow_permille: 1_000,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        let press = simulation
            .register_machine_unchecked(MachineKind::MetalPress)
            .unwrap();
        simulation
            .connect_machines_power(wheel, press, 100, 0)
            .unwrap();
        simulation
            .set_machine_work_order(press, "rustoria:press_steel_plate", true, true)
            .unwrap();

        let mut completed = false;
        for _ in 0..60 {
            completed |= simulation.tick().completed_machine_batches > 0;
        }
        assert!(completed);
        let completions = simulation.drain_machine_completions();
        assert_eq!(completions.len(), 1);
        assert_eq!(completions[0].output_item, "rustoria:steel_plate");
        assert_eq!(completions[0].output_count, 2);
        assert!(simulation.acknowledge_machine_output(press).unwrap());
    }
    #[test]
    fn aggregate_snapshot_roundtrips_machine_power_fluid_and_queued_outputs() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        simulation
            .set_generator_operating_input(
                wheel,
                GeneratorOperatingInput {
                    water_flow_permille: 1_000,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        let press = simulation
            .register_machine_unchecked(MachineKind::MetalPress)
            .unwrap();
        let drive = simulation
            .register_machine(MachineKind::ConveyorDrive)
            .unwrap();
        let pump = simulation.register_machine(MachineKind::WaterPump).unwrap();
        simulation
            .connect_machines_power(wheel, press, 100, 0)
            .unwrap();
        simulation
            .connect_machines_power(wheel, drive, 100, 0)
            .unwrap();
        simulation
            .connect_machines_power(wheel, pump, 100, 0)
            .unwrap();
        simulation
            .set_machine_work_order(press, "rustoria:press_steel_plate", true, true)
            .unwrap();

        let source = simulation
            .add_fluid_tank(500, Some(FluidKind::Water), 300, 300, 300)
            .unwrap();
        let destination = simulation.add_fluid_tank(500, None, 0, 300, 300).unwrap();
        simulation
            .fluid_network_mut()
            .connect(source, destination, 100)
            .unwrap();
        simulation
            .set_fluid_pump_order(pump, source, destination, 50, 1)
            .unwrap();

        let lane = simulation.add_conveyor_lane(drive, 1_000, 4).unwrap();
        simulation
            .enqueue_conveyor(lane, ContentKey::new("rustoria:iron_ingot").unwrap(), 3)
            .unwrap();
        simulation
            .register_power_pole(BlockPos {
                x: 12,
                y: 64,
                z: 12,
            })
            .unwrap();

        for _ in 0..60 {
            simulation.tick();
        }
        let snapshot = simulation.snapshot();
        assert_eq!(snapshot.pending_machine_completions.len(), 1);
        assert!(!snapshot.pending_conveyor_outputs.is_empty());
        assert_eq!(snapshot.fluid_pumps.len(), 1);

        let restored = IndustrialSimulation::from_snapshot(snapshot.clone()).unwrap();
        assert_eq!(restored.snapshot(), snapshot);
    }
    #[test]
    fn aggregate_snapshot_rejects_missing_machine_power_node() {
        let mut simulation = IndustrialSimulation::new();
        let wheel = simulation
            .register_machine(MachineKind::WaterWheel)
            .unwrap();
        simulation
            .set_generator_operating_input(
                wheel,
                GeneratorOperatingInput {
                    water_flow_permille: 1_000,
                    wind_strength_permille: 0,
                },
            )
            .unwrap();
        let mut snapshot = simulation.snapshot();
        snapshot.machines[0].power_node = None;
        assert_eq!(
            IndustrialSimulation::from_snapshot(snapshot).unwrap_err(),
            IndustrialError::InvalidSnapshot,
        );
    }
}
