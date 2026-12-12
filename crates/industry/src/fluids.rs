//! Bounded, deterministic fluid-tank and pipe-network transfers.

use std::collections::{BTreeMap, VecDeque};

pub const MAX_FLUID_TANKS: usize = 256;
pub const MAX_FLUID_PIPES: usize = 512;
pub const MAX_FLUID_REQUESTS_PER_TICK: usize = 256;

/// Bounded adjacency index shared by the deterministic fluid traversal.
type FluidEdge = (FluidTankId, FluidTankId);
type FluidNeighbor = (FluidTankId, FluidEdge);
type FluidAdjacency = BTreeMap<FluidTankId, Vec<FluidNeighbor>>;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FluidKind {
    Water,
    Lava,
    Oil,
    Steam,
    Biofuel,
    Diesel,
}

/// Allowed direction for flow through a pipe or manually operated valve.
/// Forward and Reverse are relative to the pipe's canonical (lower-ID) `a`
/// endpoint and canonical (higher-ID) `b` endpoint.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FluidFlowDirection {
    #[default]
    Bidirectional,
    Forward,
    Reverse,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct FluidTankId(pub u32);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FluidTank {
    pub id: FluidTankId,
    pub capacity_mb: u32,
    pub amount_mb: u32,
    pub fluid: Option<FluidKind>,
    pub max_in_per_tick_mb: u32,
    pub max_out_per_tick_mb: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FluidPipe {
    pub a: FluidTankId,
    pub b: FluidTankId,
    pub capacity_per_tick_mb: u32,
    pub enabled: bool,
    pub flow_direction: FluidFlowDirection,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FluidTransferRequest {
    pub source: FluidTankId,
    pub destination: FluidTankId,
    pub amount_mb: u32,
    pub priority: u8,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FluidTickReport {
    pub transferred_mb: u64,
    pub completed_requests: u16,
    pub blocked_requests: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FluidNetworkError {
    TankLimitReached,
    PipeLimitReached,
    RequestLimitReached,
    UnknownTank,
    InvalidTankState,
    InvalidPipe,
    DuplicatePipe,
    InvalidRequest,
    InvalidSnapshot,
}

#[derive(Clone, Debug, Default)]
pub struct FluidNetwork {
    tanks: BTreeMap<FluidTankId, FluidTank>,
    pipes: BTreeMap<(FluidTankId, FluidTankId), FluidPipe>,
    requests: Vec<FluidTransferRequest>,
    next_tank_id: u32,
    // Pipe topology and valve direction remain stable between fluid ticks.
    adjacency_cache: Option<FluidAdjacency>,
}

/// Version-independent, deterministic save representation for a fluid network.
/// Queued transfer requests and cached adjacency are intentionally transient.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FluidNetworkSnapshot {
    pub tanks: Vec<FluidTank>,
    pub pipes: Vec<FluidPipe>,
    pub next_tank_id: u32,
}

impl FluidNetwork {
    pub fn new() -> Self {
        Self::default()
    }

    /// Captures the authoritative tank/pipe state in stable ID order.
    /// Pending requests are per-tick commands and are deliberately not saved.
    pub fn snapshot(&self) -> FluidNetworkSnapshot {
        FluidNetworkSnapshot {
            tanks: self.tanks.values().cloned().collect(),
            pipes: self.pipes.values().copied().collect(),
            next_tank_id: self.next_tank_id,
        }
    }

    /// Restores a bounded fluid network and rebuilds its transient topology cache lazily.
    pub fn from_snapshot(snapshot: FluidNetworkSnapshot) -> Result<Self, FluidNetworkError> {
        if snapshot.tanks.len() > MAX_FLUID_TANKS || snapshot.pipes.len() > MAX_FLUID_PIPES {
            return Err(FluidNetworkError::InvalidSnapshot);
        }

        let mut tanks = BTreeMap::new();
        let mut maximum_id = None;
        for tank in snapshot.tanks {
            if tank.amount_mb > tank.capacity_mb
                || (tank.amount_mb == 0 && tank.fluid.is_some())
                || (tank.amount_mb > 0 && tank.fluid.is_none())
                || tanks.insert(tank.id, tank.clone()).is_some()
            {
                return Err(FluidNetworkError::InvalidSnapshot);
            }
            maximum_id = Some(maximum_id.map_or(tank.id.0, |value: u32| value.max(tank.id.0)));
        }

        if maximum_id.is_some_and(|maximum| snapshot.next_tank_id <= maximum) {
            return Err(FluidNetworkError::InvalidSnapshot);
        }

        let mut pipes = BTreeMap::new();
        for pipe in snapshot.pipes {
            if pipe.a >= pipe.b
                || pipe.capacity_per_tick_mb == 0
                || !tanks.contains_key(&pipe.a)
                || !tanks.contains_key(&pipe.b)
                || pipes.insert((pipe.a, pipe.b), pipe).is_some()
            {
                return Err(FluidNetworkError::InvalidSnapshot);
            }
        }

        Ok(Self {
            tanks,
            pipes,
            requests: Vec::new(),
            next_tank_id: snapshot.next_tank_id,
            adjacency_cache: None,
        })
    }

    pub fn add_tank(
        &mut self,
        capacity_mb: u32,
        fluid: Option<FluidKind>,
        amount_mb: u32,
        max_in_per_tick_mb: u32,
        max_out_per_tick_mb: u32,
    ) -> Result<FluidTankId, FluidNetworkError> {
        if self.tanks.len() >= MAX_FLUID_TANKS {
            return Err(FluidNetworkError::TankLimitReached);
        }
        if amount_mb > capacity_mb
            || (amount_mb == 0 && fluid.is_some())
            || (amount_mb > 0 && fluid.is_none())
        {
            return Err(FluidNetworkError::InvalidTankState);
        }
        let id = FluidTankId(self.next_tank_id);
        self.next_tank_id = self
            .next_tank_id
            .checked_add(1)
            .ok_or(FluidNetworkError::TankLimitReached)?;
        self.tanks.insert(
            id,
            FluidTank {
                id,
                capacity_mb,
                amount_mb,
                fluid,
                max_in_per_tick_mb,
                max_out_per_tick_mb,
            },
        );
        self.adjacency_cache = None;
        Ok(id)
    }

    pub fn connect(
        &mut self,
        a: FluidTankId,
        b: FluidTankId,
        capacity_per_tick_mb: u32,
    ) -> Result<(), FluidNetworkError> {
        if a == b || capacity_per_tick_mb == 0 {
            return Err(FluidNetworkError::InvalidPipe);
        }
        if !self.tanks.contains_key(&a) || !self.tanks.contains_key(&b) {
            return Err(FluidNetworkError::UnknownTank);
        }
        let key = ordered_pair(a, b);
        if self.pipes.contains_key(&key) {
            return Err(FluidNetworkError::DuplicatePipe);
        }
        if self.pipes.len() >= MAX_FLUID_PIPES {
            return Err(FluidNetworkError::PipeLimitReached);
        }
        self.pipes.insert(
            key,
            FluidPipe {
                a: key.0,
                b: key.1,
                capacity_per_tick_mb,
                enabled: true,
                flow_direction: FluidFlowDirection::Bidirectional,
            },
        );
        self.adjacency_cache = None;
        Ok(())
    }

    pub fn set_pipe_enabled(
        &mut self,
        a: FluidTankId,
        b: FluidTankId,
        enabled: bool,
    ) -> Result<(), FluidNetworkError> {
        let pipe = self
            .pipes
            .get_mut(&ordered_pair(a, b))
            .ok_or(FluidNetworkError::InvalidPipe)?;
        if pipe.enabled != enabled {
            pipe.enabled = enabled;
            self.adjacency_cache = None;
        }
        Ok(())
    }

    /// Sets a pipe's valve direction. Direction is relative to the canonical
    /// endpoint order, so the same setting is stable regardless of call order.
    pub fn set_pipe_flow_direction(
        &mut self,
        a: FluidTankId,
        b: FluidTankId,
        direction: FluidFlowDirection,
    ) -> Result<(), FluidNetworkError> {
        let pipe = self
            .pipes
            .get_mut(&ordered_pair(a, b))
            .ok_or(FluidNetworkError::InvalidPipe)?;
        if pipe.flow_direction != direction {
            pipe.flow_direction = direction;
            self.adjacency_cache = None;
        }
        Ok(())
    }

    pub fn request_transfer(
        &mut self,
        source: FluidTankId,
        destination: FluidTankId,
        amount_mb: u32,
        priority: u8,
    ) -> Result<(), FluidNetworkError> {
        if source == destination || amount_mb == 0 {
            return Err(FluidNetworkError::InvalidRequest);
        }
        if !self.tanks.contains_key(&source) || !self.tanks.contains_key(&destination) {
            return Err(FluidNetworkError::UnknownTank);
        }
        if self.requests.len() >= MAX_FLUID_REQUESTS_PER_TICK {
            return Err(FluidNetworkError::RequestLimitReached);
        }
        self.requests.push(FluidTransferRequest {
            source,
            destination,
            amount_mb,
            priority,
        });
        Ok(())
    }

    pub fn tank(&self, id: FluidTankId) -> Option<&FluidTank> {
        self.tanks.get(&id)
    }

    pub fn pipe_count(&self) -> usize {
        self.pipes.len()
    }
    pub fn tank_count(&self) -> usize {
        self.tanks.len()
    }

    /// Resolves queued pump/pipe transfers in deterministic priority and ID
    /// order. Every tank and pipe has a shared per-tick flow budget.
    pub fn tick(&mut self) -> FluidTickReport {
        let mut report = FluidTickReport::default();
        let mut requests = std::mem::take(&mut self.requests);
        requests.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| a.source.cmp(&b.source))
                .then_with(|| a.destination.cmp(&b.destination))
        });
        if self.adjacency_cache.is_none() {
            self.adjacency_cache = Some(self.build_adjacency());
        }
        let adjacency = self
            .adjacency_cache
            .as_ref()
            .expect("fluid adjacency cache initialized");
        let mut pipe_remaining: BTreeMap<_, _> = self
            .pipes
            .iter()
            .filter(|(_, pipe)| pipe.enabled)
            .map(|(key, pipe)| (*key, pipe.capacity_per_tick_mb))
            .collect();
        let mut tank_in_remaining: BTreeMap<_, _> = self
            .tanks
            .iter()
            .map(|(id, tank)| (*id, tank.max_in_per_tick_mb))
            .collect();
        let mut tank_out_remaining: BTreeMap<_, _> = self
            .tanks
            .iter()
            .map(|(id, tank)| (*id, tank.max_out_per_tick_mb))
            .collect();

        for request in requests {
            let Some(path) = find_path(request.source, request.destination, &adjacency) else {
                report.blocked_requests = report.blocked_requests.saturating_add(1);
                continue;
            };
            let source = self
                .tanks
                .get(&request.source)
                .expect("validated request source");
            let destination = self
                .tanks
                .get(&request.destination)
                .expect("validated request destination");
            if source.amount_mb == 0
                || destination.fluid.is_some() && destination.fluid != source.fluid
            {
                report.blocked_requests = report.blocked_requests.saturating_add(1);
                continue;
            }
            let source_budget = tank_out_remaining
                .get(&request.source)
                .copied()
                .unwrap_or(0);
            let destination_budget = tank_in_remaining
                .get(&request.destination)
                .copied()
                .unwrap_or(0);
            let destination_room = destination
                .capacity_mb
                .saturating_sub(destination.amount_mb);
            let pipe_budget = path
                .iter()
                .map(|edge| pipe_remaining.get(edge).copied().unwrap_or(0))
                .min()
                .unwrap_or(0);
            let amount = request
                .amount_mb
                .min(source.amount_mb)
                .min(destination_room)
                .min(source_budget)
                .min(destination_budget)
                .min(pipe_budget);
            if amount == 0 {
                report.blocked_requests = report.blocked_requests.saturating_add(1);
                continue;
            }
            let fluid = source.fluid;
            if let Some(source) = self.tanks.get_mut(&request.source) {
                source.amount_mb -= amount;
                if source.amount_mb == 0 {
                    source.fluid = None;
                }
            }
            if let Some(destination) = self.tanks.get_mut(&request.destination) {
                destination.amount_mb += amount;
                if destination.fluid.is_none() {
                    destination.fluid = fluid;
                }
            }
            *tank_out_remaining.entry(request.source).or_default() -= amount;
            *tank_in_remaining.entry(request.destination).or_default() -= amount;
            for edge in path {
                if let Some(remaining) = pipe_remaining.get_mut(&edge) {
                    *remaining = remaining.saturating_sub(amount);
                }
            }
            report.transferred_mb = report.transferred_mb.saturating_add(u64::from(amount));
            report.completed_requests = report.completed_requests.saturating_add(1);
        }
        report
    }

    fn build_adjacency(&self) -> FluidAdjacency {
        let mut adjacency: BTreeMap<_, Vec<_>> =
            self.tanks.keys().map(|id| (*id, Vec::new())).collect();
        for (key, pipe) in &self.pipes {
            if !pipe.enabled {
                continue;
            }
            match pipe.flow_direction {
                FluidFlowDirection::Bidirectional => {
                    adjacency.entry(key.0).or_default().push((key.1, *key));
                    adjacency.entry(key.1).or_default().push((key.0, *key));
                }
                FluidFlowDirection::Forward => {
                    adjacency.entry(key.0).or_default().push((key.1, *key));
                }
                FluidFlowDirection::Reverse => {
                    adjacency.entry(key.1).or_default().push((key.0, *key));
                }
            }
        }
        for neighbors in adjacency.values_mut() {
            neighbors.sort_by_key(|neighbor| neighbor.0);
        }
        adjacency
    }
}

