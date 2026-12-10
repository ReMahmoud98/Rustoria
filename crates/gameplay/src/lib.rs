//! Platform-independent gameplay primitives for the Rustoria voxel sandbox.
//! Rendering, input devices, persistence and Android lifecycle stay outside this crate.

#![forbid(unsafe_code)]

pub mod app;
pub mod content_save_migration;
pub mod controls;
pub mod dropped_items;
pub mod encounters;
pub mod entities;
pub mod inventory;
pub mod projectiles;
pub mod save;
pub mod session;
pub mod session_bundle;
pub mod structure_generation;
pub mod structure_placement;
pub mod survival;
pub mod villagers;
pub use structure_placement::{
    plan_structure_region, plan_structure_region_from_terrain,
    plan_structure_region_with_village_precedence, plan_village_region,
    plan_village_region_from_terrain, stamp_structure, stamp_structure_plan_chunk,
    stamp_village_plan, stamp_village_plan_chunk, structure_plan_chunk_edits,
    structure_plan_chunk_positions, village_plan_chunk_edits, village_plan_chunk_positions,
    StructureChunkStampReport, StructureStampError, StructureStampReport, VillageBuildingPlan,
    VillageChunkStampReport, VillagePlacementPlan, VillageStampError, VillageStampReport,
    VillageVillagerSpawn, MAX_VILLAGE_PLAN_CHUNKS, MAX_VILLAGE_STAMP_EDITS,
};
pub mod world_access;
pub use session::{StructureChunkGenerationError, VillageChunkGenerationError};

pub use dropped_items::{
    DroppedItemError, DroppedItemManager, DroppedItemSnapshot, MAX_DROPPED_ITEM_SAVE_BYTES,
    MAX_DROPPED_ITEM_STACKS, MAX_DROPPED_ITEM_STACK_SIZE,
};
pub use encounters::{
    BossEncounterError, BossEncounterEvent, BossEncounterManager, MAX_ACTIVE_BOSS_ENCOUNTERS,
};
pub use entities::{
    EntityId, EntityKind, EntityManager, EntitySaveError, EntitySnapshot, EntitySpawnError,
    EntityTickReport, NaturalSpawnBatchReport, NaturalSpawnCandidate, NaturalSpawnContext,
    MAX_LIVE_ENTITIES,
};
pub use projectiles::{
    ProjectileId, ProjectileImpact, ProjectileManager, ProjectileSaveError, ProjectileSnapshot,
    ProjectileSpawnError, ProjectileTickReport, MAX_LIVE_PROJECTILES, MAX_PROJECTILE_SAVE_BYTES,
};
pub use structure_generation::{
    StructureGenerationLedger, StructureLedgerError, MAX_PERSISTED_STRUCTURE_REGIONS,
    MAX_STRUCTURE_LEDGER_SAVE_BYTES, MAX_STRUCTURE_PLAN_CHUNKS,
};
pub use survival::{SurvivalSnapshot, SurvivalState};
pub use villagers::{
    VillagerDirective, VillagerHome, VillagerManager, VillagerMarriageStatus,
    VillagerPresentationSnapshot, VillagerRuntimeError, VillagerTickReport,
    MARRIAGE_RELATIONSHIP_THRESHOLD, MAX_PERSISTED_VILLAGE_REGIONS, MAX_VILLAGER_AGENTS,
    MAX_VILLAGER_SAVE_BYTES, VILLAGE_DAY_TICKS,
};
pub use world_access::{GameplayWorldAccess, GameplayWorldEditError};

pub use app::{
    GameFrameInput, GameFrameReport, GameplayController, InteractionFailure, InteractionOutcome,
    InteractionResult,
};

use rustoria_world::{Block, World, CHUNK_HEIGHT};

/// Fixed-step simulation clock shared by gameplay systems.
///
/// Rendering may run at any rate; simulation advances only in 1/60-second
/// steps. Catch-up is capped to eight steps per frame and accumulated time is
/// bounded to 250 ms so a suspended app cannot create an unbounded work burst.
pub const SIMULATION_STEP_SECONDS: f32 = 1.0 / 60.0;
pub const MAX_SIMULATION_STEPS_PER_FRAME: u8 = 8;
pub const MAX_ACCUMULATED_SIMULATION_SECONDS: f32 = 0.25;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SimulationClock {
    accumulator: f32,
}

