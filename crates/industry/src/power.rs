//! Deterministic, bounded electrical-grid simulation for built-in industry.
//!
//! The grid is an optional gameplay system: ordinary survival, crafting,
//! farming, exploration, and combat never require electrical power.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const MAX_POWER_NODES: usize = 256;
pub const MAX_POWER_WIRES: usize = 512;
pub const MAX_WIRE_LOSS_PERMILLE: u16 = 500;
pub const POWER_TICKS_PER_SECOND: u32 = 20;
pub const MAX_BATTERY_RESERVE_PERMILLE: u16 = 1_000;

type PowerWireKey = (PowerNodeId, PowerNodeId);
type PowerNeighbor = (PowerNodeId, PowerWireKey);
type PowerAdjacency = BTreeMap<PowerNodeId, Vec<PowerNeighbor>>;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PowerNodeId(pub u32);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PowerNodeKind {
    Generator {
        max_output_per_tick: u32,
    },
    Consumer {
        demand_per_tick: u32,
        priority: u8,
    },
    Junction,
    Battery {
        capacity: u64,
        stored: u64,
        max_charge_per_tick: u32,
        max_discharge_per_tick: u32,
        discharge_enabled: bool,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PowerNode {
    pub id: PowerNodeId,
    pub kind: PowerNodeKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PowerWire {
    pub a: PowerNodeId,
    pub b: PowerNodeId,
    pub capacity_per_tick: u32,
    pub loss_permille: u16,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PowerTickReport {
    /// Energy transferred during this 1/20-second tick, in watt-tick units.
    pub generator_energy: u64,
    /// Total generator output available before dispatch during this tick.
    pub generator_capacity_available: u64,
    /// Available generator output not consumed or stored during this tick.
    pub generator_energy_curtailed: u64,
    pub battery_energy_discharged: u64,
    pub consumer_energy_received: u64,
    pub battery_energy_stored: u64,
    pub wire_energy_lost: u64,
    pub unmet_consumer_demand: u64,
    pub active_consumers: u16,
    pub overloaded_consumers: u16,
}

impl PowerTickReport {
    /// Energy drawn from generators and batteries before wire losses.
    pub fn source_energy_used(&self) -> u64 {
        self.generator_energy
            .saturating_add(self.battery_energy_discharged)
    }

    /// Energy delivered to consumers, stored in batteries, or dissipated in wires.
    pub fn accounted_energy(&self) -> u64 {
        self.consumer_energy_received
            .saturating_add(self.battery_energy_stored)
            .saturating_add(self.wire_energy_lost)
    }

    /// True when every unit drawn from a source is accounted for this tick.
    pub fn is_energy_balanced(&self) -> bool {
        self.source_energy_used() == self.accounted_energy()
    }

    /// Average generator output during this fixed tick. At 20 ticks/second,
    /// one watt-tick of energy per tick is exactly one watt of average power.
    pub fn generator_power_watts(&self) -> crate::units::PowerWatts {
        crate::units::PowerWatts(self.generator_energy)
    }

    pub fn consumer_power_watts(&self) -> crate::units::PowerWatts {
        crate::units::PowerWatts(self.consumer_energy_received)
    }

    pub fn generated_energy(&self) -> crate::units::EnergyWattTicks {
        crate::units::EnergyWattTicks(self.generator_energy)
    }

    pub fn consumed_energy(&self) -> crate::units::EnergyWattTicks {
        crate::units::EnergyWattTicks(self.consumer_energy_received)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BatteryDispatchPolicy {
    /// Minimum fraction of capacity that must remain stored, in permille.
    pub minimum_reserve_permille: u16,
    pub allow_charging: bool,
    pub allow_discharging: bool,
}

impl Default for BatteryDispatchPolicy {
    fn default() -> Self {
        Self {
            minimum_reserve_permille: 0,
            allow_charging: true,
            allow_discharging: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BatteryPowerState {
    pub capacity: u64,
    pub stored: u64,
    pub max_charge_per_tick: u32,
    pub max_discharge_per_tick: u32,
    pub discharge_enabled: bool,
    pub policy: BatteryDispatchPolicy,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PowerNetworkSummary {
    /// Generator capacity in components that contain at least one consumer.
    pub connected_generation_capacity_per_tick: u64,
    /// Configured demand in all connected components that contain consumers.
    pub connected_consumer_demand_per_tick: u64,
    pub battery_stored_energy: u64,
    pub battery_capacity: u64,
    pub battery_reserved_energy: u64,
    pub last_tick_wire_energy_lost: u64,
    pub last_tick_unmet_consumer_demand: u64,
    pub brownout: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PowerGridError {
    NodeLimitReached,
    WireLimitReached,
    DuplicateNode,
    UnknownNode,
    InvalidWire,
    DuplicateWire,
    InvalidBatteryState,
    InvalidBatteryPolicy,
    WrongNodeKind,
    InvalidSnapshot,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PowerGridSnapshot {
    pub nodes: Vec<PowerNode>,
    pub wires: Vec<PowerWire>,
    pub battery_policies: Vec<(PowerNodeId, BatteryDispatchPolicy)>,
}

#[derive(Clone, Debug, Default)]
pub struct PowerGrid {
    nodes: BTreeMap<PowerNodeId, PowerNodeKind>,
    wires: BTreeMap<(PowerNodeId, PowerNodeId), PowerWire>,
    next_node_id: u32,
    last_delivered: BTreeMap<PowerNodeId, u64>,
    last_generated: BTreeMap<PowerNodeId, u64>,
    last_battery_charged: BTreeMap<PowerNodeId, u64>,
    last_battery_discharged: BTreeMap<PowerNodeId, u64>,
    battery_policies: BTreeMap<PowerNodeId, BatteryDispatchPolicy>,
    last_tick_report: PowerTickReport,
    // Topology is stable across simulation ticks; rebuild only after graph edits.
    adjacency_cache: Option<PowerAdjacency>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SourceKind {
    Generator,
    Battery,
}

impl SourceKind {
    /// Prefer live generation over stored energy so batteries remain a reserve
    /// for deficits instead of cycling while generators have spare capacity.
    fn dispatch_rank(self) -> u8 {
        match self {
            Self::Generator => 0,
            Self::Battery => 1,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Source {
    id: PowerNodeId,
    remaining: u64,
    kind: SourceKind,
}

impl PowerGrid {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_generator(
        &mut self,
        max_output_per_tick: u32,
    ) -> Result<PowerNodeId, PowerGridError> {
        self.add_node(PowerNodeKind::Generator {
            max_output_per_tick,
        })
    }

    /// Adds a passive distribution junction, suitable for a power pole.
    pub fn add_junction(&mut self) -> Result<PowerNodeId, PowerGridError> {
        self.add_node(PowerNodeKind::Junction)
    }

    pub fn add_consumer(
        &mut self,
        demand_per_tick: u32,
        priority: u8,
    ) -> Result<PowerNodeId, PowerGridError> {
        self.add_node(PowerNodeKind::Consumer {
            demand_per_tick,
            priority,
        })
    }

    pub fn add_battery(
        &mut self,
        capacity: u64,
        stored: u64,
        max_charge_per_tick: u32,
        max_discharge_per_tick: u32,
        discharge_enabled: bool,
    ) -> Result<PowerNodeId, PowerGridError> {
        if stored > capacity {
            return Err(PowerGridError::InvalidBatteryState);
        }
        self.add_node(PowerNodeKind::Battery {
            capacity,
            stored,
            max_charge_per_tick,
            max_discharge_per_tick,
            discharge_enabled,
        })
    }

    fn add_node(&mut self, kind: PowerNodeKind) -> Result<PowerNodeId, PowerGridError> {
        if self.nodes.len() >= MAX_POWER_NODES {
            return Err(PowerGridError::NodeLimitReached);
        }
        let id = PowerNodeId(self.next_node_id);
        self.next_node_id = self
            .next_node_id
            .checked_add(1)
            .ok_or(PowerGridError::NodeLimitReached)?;
        self.nodes.insert(id, kind);
        self.adjacency_cache = None;
        Ok(id)
    }

    pub fn connect(
        &mut self,
        a: PowerNodeId,
        b: PowerNodeId,
        capacity_per_tick: u32,
        loss_permille: u16,
    ) -> Result<(), PowerGridError> {
        if a == b || capacity_per_tick == 0 || loss_permille > MAX_WIRE_LOSS_PERMILLE {
            return Err(PowerGridError::InvalidWire);
        }
        if !self.nodes.contains_key(&a) || !self.nodes.contains_key(&b) {
            return Err(PowerGridError::UnknownNode);
        }
        let key = ordered_pair(a, b);
        if self.wires.contains_key(&key) {
            return Err(PowerGridError::DuplicateWire);
        }
        if self.wires.len() >= MAX_POWER_WIRES {
            return Err(PowerGridError::WireLimitReached);
        }
        self.wires.insert(
            key,
            PowerWire {
                a: key.0,
                b: key.1,
                capacity_per_tick,
                loss_permille,
                enabled: true,
            },
        );
        self.adjacency_cache = None;
        Ok(())
    }

    /// Returns a wire's current configuration regardless of endpoint order.
    pub fn wire(
        &self,
        a: PowerNodeId,
        b: PowerNodeId,
    ) -> Result<PowerWire, PowerGridError> {
        self.wires
            .get(&ordered_pair(a, b))
            .copied()
            .ok_or(PowerGridError::InvalidWire)
    }

    /// Reconfigures throughput and transmission loss without changing topology.
    /// Validation happens before mutation, so failed upgrades leave the wire intact.
    pub fn configure_wire(
        &mut self,
        a: PowerNodeId,
        b: PowerNodeId,
        capacity_per_tick: u32,
        loss_permille: u16,
    ) -> Result<(), PowerGridError> {
        if capacity_per_tick == 0 || loss_permille > MAX_WIRE_LOSS_PERMILLE {
            return Err(PowerGridError::InvalidWire);
        }
        let wire = self
            .wires
            .get_mut(&ordered_pair(a, b))
            .ok_or(PowerGridError::InvalidWire)?;
        wire.capacity_per_tick = capacity_per_tick;
        wire.loss_permille = loss_permille;
        Ok(())
    }

    pub fn set_wire_enabled(
        &mut self,
        a: PowerNodeId,
        b: PowerNodeId,
        enabled: bool,
    ) -> Result<(), PowerGridError> {
        let wire = self
            .wires
            .get_mut(&ordered_pair(a, b))
            .ok_or(PowerGridError::InvalidWire)?;
        if wire.enabled != enabled {
            wire.enabled = enabled;
            self.adjacency_cache = None;
        }
        Ok(())
    }

    pub fn set_generator_output(
        &mut self,
        id: PowerNodeId,
        output: u32,
    ) -> Result<(), PowerGridError> {
        match self.nodes.get_mut(&id).ok_or(PowerGridError::UnknownNode)? {
            PowerNodeKind::Generator {
                max_output_per_tick,
            } => {
                *max_output_per_tick = output;
                Ok(())
            }
            _ => Err(PowerGridError::WrongNodeKind),
        }
    }

    pub fn set_consumer_demand(
        &mut self,
        id: PowerNodeId,
        demand: u32,
        priority: u8,
    ) -> Result<(), PowerGridError> {
        match self.nodes.get_mut(&id).ok_or(PowerGridError::UnknownNode)? {
            PowerNodeKind::Consumer {
                demand_per_tick,
                priority: current,
            } => {
                *demand_per_tick = demand;
                *current = priority;
                Ok(())
            }
            _ => Err(PowerGridError::WrongNodeKind),
        }
    }

    pub fn set_battery_policy(
        &mut self,
        id: PowerNodeId,
        policy: BatteryDispatchPolicy,
    ) -> Result<(), PowerGridError> {
        if policy.minimum_reserve_permille > MAX_BATTERY_RESERVE_PERMILLE {
            return Err(PowerGridError::InvalidBatteryPolicy);
        }
        match self.nodes.get(&id).ok_or(PowerGridError::UnknownNode)? {
            PowerNodeKind::Battery { .. } => {
                self.battery_policies.insert(id, policy);
                Ok(())
            }
            _ => Err(PowerGridError::WrongNodeKind),
        }
    }

    pub fn battery_policy(&self, id: PowerNodeId) -> Result<BatteryDispatchPolicy, PowerGridError> {
        match self.nodes.get(&id).ok_or(PowerGridError::UnknownNode)? {
            PowerNodeKind::Battery { .. } => {
                Ok(self.battery_policies.get(&id).copied().unwrap_or_default())
            }
            _ => Err(PowerGridError::WrongNodeKind),
        }
    }

    pub fn set_battery_discharge(
        &mut self,
        id: PowerNodeId,
        enabled: bool,
    ) -> Result<(), PowerGridError> {
        match self.nodes.get_mut(&id).ok_or(PowerGridError::UnknownNode)? {
            PowerNodeKind::Battery {
                discharge_enabled, ..
            } => {
                *discharge_enabled = enabled;
                Ok(())
            }
            _ => Err(PowerGridError::WrongNodeKind),
        }
    }

    pub fn set_battery_charge_limit(
        &mut self,
        id: PowerNodeId,
        max_charge_per_tick: u32,
    ) -> Result<(), PowerGridError> {
        match self.nodes.get_mut(&id).ok_or(PowerGridError::UnknownNode)? {
            PowerNodeKind::Battery {
                max_charge_per_tick: current,
                ..
            } => {
                *current = max_charge_per_tick;
                Ok(())
            }
            _ => Err(PowerGridError::WrongNodeKind),
        }
    }

    pub fn set_battery_discharge_limit(
        &mut self,
        id: PowerNodeId,
        max_discharge_per_tick: u32,
    ) -> Result<(), PowerGridError> {
        match self.nodes.get_mut(&id).ok_or(PowerGridError::UnknownNode)? {
            PowerNodeKind::Battery {
                max_discharge_per_tick: current,
                ..
            } => {
                *current = max_discharge_per_tick;
                Ok(())
            }
            _ => Err(PowerGridError::WrongNodeKind),
        }
    }

    pub fn battery_state(&self, id: PowerNodeId) -> Result<BatteryPowerState, PowerGridError> {
        match self.nodes.get(&id).ok_or(PowerGridError::UnknownNode)? {
            PowerNodeKind::Battery {
                capacity,
                stored,
                max_charge_per_tick,
                max_discharge_per_tick,
                discharge_enabled,
            } => Ok(BatteryPowerState {
                capacity: *capacity,
                stored: *stored,
                max_charge_per_tick: *max_charge_per_tick,
                max_discharge_per_tick: *max_discharge_per_tick,
                discharge_enabled: *discharge_enabled,
                policy: self.battery_policies.get(&id).copied().unwrap_or_default(),
            }),
            _ => Err(PowerGridError::WrongNodeKind),
        }
    }

    pub fn node(&self, id: PowerNodeId) -> Option<PowerNode> {
        self.nodes
            .get(&id)
            .cloned()
            .map(|kind| PowerNode { id, kind })
    }
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    pub fn wire_count(&self) -> usize {
        self.wires.len()
    }

    /// Amount delivered to a consumer during the most recent fixed simulation tick.
    pub fn delivered_to(&self, id: PowerNodeId) -> u64 {
        self.last_delivered.get(&id).copied().unwrap_or(0)
    }

    /// Energy supplied by one generator during the most recent fixed tick.
    pub fn generated_by(&self, id: PowerNodeId) -> u64 {
        self.last_generated.get(&id).copied().unwrap_or(0)
    }

    pub fn battery_charged_by(&self, id: PowerNodeId) -> u64 {
        self.last_battery_charged.get(&id).copied().unwrap_or(0)
    }

    pub fn battery_discharged_by(&self, id: PowerNodeId) -> u64 {
        self.last_battery_discharged.get(&id).copied().unwrap_or(0)
    }

    pub fn snapshot(&self) -> PowerGridSnapshot {
        PowerGridSnapshot {
            nodes: self
                .nodes
                .iter()
                .map(|(id, kind)| PowerNode {
                    id: *id,
                    kind: kind.clone(),
                })
                .collect(),
            wires: self.wires.values().copied().collect(),
            battery_policies: self
                .battery_policies
                .iter()
                .map(|(id, policy)| (*id, *policy))
                .collect(),
        }
    }

    pub fn from_snapshot(snapshot: PowerGridSnapshot) -> Result<Self, PowerGridError> {
        if snapshot.nodes.len() > MAX_POWER_NODES || snapshot.wires.len() > MAX_POWER_WIRES {
            return Err(PowerGridError::InvalidSnapshot);
        }
        let mut grid = Self::new();
        for node in snapshot.nodes {
            if let PowerNodeKind::Battery {
                capacity, stored, ..
            } = &node.kind
            {
                if stored > capacity {
                    return Err(PowerGridError::InvalidSnapshot);
                }
            }
            let next_id = node
                .id
                .0
                .checked_add(1)
                .ok_or(PowerGridError::InvalidSnapshot)?;
            if grid.nodes.insert(node.id, node.kind).is_some() {
                return Err(PowerGridError::InvalidSnapshot);
            }
            grid.next_node_id = grid.next_node_id.max(next_id);
        }
        for (id, policy) in snapshot.battery_policies {
            if policy.minimum_reserve_permille > MAX_BATTERY_RESERVE_PERMILLE
                || !matches!(grid.nodes.get(&id), Some(PowerNodeKind::Battery { .. }))
                || grid.battery_policies.insert(id, policy).is_some()
            {
                return Err(PowerGridError::InvalidSnapshot);
            }
        }
        for wire in snapshot.wires {
            if wire.a == wire.b
                || wire.capacity_per_tick == 0
                || wire.loss_permille > MAX_WIRE_LOSS_PERMILLE
                || !grid.nodes.contains_key(&wire.a)
                || !grid.nodes.contains_key(&wire.b)
            {
                return Err(PowerGridError::InvalidSnapshot);
            }
            let key = ordered_pair(wire.a, wire.b);
            if grid
                .wires
                .insert(
                    key,
                    PowerWire {
                        a: key.0,
                        b: key.1,
                        ..wire
                    },
                )
                .is_some()
            {
                return Err(PowerGridError::InvalidSnapshot);
            }
        }
        Ok(grid)
    }

    /// Advances one fixed industrial simulation tick. Rendering frequency does
    /// not affect production, dispatch, storage, or consumer priority.
    pub fn tick(&mut self) -> PowerTickReport {
        self.last_delivered.clear();
        self.last_generated.clear();
        self.last_battery_charged.clear();
        self.last_battery_discharged.clear();
        if self.adjacency_cache.is_none() {
            self.adjacency_cache = Some(self.build_adjacency());
        }
        let adjacency = self
            .adjacency_cache
            .as_ref()
            .expect("adjacency cache initialized");
        let mut sources = Vec::new();
        let mut consumers = Vec::new();
        let mut batteries = Vec::new();
        for (id, kind) in &self.nodes {
            match kind {
                PowerNodeKind::Generator {
                    max_output_per_tick,
                } if *max_output_per_tick > 0 => sources.push(Source {
                    id: *id,
                    remaining: u64::from(*max_output_per_tick),
                    kind: SourceKind::Generator,
                }),
                PowerNodeKind::Consumer {
                    demand_per_tick,
                    priority,
                } if *demand_per_tick > 0 => {
                    consumers.push((*priority, *id, u64::from(*demand_per_tick)))
                }
                PowerNodeKind::Battery {
                    capacity,
                    stored,
                    max_discharge_per_tick,
                    discharge_enabled: true,
                    ..
                } if *max_discharge_per_tick > 0 => {
                    let policy = self.battery_policies.get(id).copied().unwrap_or_default();
                    let reserve =
                        battery_reserve_energy(*capacity, policy.minimum_reserve_permille);
                    let available = stored.saturating_sub(reserve);
                    if available > 0 && policy.allow_discharging {
                        sources.push(Source {
                            id: *id,
                            remaining: available.min(u64::from(*max_discharge_per_tick)),
                            kind: SourceKind::Battery,
                        });
                    }
                    batteries.push(*id);
                }
                PowerNodeKind::Battery { .. } => batteries.push(*id),
                _ => {}
            }
        }
        consumers.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        sources.sort_by_key(|source| source.id);
        batteries.sort();

        let mut edge_remaining: BTreeMap<_, _> = self
            .wires
            .iter()
            .filter(|(_, wire)| wire.enabled)
            .map(|(key, wire)| (*key, u64::from(wire.capacity_per_tick)))
            .collect();
        let mut source_remaining: BTreeMap<_, _> = sources
            .iter()
            .map(|source| (source.id, source.remaining))
            .collect();
        let mut report = PowerTickReport {
            generator_capacity_available: sources
                .iter()
                .filter(|source| source.kind == SourceKind::Generator)
                .fold(0_u64, |total, source| {
                    total.saturating_add(source.remaining)
                }),
            ..PowerTickReport::default()
        };

        for (_, consumer_id, demand) in consumers {
            report.active_consumers = report.active_consumers.saturating_add(1);
            let mut remaining_demand = demand;
            let mut consumer_received = 0_u64;
            let parent_tree = shortest_path_tree(consumer_id, adjacency);
            let mut candidates = Vec::new();
            for source in &sources {
                if source_remaining.get(&source.id).copied().unwrap_or(0) == 0 {
                    continue;
                }
                if let Some(path) = reconstruct_path(consumer_id, source.id, &parent_tree) {
                    candidates.push((source.kind.dispatch_rank(), path.len(), source.id, path));
                }
            }
            // Dispatch all reachable generators before batteries. Within each
            // source class, retain shortest-path then stable-ID ordering.
            candidates.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| a.1.cmp(&b.1))
                    .then_with(|| a.2.cmp(&b.2))
            });
            for (_, _, source_id, path) in candidates {
                if remaining_demand == 0 {
                    break;
                }
                let available = source_remaining.get(&source_id).copied().unwrap_or(0);
                let max_send = max_send_for_path(available, &path, &edge_remaining, &self.wires);
                if max_send == 0 {
                    continue;
                }
                let send =
                    minimum_send_for_delivery(max_send, remaining_demand, &path, &self.wires)
                        .unwrap_or(max_send);
                let delivered = apply_path(send, &path, &self.wires, &mut edge_remaining);
                if delivered == 0 {
                    continue;
                }
                *source_remaining.entry(source_id).or_default() -= send;
                remaining_demand = remaining_demand.saturating_sub(delivered);
                report.consumer_energy_received =
                    report.consumer_energy_received.saturating_add(delivered);
                consumer_received = consumer_received.saturating_add(delivered);
                report.wire_energy_lost = report
                    .wire_energy_lost
                    .saturating_add(send.saturating_sub(delivered));
                match sources
                    .iter()
                    .find(|source| source.id == source_id)
                    .map(|source| source.kind)
                {
                    Some(SourceKind::Generator) => {
                        report.generator_energy = report.generator_energy.saturating_add(send);
                        let generated = self.last_generated.entry(source_id).or_default();
                        *generated = generated.saturating_add(send);
                    }
                    Some(SourceKind::Battery) => {
                        report.battery_energy_discharged =
                            report.battery_energy_discharged.saturating_add(send);
                        let discharged = self.last_battery_discharged.entry(source_id).or_default();
                        *discharged = discharged.saturating_add(send);
                    }
                    None => {}
                }
            }
            self.last_delivered.insert(consumer_id, consumer_received);
            if remaining_demand > 0 {
                report.unmet_consumer_demand = report
                    .unmet_consumer_demand
                    .saturating_add(remaining_demand);
                report.overloaded_consumers = report.overloaded_consumers.saturating_add(1);
            }
        }

        // Charge storage only from unused generator output; batteries cannot
        // charge one another or create a same-tick storage-cycling loop.
        for battery_id in batteries {
            let policy = self
                .battery_policies
                .get(&battery_id)
                .copied()
                .unwrap_or_default();
            if !policy.allow_charging {
                continue;
            }
            let (capacity, stored, max_charge) = match self.nodes.get(&battery_id) {
                Some(PowerNodeKind::Battery {
                    capacity,
                    stored,
                    max_charge_per_tick,
                    ..
                }) => (*capacity, *stored, *max_charge_per_tick),
                _ => continue,
            };
            let mut room = capacity.saturating_sub(stored).min(u64::from(max_charge));
            if room == 0 {
                continue;
            }
            let parent_tree = shortest_path_tree(battery_id, adjacency);
            let mut candidates = Vec::new();
            for source in &sources {
                if source.kind != SourceKind::Generator {
                    continue;
                }
                let available = source_remaining.get(&source.id).copied().unwrap_or(0);
                if available == 0 {
                    continue;
                }
                if let Some(path) = reconstruct_path(battery_id, source.id, &parent_tree) {
                    candidates.push((path.len(), source.id, path));
                }
            }
            candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            let mut charged = 0_u64;
            for (_, source_id, path) in candidates {
                if room == 0 {
                    break;
                }
                let available = source_remaining.get(&source_id).copied().unwrap_or(0);
                let max_send = max_send_for_path(available, &path, &edge_remaining, &self.wires);
                if max_send == 0 {
                    continue;
                }
                let send = minimum_send_for_delivery(max_send, room, &path, &self.wires)
                    .unwrap_or(max_send);
                let delivered = apply_path(send, &path, &self.wires, &mut edge_remaining);
                if delivered == 0 {
                    continue;
                }
                *source_remaining.entry(source_id).or_default() -= send;
                room = room.saturating_sub(delivered);
                charged = charged.saturating_add(delivered);
                report.generator_energy = report.generator_energy.saturating_add(send);
                let generated = self.last_generated.entry(source_id).or_default();
                *generated = generated.saturating_add(send);
                report.wire_energy_lost = report
                    .wire_energy_lost
                    .saturating_add(send.saturating_sub(delivered));
            }
            if charged > 0 {
                let charged_total = self.last_battery_charged.entry(battery_id).or_default();
                *charged_total = charged_total.saturating_add(charged);
                if let Some(PowerNodeKind::Battery { stored, .. }) = self.nodes.get_mut(&battery_id)
                {
                    *stored = stored.saturating_add(charged).min(capacity);
                }
                report.battery_energy_stored = report.battery_energy_stored.saturating_add(charged);
            }
        }

        for source in sources
            .iter()
            .filter(|source| source.kind == SourceKind::Battery)
        {
            let used = source.remaining.saturating_sub(
                source_remaining
                    .get(&source.id)
                    .copied()
                    .unwrap_or(source.remaining),
            );
            if used > 0 {
                if let Some(PowerNodeKind::Battery { stored, .. }) = self.nodes.get_mut(&source.id)
                {
                    *stored = stored.saturating_sub(used);
                }
            }
        }
        report.generator_energy_curtailed = report
            .generator_capacity_available
            .saturating_sub(report.generator_energy);
        self.last_tick_report = report;
        report
    }

    /// Returns a bounded aggregate view without advancing the simulation.
    /// Generation and demand are counted only in components containing a consumer.
    pub fn network_summary(&mut self) -> PowerNetworkSummary {
        if self.adjacency_cache.is_none() {
            self.adjacency_cache = Some(self.build_adjacency());
        }
        let adjacency = self
            .adjacency_cache
            .as_ref()
            .expect("adjacency cache initialized");
        let mut summary = PowerNetworkSummary {
            last_tick_wire_energy_lost: self.last_tick_report.wire_energy_lost,
            last_tick_unmet_consumer_demand: self.last_tick_report.unmet_consumer_demand,
            brownout: self.last_tick_report.unmet_consumer_demand > 0,
            ..PowerNetworkSummary::default()
        };
        for (id, kind) in &self.nodes {
            if let PowerNodeKind::Battery {
                capacity, stored, ..
            } = kind
            {
                let policy = self.battery_policies.get(id).copied().unwrap_or_default();
                summary.battery_stored_energy =
                    summary.battery_stored_energy.saturating_add(*stored);
                summary.battery_capacity = summary.battery_capacity.saturating_add(*capacity);
                summary.battery_reserved_energy =
                    summary
                        .battery_reserved_energy
                        .saturating_add(battery_reserve_energy(
                            *capacity,
                            policy.minimum_reserve_permille,
                        ));
            }
        }

        let mut visited = BTreeSet::new();
        for start in self.nodes.keys().copied() {
            if !visited.insert(start) {
                continue;
            }
            let mut queue = VecDeque::from([start]);
            let mut component_generation = 0_u64;
            let mut component_demand = 0_u64;
            let mut has_consumer = false;
            while let Some(id) = queue.pop_front() {
                match self.nodes.get(&id) {
                    Some(PowerNodeKind::Generator {
                        max_output_per_tick,
                    }) => {
                        component_generation =
                            component_generation.saturating_add(u64::from(*max_output_per_tick));
                    }
                    Some(PowerNodeKind::Consumer {
                        demand_per_tick, ..
                    }) => {
                        has_consumer = true;
                        component_demand =
                            component_demand.saturating_add(u64::from(*demand_per_tick));
                    }
                    _ => {}
                }
                if let Some(neighbors) = adjacency.get(&id) {
                    for (neighbor, _) in neighbors {
                        if visited.insert(*neighbor) {
                            queue.push_back(*neighbor);
                        }
                    }
                }
            }
            if has_consumer {
                summary.connected_generation_capacity_per_tick = summary
                    .connected_generation_capacity_per_tick
                    .saturating_add(component_generation);
                summary.connected_consumer_demand_per_tick = summary
                    .connected_consumer_demand_per_tick
                    .saturating_add(component_demand);
            }
        }
        summary
    }

    fn build_adjacency(&self) -> PowerAdjacency {
        let mut adjacency: PowerAdjacency = self.nodes.keys().map(|id| (*id, Vec::new())).collect();
        for (key, wire) in &self.wires {
            if !wire.enabled {
                continue;
            }
            adjacency.entry(key.0).or_default().push((key.1, *key));
            adjacency.entry(key.1).or_default().push((key.0, *key));
        }
        for neighbors in adjacency.values_mut() {
            neighbors.sort_by_key(|neighbor| neighbor.0);
        }
        adjacency
    }
}

fn shortest_path_tree(
    start: PowerNodeId,
    adjacency: &PowerAdjacency,
) -> BTreeMap<PowerNodeId, (PowerNodeId, PowerWireKey)> {
    let mut queue = VecDeque::new();
    let mut visited = BTreeSet::new();
    let mut parent = BTreeMap::new();
    visited.insert(start);
    queue.push_back(start);
    while let Some(current) = queue.pop_front() {
        for (neighbor, edge) in adjacency.get(&current).into_iter().flatten() {
            if !visited.insert(*neighbor) {
                continue;
            }
            parent.insert(*neighbor, (current, *edge));
            queue.push_back(*neighbor);
        }
    }
    parent
}

fn reconstruct_path(
    start: PowerNodeId,
    goal: PowerNodeId,
    parent: &BTreeMap<PowerNodeId, (PowerNodeId, PowerWireKey)>,
) -> Option<Vec<PowerWireKey>> {
    if start == goal {
        return Some(Vec::new());
    }
    let mut path = Vec::new();
    let mut cursor = goal;
    while cursor != start {
        let (previous, edge) = *parent.get(&cursor)?;
        path.push(edge);
        cursor = previous;
    }
    path.reverse();
    Some(path)
}

fn battery_reserve_energy(capacity: u64, reserve_permille: u16) -> u64 {
    let scaled = u128::from(capacity) * u128::from(reserve_permille);
    scaled.div_ceil(1_000).min(u128::from(u64::MAX)) as u64
}

fn ordered_pair(a: PowerNodeId, b: PowerNodeId) -> (PowerNodeId, PowerNodeId) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn path_fits(
    sent: u64,
    path: &[(PowerNodeId, PowerNodeId)],
    remaining: &BTreeMap<(PowerNodeId, PowerNodeId), u64>,
    wires: &BTreeMap<(PowerNodeId, PowerNodeId), PowerWire>,
) -> bool {
    let mut flow = sent;
    for edge in path {
        if flow > remaining.get(edge).copied().unwrap_or(0) {
            return false;
        }
        let Some(wire) = wires.get(edge) else {
            return false;
        };
        flow = flow.saturating_mul(1_000 - u64::from(wire.loss_permille)) / 1_000;
    }
    true
}

fn max_send_for_path(
    available: u64,
    path: &[(PowerNodeId, PowerNodeId)],
    remaining: &BTreeMap<(PowerNodeId, PowerNodeId), u64>,
    wires: &BTreeMap<(PowerNodeId, PowerNodeId), PowerWire>,
) -> u64 {
    let mut low = 0_u64;
    let mut high = available;
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if path_fits(mid, path, remaining, wires) {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    low
}

fn minimum_send_for_delivery(
    max_send: u64,
    wanted: u64,
    path: &[(PowerNodeId, PowerNodeId)],
    wires: &BTreeMap<(PowerNodeId, PowerNodeId), PowerWire>,
) -> Option<u64> {
    let delivered = |sent: u64| {
        let mut flow = sent;
        for edge in path {
            let wire = wires.get(edge)?;
            flow = flow.saturating_mul(1_000 - u64::from(wire.loss_permille)) / 1_000;
        }
        Some(flow)
    };
    if delivered(max_send)? < wanted {
        return None;
    }
    let mut low = 1_u64;
    let mut high = max_send;
    while low < high {
        let mid = low + (high - low) / 2;
        if delivered(mid)? >= wanted {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    Some(low)
}

fn apply_path(
    sent: u64,
    path: &[(PowerNodeId, PowerNodeId)],
    wires: &BTreeMap<(PowerNodeId, PowerNodeId), PowerWire>,
    remaining: &mut BTreeMap<(PowerNodeId, PowerNodeId), u64>,
) -> u64 {
    // Validate and calculate the complete transfer before mutating shared edge
    // capacity. Tiny transfers that round down to zero must consume no capacity.
    let mut delivered = sent;
    for edge in path {
        let Some(wire) = wires.get(edge) else {
            return 0;
        };
        delivered =
            delivered.saturating_mul(1_000 - u64::from(wire.loss_permille)) / 1_000;
    }
    if delivered == 0 {
        return 0;
    }

    let mut flow = sent;
    for edge in path {
        if let Some(capacity) = remaining.get_mut(edge) {
            *capacity = capacity.saturating_sub(flow);
        } else {
            return 0;
        }
        let wire = wires.get(edge).expect("path validated above");
        flow = flow.saturating_mul(1_000 - u64::from(wire.loss_permille)) / 1_000;
    }
    delivered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_adjacency_is_rebuilt_only_after_topology_changes() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(40).unwrap();
        let consumer = grid.add_consumer(20, 1).unwrap();
        grid.connect(generator, consumer, 40, 0).unwrap();

        assert!(grid.adjacency_cache.is_none());
        assert_eq!(grid.tick().consumer_energy_received, 20);
        assert!(grid.adjacency_cache.is_some());

        // Output changes do not affect graph topology or invalidate the cache.
        grid.set_generator_output(generator, 30).unwrap();
        assert!(grid.adjacency_cache.is_some());

        grid.set_wire_enabled(generator, consumer, false).unwrap();
        assert!(grid.adjacency_cache.is_none());
        assert_eq!(grid.tick().consumer_energy_received, 0);
        assert!(grid.adjacency_cache.is_some());

        grid.set_wire_enabled(generator, consumer, true).unwrap();
        assert!(grid.adjacency_cache.is_none());
        assert_eq!(grid.tick().consumer_energy_received, 20);
    }

    #[test]
    fn generator_supplies_connected_consumer() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(120).unwrap();
        let consumer = grid.add_consumer(80, 1).unwrap();
        grid.connect(generator, consumer, 100, 0).unwrap();
        let report = grid.tick();
        assert_eq!(report.generator_energy, 80);
        assert_eq!(report.consumer_energy_received, 80);
        assert_eq!(report.unmet_consumer_demand, 0);
    }

    #[test]
    fn per_generator_meter_tracks_consumer_dispatch_and_battery_charging() {
        let mut grid = PowerGrid::new();
        let first = grid.add_generator(40).unwrap();
        let second = grid.add_generator(60).unwrap();
        let consumer = grid.add_consumer(70, 1).unwrap();
        let battery = grid.add_battery(100, 0, 20, 0, false).unwrap();
        grid.connect(first, consumer, 100, 0).unwrap();
        grid.connect(second, consumer, 100, 0).unwrap();
        grid.connect(second, battery, 100, 0).unwrap();

        let report = grid.tick();
        assert_eq!(report.generator_energy, 90);
        assert_eq!(report.consumer_energy_received, 70);
        assert_eq!(report.battery_energy_stored, 20);
        assert_eq!(grid.generated_by(first), 40);
        assert_eq!(grid.generated_by(second), 50);
        assert_eq!(
            grid.generated_by(first) + grid.generated_by(second),
            report.generator_energy
        );

        grid.set_generator_output(first, 0).unwrap();
        grid.set_generator_output(second, 0).unwrap();
        grid.tick();
        assert_eq!(grid.generated_by(first), 0);
        assert_eq!(grid.generated_by(second), 0);
    }

    #[test]
    fn high_priority_consumers_are_served_first() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(100).unwrap();
        let low = grid.add_consumer(80, 1).unwrap();
        let high = grid.add_consumer(80, 9).unwrap();
        grid.connect(generator, low, 100, 0).unwrap();
        grid.connect(generator, high, 100, 0).unwrap();
        let report = grid.tick();
        assert_eq!(report.consumer_energy_received, 100);
        assert_eq!(report.unmet_consumer_demand, 60);
        assert_eq!(report.overloaded_consumers, 1);
        assert_eq!(grid.delivered_to(high), 80);
        assert_eq!(grid.delivered_to(low), 20);
        assert_eq!(
            grid.node(high).unwrap().kind,
            PowerNodeKind::Consumer {
                demand_per_tick: 80,
                priority: 9
            }
        );
        assert_eq!(
            grid.node(low).unwrap().kind,
            PowerNodeKind::Consumer {
                demand_per_tick: 80,
                priority: 1
            }
        );
    }

    #[test]
    fn wire_loss_is_applied_per_segment() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(100).unwrap();
        let consumer = grid.add_consumer(80, 1).unwrap();
        grid.connect(generator, consumer, 100, 100).unwrap();
        let report = grid.tick();
        assert_eq!(report.generator_energy, 89);
        assert_eq!(report.consumer_energy_received, 80);
        assert_eq!(report.wire_energy_lost, 9);
    }

    #[test]
    fn generators_dispatch_before_batteries_even_when_battery_id_is_lower() {
        let mut grid = PowerGrid::new();
        let battery = grid.add_battery(500, 300, 0, 100, true).unwrap();
        let generator = grid.add_generator(100).unwrap();
        let consumer = grid.add_consumer(100, 1).unwrap();
        grid.connect(battery, consumer, 100, 0).unwrap();
        grid.connect(generator, consumer, 100, 0).unwrap();

        let report = grid.tick();
        assert_eq!(report.generator_energy, 100);
        assert_eq!(report.battery_energy_discharged, 0);
        assert_eq!(grid.battery_state(battery).unwrap().stored, 300);
        assert_eq!(grid.delivered_to(consumer), 100);
        assert!(report.is_energy_balanced());
    }

    #[test]
    fn battery_charges_from_surplus_then_discharges_when_enabled() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(100).unwrap();
        let battery = grid.add_battery(500, 0, 50, 40, true).unwrap();
        let consumer = grid.add_consumer(70, 1).unwrap();
        grid.connect(generator, battery, 100, 0).unwrap();
        grid.connect(generator, consumer, 100, 0).unwrap();
        let charged = grid.tick();
        assert_eq!(charged.battery_energy_stored, 30);
        assert_eq!(
            grid.node(battery).unwrap().kind,
            PowerNodeKind::Battery {
                capacity: 500,
                stored: 30,
                max_charge_per_tick: 50,
                max_discharge_per_tick: 40,
                discharge_enabled: true
            }
        );
        grid.set_generator_output(generator, 0).unwrap();
        let discharged = grid.tick();
        assert_eq!(discharged.battery_energy_discharged, 30);
        assert_eq!(discharged.consumer_energy_received, 30);
        assert_eq!(discharged.unmet_consumer_demand, 40);
        assert_eq!(
            grid.node(battery).unwrap().kind,
            PowerNodeKind::Battery {
                capacity: 500,
                stored: 0,
                max_charge_per_tick: 50,
                max_discharge_per_tick: 40,
                discharge_enabled: true
            }
        );
    }

    #[test]
    fn battery_limits_and_discharge_switch_are_runtime_configurable() {
        let mut grid = PowerGrid::new();
        let battery = grid.add_battery(500, 100, 50, 40, true).unwrap();
        grid.set_battery_charge_limit(battery, 25).unwrap();
        grid.set_battery_discharge_limit(battery, 15).unwrap();
        grid.set_battery_discharge(battery, false).unwrap();
        assert_eq!(
            grid.battery_state(battery).unwrap(),
            BatteryPowerState {
                capacity: 500,
                stored: 100,
                max_charge_per_tick: 25,
                max_discharge_per_tick: 15,
                discharge_enabled: false,
                policy: BatteryDispatchPolicy::default(),
            }
        );
        assert_eq!(
            grid.set_battery_charge_limit(PowerNodeId(999), 1),
            Err(PowerGridError::UnknownNode)
        );
        let generator = grid.add_generator(1).unwrap();
        assert_eq!(
            grid.set_battery_discharge_limit(generator, 1),
            Err(PowerGridError::WrongNodeKind)
        );
    }

    #[test]
    fn passive_junction_relays_energy_without_consuming_it() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(100).unwrap();
        let pole = grid.add_junction().unwrap();
        let consumer = grid.add_consumer(60, 1).unwrap();
        grid.connect(generator, pole, 100, 0).unwrap();
        grid.connect(pole, consumer, 100, 0).unwrap();

        let report = grid.tick();
        assert_eq!(report.generator_energy, 60);
        assert_eq!(report.consumer_energy_received, 60);
        assert_eq!(grid.node(pole).unwrap().kind, PowerNodeKind::Junction);
    }

    #[test]
    fn multi_segment_wire_losses_are_applied_in_path_order() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(100).unwrap();
        let relay = grid.add_battery(100, 0, 0, 0, false).unwrap();
        let consumer = grid.add_consumer(81, 1).unwrap();
        grid.connect(generator, relay, 100, 100).unwrap();
        grid.connect(relay, consumer, 100, 100).unwrap();

        let report = grid.tick();
        assert_eq!(report.generator_energy, 100);
        assert_eq!(report.consumer_energy_received, 81);
        assert_eq!(report.wire_energy_lost, 19);
    }

    #[test]
    fn wire_configuration_updates_capacity_and_loss_without_rebuilding_topology() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(100).unwrap();
        let consumer = grid.add_consumer(80, 1).unwrap();
        grid.connect(generator, consumer, 40, 0).unwrap();
        assert_eq!(grid.tick().consumer_energy_received, 40);
        assert!(grid.adjacency_cache.is_some());

        grid.configure_wire(consumer, generator, 100, 100).unwrap();
        assert!(grid.adjacency_cache.is_some());
        let wire = grid.wire(generator, consumer).unwrap();
        assert_eq!(wire.capacity_per_tick, 100);
        assert_eq!(wire.loss_permille, 100);

        let report = grid.tick();
        assert_eq!(report.generator_energy, 89);
        assert_eq!(report.consumer_energy_received, 80);
        assert_eq!(report.wire_energy_lost, 9);
        assert!(report.is_energy_balanced());
    }

    #[test]
    fn invalid_wire_reconfiguration_is_atomic() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(100).unwrap();
        let consumer = grid.add_consumer(50, 1).unwrap();
        grid.connect(generator, consumer, 75, 25).unwrap();
        let original = grid.wire(generator, consumer).unwrap();

        assert_eq!(
            grid.configure_wire(generator, consumer, 0, 25),
            Err(PowerGridError::InvalidWire)
        );
        assert_eq!(
            grid.configure_wire(generator, consumer, 100, MAX_WIRE_LOSS_PERMILLE + 1),
            Err(PowerGridError::InvalidWire)
        );
        assert_eq!(
            grid.configure_wire(generator, PowerNodeId(999), 100, 0),
            Err(PowerGridError::InvalidWire)
        );
        assert_eq!(grid.wire(consumer, generator).unwrap(), original);
    }

    #[test]
    fn disabled_wire_disconnects_network_without_deleting_it() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(100).unwrap();
        let consumer = grid.add_consumer(50, 1).unwrap();
        grid.connect(generator, consumer, 100, 0).unwrap();
        grid.set_wire_enabled(generator, consumer, false).unwrap();
        let report = grid.tick();
        assert_eq!(report.consumer_energy_received, 0);
        assert_eq!(report.unmet_consumer_demand, 50);
        assert_eq!(grid.wire_count(), 1);
    }

    #[test]
    fn snapshot_round_trip_preserves_topology_and_storage() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(75).unwrap();
        let battery = grid.add_battery(300, 125, 20, 30, false).unwrap();
        grid.connect(generator, battery, 60, 25).unwrap();
        let restored = PowerGrid::from_snapshot(grid.snapshot()).unwrap();
        assert_eq!(restored.snapshot(), grid.snapshot());
    }

    #[test]
    fn malformed_battery_snapshot_is_rejected() {
        let snapshot = PowerGridSnapshot {
            nodes: vec![PowerNode {
                id: PowerNodeId(0),
                kind: PowerNodeKind::Battery {
                    capacity: 10,
                    stored: 11,
                    max_charge_per_tick: 1,
                    max_discharge_per_tick: 1,
                    discharge_enabled: true,
                },
            }],
            wires: Vec::new(),
            battery_policies: Vec::new(),
        };
        assert!(matches!(
            PowerGrid::from_snapshot(snapshot),
            Err(PowerGridError::InvalidSnapshot)
        ));
    }

    #[test]
    fn disconnected_consumer_does_not_consume_generator_output() {
        let mut grid = PowerGrid::new();
        let _generator = grid.add_generator(100).unwrap();
        let _consumer = grid.add_consumer(50, 1).unwrap();
        let report = grid.tick();
        assert_eq!(report.generator_energy, 0);
        assert_eq!(report.consumer_energy_received, 0);
        assert_eq!(report.unmet_consumer_demand, 50);
    }

    #[test]
    fn battery_reserve_policy_preserves_configured_energy_floor() {
        let mut grid = PowerGrid::new();
        let battery = grid.add_battery(1_000, 700, 0, 900, true).unwrap();
        let consumer = grid.add_consumer(600, 1).unwrap();
        grid.connect(battery, consumer, 1_000, 0).unwrap();
        grid.set_battery_policy(
            battery,
            BatteryDispatchPolicy {
                minimum_reserve_permille: 250,
                allow_charging: true,
                allow_discharging: true,
            },
        )
        .unwrap();

        let report = grid.tick();
        assert_eq!(report.battery_energy_discharged, 450);
        assert_eq!(report.consumer_energy_received, 450);
        assert_eq!(grid.battery_state(battery).unwrap().stored, 250);
    }

    #[test]
    fn battery_policy_can_independently_disable_charge_and_discharge() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(100).unwrap();
        let battery = grid.add_battery(500, 100, 100, 100, true).unwrap();
        let consumer = grid.add_consumer(100, 1).unwrap();
        grid.connect(generator, battery, 100, 0).unwrap();
        grid.connect(battery, consumer, 100, 0).unwrap();
        grid.set_battery_policy(
            battery,
            BatteryDispatchPolicy {
                minimum_reserve_permille: 100,
                allow_charging: false,
                allow_discharging: false,
            },
        )
        .unwrap();

        let report = grid.tick();
        assert_eq!(report.battery_energy_stored, 0);
        assert_eq!(report.battery_energy_discharged, 0);
        assert_eq!(grid.battery_state(battery).unwrap().stored, 100);
        assert_eq!(
            grid.set_battery_policy(
                battery,
                BatteryDispatchPolicy {
                    minimum_reserve_permille: 1_001,
                    ..BatteryDispatchPolicy::default()
                },
            ),
            Err(PowerGridError::InvalidBatteryPolicy)
        );
    }

    #[test]
    fn snapshot_round_trip_preserves_battery_dispatch_policy() {
        let mut grid = PowerGrid::new();
        let battery = grid.add_battery(800, 500, 40, 30, true).unwrap();
        let policy = BatteryDispatchPolicy {
            minimum_reserve_permille: 125,
            allow_charging: false,
            allow_discharging: true,
        };
        grid.set_battery_policy(battery, policy).unwrap();

        let restored = PowerGrid::from_snapshot(grid.snapshot()).unwrap();
        assert_eq!(restored.battery_policy(battery).unwrap(), policy);
        assert_eq!(restored.snapshot(), grid.snapshot());
    }

    #[test]
    fn network_summary_reports_connected_capacity_demand_reserve_and_brownout() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(100).unwrap();
        let battery = grid.add_battery(1_000, 500, 0, 100, false).unwrap();
        let consumer = grid.add_consumer(140, 1).unwrap();
        let disconnected_generator = grid.add_generator(900).unwrap();
        grid.connect(generator, battery, 100, 0).unwrap();
        grid.connect(battery, consumer, 100, 0).unwrap();
        let _ = disconnected_generator;

        grid.set_battery_policy(
            battery,
            BatteryDispatchPolicy {
                minimum_reserve_permille: 200,
                ..BatteryDispatchPolicy::default()
            },
        )
        .unwrap();
        let report = grid.tick();
        assert_eq!(report.unmet_consumer_demand, 40);

        let summary = grid.network_summary();
        assert_eq!(summary.connected_generation_capacity_per_tick, 100);
        assert_eq!(summary.connected_consumer_demand_per_tick, 140);
        assert_eq!(summary.battery_stored_energy, 500);
        assert_eq!(summary.battery_capacity, 1_000);
        assert_eq!(summary.battery_reserved_energy, 200);
        assert_eq!(summary.last_tick_unmet_consumer_demand, 40);
        assert!(summary.brownout);
    }

    #[test]
    fn zero_delivery_after_wire_rounding_does_not_consume_capacity_or_energy() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(1).unwrap();
        let consumer = grid.add_consumer(1, 1).unwrap();
        grid.connect(generator, consumer, 1, MAX_WIRE_LOSS_PERMILLE)
            .unwrap();

        let report = grid.tick();
        assert_eq!(report.generator_energy, 0);
        assert_eq!(report.consumer_energy_received, 0);
        assert_eq!(report.wire_energy_lost, 0);
        assert_eq!(report.generator_energy_curtailed, 1);
        assert!(report.is_energy_balanced());

        // The rounded-away transfer did not consume the one-unit wire budget.
        grid.set_wire_enabled(generator, consumer, false).unwrap();
        grid.set_wire_enabled(generator, consumer, true).unwrap();
        assert_eq!(grid.tick().generator_energy_curtailed, 1);
    }

    #[test]
    fn every_tick_accounts_for_generator_battery_consumer_storage_and_wire_energy() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(120).unwrap();
        let battery = grid.add_battery(500, 0, 35, 30, true).unwrap();
        let consumer = grid.add_consumer(60, 1).unwrap();
        grid.connect(generator, battery, 100, 75).unwrap();
        grid.connect(generator, consumer, 100, 125).unwrap();

        let charging_tick = grid.tick();
        assert!(charging_tick.is_energy_balanced());
        assert_eq!(
            charging_tick.source_energy_used(),
            charging_tick.accounted_energy()
        );

        grid.set_generator_output(generator, 0).unwrap();
        let discharge_tick = grid.tick();
        assert!(discharge_tick.is_energy_balanced());
        assert_eq!(
            discharge_tick.source_energy_used(),
            discharge_tick.accounted_energy()
        );
    }

    #[test]
    fn shared_wire_capacity_is_consumed_once_across_priority_dispatch() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(200).unwrap();
        let pole = grid.add_junction().unwrap();
        let low_priority = grid.add_consumer(50, 1).unwrap();
        let high_priority = grid.add_consumer(50, 8).unwrap();
        grid.connect(generator, pole, 60, 0).unwrap();
        grid.connect(pole, low_priority, 100, 0).unwrap();
        grid.connect(pole, high_priority, 100, 0).unwrap();

        let report = grid.tick();
        assert_eq!(grid.delivered_to(high_priority), 50);
        assert_eq!(grid.delivered_to(low_priority), 10);
        assert_eq!(report.consumer_energy_received, 60);
        assert_eq!(report.unmet_consumer_demand, 40);
        assert!(report.is_energy_balanced());
    }

    #[test]
    fn disconnected_battery_keeps_its_energy_and_does_not_report_discharge() {
        let mut grid = PowerGrid::new();
        let battery = grid.add_battery(200, 150, 50, 50, true).unwrap();
        let consumer = grid.add_consumer(80, 1).unwrap();

        let report = grid.tick();
        assert_eq!(report.battery_energy_discharged, 0);
        assert_eq!(report.unmet_consumer_demand, 80);
        assert_eq!(grid.battery_state(battery).unwrap().stored, 150);
        assert!(report.is_energy_balanced());
        assert_eq!(grid.delivered_to(consumer), 0);
    }

    #[test]
    fn snapshot_rejects_battery_policy_attached_to_non_battery_node() {
        let snapshot = PowerGridSnapshot {
            nodes: vec![PowerNode {
                id: PowerNodeId(7),
                kind: PowerNodeKind::Generator {
                    max_output_per_tick: 10,
                },
            }],
            wires: Vec::new(),
            battery_policies: vec![(PowerNodeId(7), BatteryDispatchPolicy::default())],
        };

        assert_eq!(
            PowerGrid::from_snapshot(snapshot).unwrap_err(),
            PowerGridError::InvalidSnapshot
        );
    }

    #[test]
    fn reserve_rounding_never_exceeds_capacity_and_uses_ceiling() {
        assert_eq!(battery_reserve_energy(1, 1), 1);
        assert_eq!(battery_reserve_energy(1_001, 1), 2);
        assert_eq!(battery_reserve_energy(u64::MAX, 1_000), u64::MAX);
    }

    #[test]
    fn unused_generator_capacity_is_reported_as_curtailed() {
        let mut grid = PowerGrid::new();
        let generator = grid.add_generator(100).unwrap();
        let consumer = grid.add_consumer(35, 1).unwrap();
        grid.connect(generator, consumer, 100, 0).unwrap();

        let report = grid.tick();
        assert_eq!(report.generator_capacity_available, 100);
        assert_eq!(report.generator_energy, 35);
        assert_eq!(report.generator_energy_curtailed, 65);
    }
}