fn ordered_pair(a: FluidTankId, b: FluidTankId) -> (FluidTankId, FluidTankId) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn find_path(
    start: FluidTankId,
    goal: FluidTankId,
    adjacency: &FluidAdjacency,
) -> Option<Vec<(FluidTankId, FluidTankId)>> {
    let mut queue = VecDeque::new();
    let mut paths = BTreeMap::new();
    paths.insert(start, Vec::new());
    queue.push_back(start);
    while let Some(current) = queue.pop_front() {
        if current == goal {
            return paths.remove(&goal);
        }
        for (neighbor, edge) in adjacency.get(&current)? {
            if paths.contains_key(neighbor) {
                continue;
            }
            let mut path = paths.get(&current)?.clone();
            path.push(*edge);
            paths.insert(*neighbor, path);
            queue.push_back(*neighbor);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_round_trip_preserves_tanks_pipes_valves_and_next_id() {
        let mut network = FluidNetwork::new();
        let source = network
            .add_tank(800, Some(FluidKind::Water), 500, 300, 250)
            .unwrap();
        let destination = network.add_tank(900, None, 0, 400, 350).unwrap();
        network.connect(source, destination, 200).unwrap();
        network
            .set_pipe_flow_direction(source, destination, FluidFlowDirection::Forward)
            .unwrap();
        network
            .set_pipe_enabled(source, destination, false)
            .unwrap();

        let restored = FluidNetwork::from_snapshot(network.snapshot()).unwrap();
        assert_eq!(restored.tank_count(), 2);
        assert_eq!(restored.pipe_count(), 1);
        assert_eq!(restored.tank(source), network.tank(source));
        assert_eq!(restored.tank(destination), network.tank(destination));
        assert_eq!(restored.snapshot(), network.snapshot());
        assert!(restored.adjacency_cache.is_none());

        let next = FluidNetwork::from_snapshot(restored.snapshot())
            .unwrap()
            .add_tank(100, None, 0, 10, 10)
            .unwrap();
        assert_eq!(next, FluidTankId(2));
    }

    #[test]
    fn snapshot_rejects_invalid_tank_state_duplicate_ids_and_bad_pipes() {
        let invalid_tank = FluidNetworkSnapshot {
            tanks: vec![FluidTank {
                id: FluidTankId(0),
                capacity_mb: 10,
                amount_mb: 11,
                fluid: Some(FluidKind::Water),
                max_in_per_tick_mb: 10,
                max_out_per_tick_mb: 10,
            }],
            pipes: Vec::new(),
            next_tank_id: 1,
        };
        assert_eq!(
            FluidNetwork::from_snapshot(invalid_tank).unwrap_err(),
            FluidNetworkError::InvalidSnapshot
        );

        let duplicate_ids = FluidNetworkSnapshot {
            tanks: vec![
                FluidTank {
                    id: FluidTankId(0),
                    capacity_mb: 10,
                    amount_mb: 0,
                    fluid: None,
                    max_in_per_tick_mb: 10,
                    max_out_per_tick_mb: 10,
                },
                FluidTank {
                    id: FluidTankId(0),
                    capacity_mb: 10,
                    amount_mb: 0,
                    fluid: None,
                    max_in_per_tick_mb: 10,
                    max_out_per_tick_mb: 10,
                },
            ],
            pipes: Vec::new(),
            next_tank_id: 1,
        };
        assert_eq!(
            FluidNetwork::from_snapshot(duplicate_ids).unwrap_err(),
            FluidNetworkError::InvalidSnapshot
        );

        let missing_endpoint = FluidNetworkSnapshot {
            tanks: vec![FluidTank {
                id: FluidTankId(0),
                capacity_mb: 10,
                amount_mb: 0,
                fluid: None,
                max_in_per_tick_mb: 10,
                max_out_per_tick_mb: 10,
            }],
            pipes: vec![FluidPipe {
                a: FluidTankId(0),
                b: FluidTankId(1),
                capacity_per_tick_mb: 5,
                enabled: true,
                flow_direction: FluidFlowDirection::Bidirectional,
            }],
            next_tank_id: 1,
        };
        assert_eq!(
            FluidNetwork::from_snapshot(missing_endpoint).unwrap_err(),
            FluidNetworkError::InvalidSnapshot
        );
    }

    #[test]
    fn cached_adjacency_tracks_pipe_enable_and_valve_direction_changes() {
        let mut network = FluidNetwork::new();
        let source = network
            .add_tank(500, Some(FluidKind::Water), 300, 300, 300)
            .unwrap();
        let destination = network.add_tank(500, None, 0, 300, 300).unwrap();
        network.connect(source, destination, 200).unwrap();
        assert!(network.adjacency_cache.is_none());

        network
            .request_transfer(source, destination, 100, 1)
            .unwrap();
        assert_eq!(network.tick().transferred_mb, 100);
        assert!(network.adjacency_cache.is_some());

        network
            .set_pipe_enabled(source, destination, false)
            .unwrap();
        assert!(network.adjacency_cache.is_none());
        network
            .request_transfer(source, destination, 100, 1)
            .unwrap();
        assert_eq!(network.tick().transferred_mb, 0);

        network.set_pipe_enabled(source, destination, true).unwrap();
        network
            .set_pipe_flow_direction(source, destination, FluidFlowDirection::Reverse)
            .unwrap();
        assert!(network.adjacency_cache.is_none());
        network
            .request_transfer(source, destination, 100, 1)
            .unwrap();
        assert_eq!(network.tick().transferred_mb, 0);
    }

    #[test]
    fn transfer_moves_only_requested_fluid_and_respects_pipe_capacity() {
        let mut network = FluidNetwork::new();
        let source = network
            .add_tank(1_000, Some(FluidKind::Water), 800, 800, 800)
            .unwrap();
        let destination = network.add_tank(1_000, None, 0, 500, 500).unwrap();
        network.connect(source, destination, 300).unwrap();
        network
            .request_transfer(source, destination, 700, 1)
            .unwrap();
        let report = network.tick();
        assert_eq!(report.transferred_mb, 300);
        assert_eq!(network.tank(source).unwrap().amount_mb, 500);
        assert_eq!(network.tank(destination).unwrap().amount_mb, 300);
        assert_eq!(
            network.tank(destination).unwrap().fluid,
            Some(FluidKind::Water)
        );
    }

    #[test]
    fn incompatible_fluids_never_mix() {
        let mut network = FluidNetwork::new();
        let water = network
            .add_tank(500, Some(FluidKind::Water), 200, 200, 200)
            .unwrap();
        let oil = network
            .add_tank(500, Some(FluidKind::Oil), 100, 200, 200)
            .unwrap();
        network.connect(water, oil, 200).unwrap();
        network.request_transfer(water, oil, 100, 1).unwrap();
        let report = network.tick();
        assert_eq!(report.transferred_mb, 0);
        assert_eq!(report.blocked_requests, 1);
        assert_eq!(network.tank(water).unwrap().amount_mb, 200);
        assert_eq!(network.tank(oil).unwrap().amount_mb, 100);
    }

    #[test]
    fn tank_flow_limits_are_shared_across_requests() {
        let mut network = FluidNetwork::new();
        let source = network
            .add_tank(1_000, Some(FluidKind::Diesel), 500, 500, 100)
            .unwrap();
        let first = network.add_tank(500, None, 0, 500, 500).unwrap();
        let second = network.add_tank(500, None, 0, 500, 500).unwrap();
        network.connect(source, first, 500).unwrap();
        network.connect(source, second, 500).unwrap();
        network.request_transfer(source, first, 100, 1).unwrap();
        network.request_transfer(source, second, 100, 1).unwrap();
        let report = network.tick();
        assert_eq!(report.transferred_mb, 100);
        assert_eq!(network.tank(source).unwrap().amount_mb, 400);
    }

    #[test]
    fn disabled_pipe_blocks_transfer_without_destroying_topology() {
        let mut network = FluidNetwork::new();
        let source = network
            .add_tank(500, Some(FluidKind::Lava), 200, 200, 200)
            .unwrap();
        let destination = network.add_tank(500, None, 0, 200, 200).unwrap();
        network.connect(source, destination, 200).unwrap();
        network
            .set_pipe_enabled(source, destination, false)
            .unwrap();
        network
            .request_transfer(source, destination, 100, 1)
            .unwrap();
        let report = network.tick();
        assert_eq!(report.transferred_mb, 0);
        assert_eq!(report.blocked_requests, 1);
        assert_eq!(network.pipe_count(), 1);
    }

    #[test]
    fn valve_direction_blocks_reverse_flow_and_can_be_reversed() {
        let mut network = FluidNetwork::new();
        let low_id = network
            .add_tank(500, Some(FluidKind::Water), 300, 300, 300)
            .unwrap();
        let high_id = network.add_tank(500, None, 0, 300, 300).unwrap();
        network.connect(high_id, low_id, 200).unwrap();
        network
            .set_pipe_flow_direction(high_id, low_id, FluidFlowDirection::Forward)
            .unwrap();

        // The canonical lower-ID endpoint is low_id, so Forward permits
        // low_id -> high_id even though connect() was called in reverse order.
        network.request_transfer(low_id, high_id, 100, 1).unwrap();
        let forward = network.tick();
        assert_eq!(forward.transferred_mb, 100);
        assert_eq!(network.tank(high_id).unwrap().amount_mb, 100);

        // Reverse flow is now blocked until the valve is switched.
        network.request_transfer(high_id, low_id, 100, 1).unwrap();
        let blocked = network.tick();
        assert_eq!(blocked.transferred_mb, 0);
        assert_eq!(blocked.blocked_requests, 1);

        network
            .set_pipe_flow_direction(high_id, low_id, FluidFlowDirection::Reverse)
            .unwrap();
        network.request_transfer(high_id, low_id, 100, 1).unwrap();
        let flowing = network.tick();
        assert_eq!(flowing.transferred_mb, 100);
        assert_eq!(network.tank(high_id).unwrap().amount_mb, 0);
    }

    #[test]
    fn higher_priority_fluid_request_uses_shared_pipe_capacity_first() {
        let mut network = FluidNetwork::new();
        let source = network
            .add_tank(1_000, Some(FluidKind::Water), 500, 500, 500)
            .unwrap();
        let low = network.add_tank(500, None, 0, 500, 500).unwrap();
        let high = network.add_tank(500, None, 0, 500, 500).unwrap();
        network.connect(source, low, 100).unwrap();
        network.connect(source, high, 100).unwrap();
        network.request_transfer(source, low, 100, 1).unwrap();
        network.request_transfer(source, high, 100, 8).unwrap();
        let report = network.tick();
        assert_eq!(report.transferred_mb, 200);
        assert_eq!(network.tank(high).unwrap().amount_mb, 100);
        assert_eq!(network.tank(low).unwrap().amount_mb, 100);
    }

    #[test]
    fn empty_tank_clears_fluid_identity() {
        let mut network = FluidNetwork::new();
        let source = network
            .add_tank(100, Some(FluidKind::Steam), 50, 50, 50)
            .unwrap();
        let destination = network.add_tank(100, None, 0, 50, 50).unwrap();
        network.connect(source, destination, 50).unwrap();
        network
            .request_transfer(source, destination, 50, 1)
            .unwrap();
        network.tick();
        assert_eq!(network.tank(source).unwrap().fluid, None);
        assert_eq!(
            network.tank(destination).unwrap().fluid,
            Some(FluidKind::Steam)
        );
    }
}