impl SimulationClock {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds finite positive frame time and returns the number of fixed steps
    /// available this frame. Excessive backlog is bounded, never looped over.
    pub fn advance(&mut self, frame_delta_seconds: f32) -> u8 {
        if !frame_delta_seconds.is_finite() || frame_delta_seconds <= 0.0 {
            return 0;
        }
        self.accumulator =
            (self.accumulator + frame_delta_seconds).min(MAX_ACCUMULATED_SIMULATION_SECONDS);
        let available = (self.accumulator / SIMULATION_STEP_SECONDS).floor() as u8;
        let steps = available.min(MAX_SIMULATION_STEPS_PER_FRAME);
        self.accumulator -= steps as f32 * SIMULATION_STEP_SECONDS;
        steps
    }

    pub fn interpolation_alpha(&self) -> f32 {
        (self.accumulator / SIMULATION_STEP_SECONDS).clamp(0.0, 1.0)
    }
}

pub const PLAYER_WIDTH: f32 = 0.6;
pub const PLAYER_HEIGHT: f32 = 1.8;
pub const PLAYER_EYE_HEIGHT: f32 = 1.62;
pub const GRAVITY: f32 = 24.0;
pub const JUMP_SPEED: f32 = 8.0;
pub const MAX_INTERACTION_DISTANCE: f32 = 6.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    pub fn length_squared(self) -> f32 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }
    pub fn normalized(self) -> Self {
        let length = self.length_squared().sqrt();
        if !length.is_finite() || length <= f32::EPSILON {
            Self::default()
        } else {
            Self::new(self.x / length, self.y / length, self.z / length)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerState {
    /// Feet position, in world block coordinates.
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
}

impl PlayerState {
    pub fn spawn(position: Vec3) -> Self {
        Self {
            position,
            velocity: Vec3::default(),
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
        }
    }

    pub fn eye_position(self) -> Vec3 {
        Vec3::new(
            self.position.x,
            self.position.y + PLAYER_EYE_HEIGHT,
            self.position.z,
        )
    }

    pub fn look_direction(self) -> Vec3 {
        let yaw = self.yaw;
        let pitch = self.pitch.clamp(-1.5533, 1.5533);
        Vec3::new(
            -yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        )
        .normalized()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerInput {
    /// Horizontal movement in local coordinates, each axis clamped to [-1, 1].
    pub strafe: f32,
    pub forward: f32,
    pub jump_pressed: bool,
    pub yaw_delta: f32,
    pub pitch_delta: f32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PlayerTick {
    pub landed: bool,
    pub jumped: bool,
}

/// Small deterministic player controller. Collision uses a conservative voxel AABB.
/// The caller supplies a fixed timestep and runs this on the simulation thread.
pub fn tick_player(
    player: &mut PlayerState,
    input: PlayerInput,
    world: &World,
    dt: f32,
) -> PlayerTick {
    if !dt.is_finite() || dt <= 0.0 {
        return PlayerTick::default();
    }
    let dt = dt.min(0.05);
    player.yaw += input.yaw_delta;
    player.pitch = (player.pitch + input.pitch_delta).clamp(-1.5533, 1.5533);

    let forward = Vec3::new(-player.yaw.sin(), 0.0, player.yaw.cos());
    let right = Vec3::new(player.yaw.cos(), 0.0, player.yaw.sin());
    let strafe = input.strafe.clamp(-1.0, 1.0);
    let movement = Vec3::new(
        right.x * strafe + forward.x * input.forward.clamp(-1.0, 1.0),
        0.0,
        right.z * strafe + forward.z * input.forward.clamp(-1.0, 1.0),
    )
    .normalized();
    let in_water = intersects_water(
        world,
        player.position.x,
        player.position.y,
        player.position.z,
    );
    let speed = if in_water { 2.2 } else { 4.3 };
    player.velocity.x = movement.x * speed;
    player.velocity.z = movement.z * speed;

    let mut report = PlayerTick::default();
    if in_water {
        player.on_ground = false;
        if input.jump_pressed {
            player.velocity.y = 3.2;
            report.jumped = true;
        } else {
            // Water buoyancy offsets most gravity; drag damps vertical momentum.
            player.velocity.y =
                (player.velocity.y - GRAVITY * dt * 0.22 + 2.2 * dt).clamp(-3.5, 2.5);
            player.velocity.y *= 0.94;
        }
    } else {
        if input.jump_pressed && player.on_ground {
            player.velocity.y = JUMP_SPEED;
            player.on_ground = false;
            report.jumped = true;
        }
        player.velocity.y -= GRAVITY * dt;
    }

    // Substep each axis so a slow frame or unusually high velocity cannot
    // tunnel through a one-block wall. Missing chunks are treated as solid
    // streaming boundaries; the player waits rather than falling into void.
    let max_step = 0.20_f32;
    let steps = ((player
        .velocity
        .x
        .abs()
        .max(player.velocity.y.abs())
        .max(player.velocity.z.abs())
        * dt)
        / max_step)
        .ceil()
        .max(1.0) as u32;
    let step_dt = dt / steps as f32;
    for _ in 0..steps {
        let next_x = player.position.x + player.velocity.x * step_dt;
        if !collides(world, next_x, player.position.y, player.position.z) {
            player.position.x = next_x;
        } else {
            player.velocity.x = 0.0;
        }

        let next_z = player.position.z + player.velocity.z * step_dt;
        if !collides(world, player.position.x, player.position.y, next_z) {
            player.position.z = next_z;
        } else {
            player.velocity.z = 0.0;
        }

        let next_y = player.position.y + player.velocity.y * step_dt;
        if !collides(world, player.position.x, next_y, player.position.z) {
            player.position.y = next_y;
            if player.velocity.y < 0.0 {
                player.on_ground = false;
            }
        } else if player.velocity.y < 0.0 {
            // Resolve feet to the top of the highest intersecting voxel.
            player.position.y = next_y.ceil();
            report.landed |= !player.on_ground;
            player.on_ground = true;
            player.velocity.y = 0.0;
        } else {
            player.velocity.y = 0.0;
        }
    }
    report
}

fn intersects_water(world: &World, x: f32, feet_y: f32, z: f32) -> bool {
    let min_x = (x - PLAYER_WIDTH * 0.5).floor() as i32;
    let max_x = (x + PLAYER_WIDTH * 0.5 - 0.001).floor() as i32;
    let min_y = feet_y.floor() as i32;
    let max_y = (feet_y + PLAYER_HEIGHT - 0.001).floor() as i32;
    let min_z = (z - PLAYER_WIDTH * 0.5).floor() as i32;
    let max_z = (z + PLAYER_WIDTH * 0.5 - 0.001).floor() as i32;
    for bx in min_x..=max_x {
        for by in min_y..=max_y {
            for bz in min_z..=max_z {
                if by >= 0 && world.get_block(bx, by as usize, bz) == Some(Block::WATER) {
                    return true;
                }
            }
        }
    }
    false
}

fn collides(world: &World, x: f32, feet_y: f32, z: f32) -> bool {
    let min_x = (x - PLAYER_WIDTH * 0.5).floor() as i32;
    // A player face exactly touching a voxel face is not an overlap.
    let max_x = (x + PLAYER_WIDTH * 0.5 - 0.001).floor() as i32;
    let min_y = feet_y.floor() as i32;
    let max_y = (feet_y + PLAYER_HEIGHT - 0.001).floor() as i32;
    let min_z = (z - PLAYER_WIDTH * 0.5).floor() as i32;
    let max_z = (z + PLAYER_WIDTH * 0.5 - 0.001).floor() as i32;
    for bx in min_x..=max_x {
        for by in min_y..=max_y {
            for bz in min_z..=max_z {
                if by < 0
                    || by >= CHUNK_HEIGHT as i32
                    || world
                        .get_block(bx, by as usize, bz)
                        .map_or(true, Block::is_solid)
                {
                    return true;
                }
            }
        }
    }
    false
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BlockHit {
    pub block: Block,
    pub position: [i32; 3],
    /// The adjacent air cell on the side from which the ray entered.
    pub placement_position: [i32; 3],
    pub distance_milli: u32,
}

/// Grid DDA raycast. Returns the first loaded, non-air voxel intersected.
pub fn raycast_blocks(
    world: &World,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
) -> Option<BlockHit> {
    if !origin.x.is_finite()
        || !origin.y.is_finite()
        || !origin.z.is_finite()
        || !max_distance.is_finite()
        || max_distance <= 0.0
        || origin.x < i32::MIN as f32
        || origin.x > i32::MAX as f32
        || origin.y < i32::MIN as f32
        || origin.y > i32::MAX as f32
        || origin.z < i32::MIN as f32
        || origin.z > i32::MAX as f32
    {
        return None;
    }
    let direction = direction.normalized();
    if direction.length_squared() <= f32::EPSILON {
        return None;
    }

    let mut cell = [
        origin.x.floor() as i32,
        origin.y.floor() as i32,
        origin.z.floor() as i32,
    ];
    let step = [sign(direction.x), sign(direction.y), sign(direction.z)];
    let delta = [
        inv_abs(direction.x),
        inv_abs(direction.y),
        inv_abs(direction.z),
    ];
    let mut t_max = [
        first_boundary(origin.x, direction.x, cell[0], step[0]),
        first_boundary(origin.y, direction.y, cell[1], step[1]),
        first_boundary(origin.z, direction.z, cell[2], step[2]),
    ];
    let mut entered_from = cell;
    let mut distance = 0.0f32;

    loop {
        if cell[1] >= 0 && cell[1] < CHUNK_HEIGHT as i32 {
            if let Some(block) = world.get_block(cell[0], cell[1] as usize, cell[2]) {
                if !block.is_air() {
                    return Some(BlockHit {
                        block,
                        position: cell,
                        placement_position: entered_from,
                        distance_milli: (distance * 1000.0).round() as u32,
                    });
                }
            }
        }
        let axis = if t_max[0] <= t_max[1] && t_max[0] <= t_max[2] {
            0
        } else if t_max[1] <= t_max[2] {
            1
        } else {
            2
        };
        distance = t_max[axis];
        if !distance.is_finite() || distance > max_distance {
            return None;
        }
        entered_from = cell;
        cell[axis] = cell[axis].checked_add(step[axis])?;
        t_max[axis] += delta[axis];
    }
}

fn sign(value: f32) -> i32 {
    if value > 0.0 {
        1
    } else if value < 0.0 {
        -1
    } else {
        0
    }
}
fn inv_abs(value: f32) -> f32 {
    if value.abs() <= f32::EPSILON {
        f32::INFINITY
    } else {
        1.0 / value.abs()
    }
}
fn first_boundary(origin: f32, direction: f32, cell: i32, step: i32) -> f32 {
    if step > 0 {
        (cell as f32 + 1.0 - origin) / direction
    } else if step < 0 {
        (origin - cell as f32) / -direction
    } else {
        f32::INFINITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_world::{Chunk, ChunkPosition};

    fn flat_world() -> World {
        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, Block::STONE);
            }
        }
        chunk.set(4, 1, 2, Block::DIRT);
        world.insert_chunk(chunk);
        world
    }

    #[test]
    fn simulation_clock_accumulates_fractional_frames() {
        let mut clock = SimulationClock::new();
        assert_eq!(clock.advance(1.0 / 120.0), 0);
        assert_eq!(clock.advance(1.0 / 120.0), 1);
        assert!(clock.interpolation_alpha() < 0.001);
    }

    #[test]
    fn simulation_clock_bounds_catch_up_work_and_backlog() {
        let mut clock = SimulationClock::new();
        assert_eq!(clock.advance(10.0), MAX_SIMULATION_STEPS_PER_FRAME);
        assert!(clock.interpolation_alpha() <= 1.0);
        assert_eq!(clock.advance(f32::NAN), 0);
        assert_eq!(clock.advance(-1.0), 0);
    }

    #[test]
    fn raycast_hits_first_block_and_reports_placement_cell() {
        let hit = raycast_blocks(
            &flat_world(),
            Vec3::new(2.5, 1.5, 2.5),
            Vec3::new(1.0, 0.0, 0.0),
            6.0,
        )
        .unwrap();
        assert_eq!(hit.position, [4, 1, 2]);
        assert_eq!(hit.placement_position, [3, 1, 2]);
        assert_eq!(hit.block, Block::DIRT);
    }

    #[test]
    fn raycast_rejects_zero_direction_and_invalid_range() {
        let world = flat_world();
        assert!(raycast_blocks(&world, Vec3::new(0.0, 2.0, 0.0), Vec3::default(), 5.0).is_none());
        assert!(raycast_blocks(
            &world,
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            f32::NAN
        )
        .is_none());
    }

    #[test]
    fn player_stays_on_floor_after_gravity_settles() {
        let world = flat_world();
        let mut player = PlayerState::spawn(Vec3::new(2.5, 1.0, 2.5));
        for _ in 0..30 {
            tick_player(&mut player, PlayerInput::default(), &world, 1.0 / 60.0);
        }
        assert!(player.on_ground);
        assert!((player.position.y - 1.0).abs() < 0.001);
    }

    #[test]
    fn horizontal_collision_stops_player_before_wall() {
        let mut world = flat_world();
        let wall = world.get_chunk_mut(ChunkPosition::default()).unwrap();
        wall.set(3, 1, 2, Block::STONE);
        wall.set(3, 2, 2, Block::STONE);
        let mut player = PlayerState::spawn(Vec3::new(2.5, 1.0, 2.5));
        player.on_ground = true;
        tick_player(
            &mut player,
            PlayerInput {
                strafe: 1.0,
                ..PlayerInput::default()
            },
            &world,
            0.05,
        );
        // Substeps may advance partway to the wall, but never penetrate it.
        assert!(player.position.x > 2.5 && player.position.x < 2.7);
        assert_eq!(player.velocity.x, 0.0);
    }

    #[test]
    fn unloaded_chunk_edge_blocks_movement_without_coordinate_wrap() {
        let mut world = World::new();
        let mut current = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                current.set(x, 0, z, Block::STONE);
            }
        }
        world.insert_chunk(current);
        let mut player = PlayerState::spawn(Vec3::new(15.5, 1.0, 8.5));
        player.on_ground = true;
        tick_player(
            &mut player,
            PlayerInput {
                strafe: 1.0,
                ..PlayerInput::default()
            },
            &world,
            0.05,
        );
        assert!(player.position.x > 15.5 && player.position.x < 15.7);
        assert_eq!(player.velocity.x, 0.0);
    }

    #[test]
    fn loaded_neighbor_chunk_collision_works_across_negative_seam() {
        let mut world = World::new();
        let mut negative = Chunk::new(ChunkPosition { x: -1, z: 0 });
        let mut zero = Chunk::new(ChunkPosition { x: 0, z: 0 });
        for z in 0..16 {
            for x in 0..16 {
                negative.set(x, 0, z, Block::STONE);
                zero.set(x, 0, z, Block::STONE);
            }
        }
        zero.set(0, 1, 8, Block::STONE);
        zero.set(0, 2, 8, Block::STONE);
        world.insert_chunk(negative);
        world.insert_chunk(zero);
        let mut player = PlayerState::spawn(Vec3::new(-0.5, 1.0, 8.5));
        player.on_ground = true;
        tick_player(
            &mut player,
            PlayerInput {
                strafe: 1.0,
                ..PlayerInput::default()
            },
            &world,
            0.05,
        );
        assert!(player.position.x > -0.5 && player.position.x < -0.3);
        assert_eq!(player.velocity.x, 0.0);
    }

    #[test]
    fn ceiling_collision_cancels_upward_velocity() {
        let mut world = flat_world();
        world
            .get_chunk_mut(ChunkPosition::default())
            .unwrap()
            .set(2, 3, 2, Block::STONE);
        let mut player = PlayerState::spawn(Vec3::new(2.5, 1.0, 2.5));
        player.on_ground = true;
        tick_player(
            &mut player,
            PlayerInput {
                jump_pressed: true,
                ..PlayerInput::default()
            },
            &world,
            0.05,
        );
        assert_eq!(player.velocity.y, 0.0);
        assert!(player.position.y <= 1.201);
    }

    #[test]
    fn jump_only_triggers_while_grounded() {
        let world = flat_world();
        let mut player = PlayerState::spawn(Vec3::new(2.5, 1.0, 2.5));
        player.on_ground = true;
        let result = tick_player(
            &mut player,
            PlayerInput {
                jump_pressed: true,
                ..PlayerInput::default()
            },
            &world,
            1.0 / 60.0,
        );
        assert!(result.jumped);
        assert!(
            !tick_player(
                &mut player,
                PlayerInput {
                    jump_pressed: true,
                    ..PlayerInput::default()
                },
                &world,
                1.0 / 60.0
            )
            .jumped
        );
    }
    #[test]
    fn water_is_passable_and_jump_applies_a_swim_impulse() {
        let mut world = flat_world();
        let chunk = world.get_chunk_mut(ChunkPosition::default()).unwrap();
        for y in 1..=3 {
            chunk.set(2, y, 2, Block::WATER);
        }
        let mut player = PlayerState::spawn(Vec3::new(2.5, 1.0, 2.5));
        let result = tick_player(
            &mut player,
            PlayerInput {
                jump_pressed: true,
                ..PlayerInput::default()
            },
            &world,
            1.0 / 60.0,
        );
        assert!(result.jumped);
        assert!(player.position.y > 1.0);
        assert!(player.velocity.y > 0.0);
    }

    #[test]
    fn water_drag_reduces_downward_velocity_without_solid_collision() {
        let mut world = flat_world();
        let chunk = world.get_chunk_mut(ChunkPosition::default()).unwrap();
        for y in 2..=3 {
            chunk.set(2, y, 2, Block::WATER);
        }
        let mut player = PlayerState::spawn(Vec3::new(2.5, 2.0, 2.5));
        player.velocity.y = -4.0;
        tick_player(&mut player, PlayerInput::default(), &world, 1.0 / 60.0);
        assert!(player.velocity.y > -4.0);
        assert!(player.position.y > 1.9);
    }
}
