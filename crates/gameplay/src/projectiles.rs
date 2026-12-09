//! Bounded deterministic projectile simulation.
//!
//! Projectiles are owned by gameplay, use built-in registry definitions,
//! sweep through voxel space to avoid tunnelling, and apply damage through
//! EntityManager. Rendering and input only consume snapshots / request spawns.

use crate::{EntityId, EntityManager, Vec3};
use rustoria_content_registry::{ContentKey, EntityRegistry, ProjectileDefinition};
use rustoria_world::{World, CHUNK_HEIGHT};

pub const MAX_LIVE_PROJECTILES: usize = 128;
const PROJECTILE_STEP_SECONDS: f32 = 0.05;
const MAX_PROJECTILE_CATCH_UP_SECONDS: f32 = 0.25;
const MAX_SWEEP_STEPS: usize = 32;
const MAX_SWEEP_DISTANCE: f32 = 0.2;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ProjectileId(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectileSpawnError {
    CapacityReached,
    InvalidPosition,
    InvalidVelocity,
    InvalidArchetype,
    InvalidIdSpace,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectileImpact {
    Block {
        position: [i32; 3],
    },
    Entity {
        projectile: ProjectileId,
        target: EntityId,
        damage: u16,
    },
    Expired,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ProjectileTickReport {
    pub updated: u16,
    pub removed: u16,
    pub entity_hits: u16,
    pub block_hits: u16,
    pub damage_dealt: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectileSnapshot {
    pub id: ProjectileId,
    pub position: Vec3,
    pub velocity: Vec3,
    pub kind: rustoria_content_registry::ProjectileKind,
    pub owner: Option<EntityId>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Projectile {
    id: ProjectileId,
    position: Vec3,
    velocity: Vec3,
    definition: ProjectileDefinitionRuntime,
    owner: Option<EntityId>,
    age_ticks: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ProjectileDefinitionRuntime {
    kind: rustoria_content_registry::ProjectileKind,
    width: f32,
    height: f32,
    damage: u16,
    gravity: f32,
    lifetime_ticks: u16,
}

impl From<&ProjectileDefinition> for ProjectileDefinitionRuntime {
    fn from(value: &ProjectileDefinition) -> Self {
        Self {
            kind: value.kind,
            width: value.width,
            height: value.height,
            damage: value.base_damage,
            gravity: f32::from(value.gravity_milli) / 1000.0,
            lifetime_ticks: value.lifetime_ticks,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProjectileManager {
    projectiles: Vec<Projectile>,
    next_id: u64,
}

impl Default for ProjectileManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ProjectileManager {
    pub fn new() -> Self {
        Self {
            projectiles: Vec::with_capacity(MAX_LIVE_PROJECTILES),
            next_id: 1,
        }
    }

    pub fn len(&self) -> usize {
        self.projectiles.len()
    }
    pub fn is_empty(&self) -> bool {
        self.projectiles.is_empty()
    }

    pub fn snapshots(&self) -> impl ExactSizeIterator<Item = ProjectileSnapshot> + '_ {
        self.projectiles.iter().map(|p| ProjectileSnapshot {
            id: p.id,
            position: p.position,
            velocity: p.velocity,
            kind: p.definition.kind,
            owner: p.owner,
        })
    }

    pub fn spawn(
        &mut self,
        registry: &EntityRegistry,
        key: &ContentKey,
        position: Vec3,
        velocity: Vec3,
        owner: Option<EntityId>,
    ) -> Result<ProjectileId, ProjectileSpawnError> {
        if self.projectiles.len() >= MAX_LIVE_PROJECTILES {
            return Err(ProjectileSpawnError::CapacityReached);
        }
        if !valid_vec(position) || position.y < 0.0 || position.y >= CHUNK_HEIGHT as f32 {
            return Err(ProjectileSpawnError::InvalidPosition);
        }
        if !valid_vec(velocity) || velocity.length_squared() > 10_000.0 {
            return Err(ProjectileSpawnError::InvalidVelocity);
        }
        let definition = registry
            .projectile(key)
            .ok_or(ProjectileSpawnError::InvalidArchetype)?;
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or(ProjectileSpawnError::InvalidIdSpace)?;
        let projectile = Projectile {
            id: ProjectileId(id),
            position,
            velocity,
            definition: ProjectileDefinitionRuntime::from(definition),
            owner,
            age_ticks: 0,
        };
        self.projectiles.push(projectile);
        Ok(ProjectileId(id))
    }

    pub fn remove(&mut self, id: ProjectileId) -> bool {
        let Some(index) = self.projectiles.iter().position(|p| p.id == id) else {
            return false;
        };
        self.projectiles.swap_remove(index);
        true
    }

    /// Advances at a bounded fixed step. Each segment is swept in small
    /// increments and checks both loaded voxel blocks and live entity bounds.
    pub fn tick(
        &mut self,
        world: &World,
        entities: &mut EntityManager,
        delta_seconds: f32,
    ) -> (ProjectileTickReport, Vec<ProjectileImpact>) {
        let mut report = ProjectileTickReport::default();
        let mut impacts = Vec::new();
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
            return (report, impacts);
        }
        let mut remaining = delta_seconds.min(MAX_PROJECTILE_CATCH_UP_SECONDS);
        while remaining > 0.0 {
            let dt = remaining.min(PROJECTILE_STEP_SECONDS);
            remaining -= dt;
            let mut index = 0;
            while index < self.projectiles.len() {
                let p = &mut self.projectiles[index];
                p.age_ticks = p.age_ticks.saturating_add(1);
                p.velocity.y -= 20.0 * p.definition.gravity * dt;
                let movement = Vec3::new(p.velocity.x * dt, p.velocity.y * dt, p.velocity.z * dt);
                let distance = movement.length_squared().sqrt();
                let steps =
                    ((distance / MAX_SWEEP_DISTANCE).ceil() as usize).clamp(1, MAX_SWEEP_STEPS);
                let step = Vec3::new(
                    movement.x / steps as f32,
                    movement.y / steps as f32,
                    movement.z / steps as f32,
                );
                let mut impact = None;
                for _ in 0..steps {
                    p.position = Vec3::new(
                        p.position.x + step.x,
                        p.position.y + step.y,
                        p.position.z + step.z,
                    );
                    if !valid_vec(p.position)
                        || p.position.y < 0.0
                        || p.position.y >= CHUNK_HEIGHT as f32
                    {
                        impact = Some(ProjectileImpact::Expired);
                        break;
                    }
                    if let Some(block) = block_at(world, p.position) {
                        impact = Some(ProjectileImpact::Block { position: block });
                        break;
                    }
                    if let Some(target) = hit_entity(
                        entities,
                        p.position,
                        p.definition.width.max(p.definition.height) * 0.5,
                        p.owner,
                    ) {
                        let damage = p.definition.damage;
                        let _ =
                            entities.damage_entity(target, damage.min(u16::from(u8::MAX)) as u8);
                        impact = Some(ProjectileImpact::Entity {
                            projectile: p.id,
                            target,
                            damage,
                        });
                        break;
                    }
                }
                if let Some(hit) = impact {
                    match hit {
                        ProjectileImpact::Block { .. } => {
                            report.block_hits = report.block_hits.saturating_add(1)
                        }
                        ProjectileImpact::Entity { damage, .. } => {
                            report.entity_hits = report.entity_hits.saturating_add(1);
                            report.damage_dealt =
                                report.damage_dealt.saturating_add(u32::from(damage));
                        }
                        ProjectileImpact::Expired => {}
                    }
                    report.removed = report.removed.saturating_add(1);
                    impacts.push(hit);
                    self.projectiles.swap_remove(index);
                    continue;
                }
                if p.age_ticks >= p.definition.lifetime_ticks {
                    report.removed = report.removed.saturating_add(1);
                    impacts.push(ProjectileImpact::Expired);
                    self.projectiles.swap_remove(index);
                    continue;
                }
                report.updated = report.updated.saturating_add(1);
                index += 1;
            }
        }
        (report, impacts)
    }
}

fn valid_vec(v: Vec3) -> bool {
    v.x.is_finite()
        && v.y.is_finite()
        && v.z.is_finite()
        && v.x.abs() <= i32::MAX as f32 / 2.0
        && v.z.abs() <= i32::MAX as f32 / 2.0
}

fn block_at(world: &World, position: Vec3) -> Option<[i32; 3]> {
    let x = position.x.floor() as i32;
    let y = position.y.floor() as i32;
    let z = position.z.floor() as i32;
    if y < 0 || y >= CHUNK_HEIGHT as i32 {
        return Some([x, y, z]);
    }
    world
        .get_block(x, y as usize, z)
        .filter(|b| !b.is_air())
        .map(|_| [x, y, z])
}

fn hit_entity(
    entities: &EntityManager,
    position: Vec3,
    radius: f32,
    owner: Option<EntityId>,
) -> Option<EntityId> {
    let r2 = radius.max(0.15).powi(2);
    entities
        .snapshots()
        .filter(|e| Some(e.id) != owner)
        .find(|e| {
            let (w, h) = e.kind.dimensions();
            let dx = (position.x - e.position.x).abs();
            let dy = position.y - (e.position.y + h * 0.5);
            let dz = (position.z - e.position.z).abs();
            dx <= w * 0.5 + radius
                && dy.abs() <= h * 0.5 + radius
                && dz <= w * 0.5 + radius
                && dx * dx + dy * dy + dz * dz <= (w.max(h) * 0.5 + radius).powi(2).max(r2)
        })
        .map(|e| e.id)
}
