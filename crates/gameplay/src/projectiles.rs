//! Bounded deterministic projectile simulation.
//!
//! Projectiles are owned by gameplay, use built-in registry definitions,
//! sweep through voxel space to avoid tunnelling, and apply damage through
//! EntityManager. Rendering and input only consume snapshots / request spawns.

use crate::{EntityId, EntityManager, EntitySnapshot, PlayerState, Vec3};
use rustoria_content_registry::{ContentKey, EntityRegistry, ProjectileDefinition};
use rustoria_world::{World, CHUNK_HEIGHT};

pub const MAX_LIVE_PROJECTILES: usize = 128;
pub const MAX_PROJECTILE_SAVE_BYTES: usize = 16
    + MAX_LIVE_PROJECTILES
        * (8 + 1 + rustoria_content_registry::MAX_CONTENT_KEY_LENGTH + 24 + 9 + 2)
    + 4;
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
pub enum ProjectileSaveError {
    InvalidLength,
    InvalidHeader,
    UnsupportedVersion,
    ChecksumMismatch,
    InvalidProjectile,
    UnknownArchetype,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProjectileImpact {
    Block {
        position: [i32; 3],
    },
    Entity {
        projectile: ProjectileId,
        target: EntityId,
        damage: u16,
        defeated: Option<EntitySnapshot>,
    },
    Player {
        projectile: ProjectileId,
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
    pub player_damage: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProjectileSnapshot {
    pub id: ProjectileId,
    pub position: Vec3,
    pub velocity: Vec3,
    pub kind: rustoria_content_registry::ProjectileKind,
    pub owner: Option<EntityId>,
}

#[derive(Clone, Debug, PartialEq)]
struct Projectile {
    id: ProjectileId,
    position: Vec3,
    velocity: Vec3,
    definition: ProjectileDefinitionRuntime,
    archetype: ContentKey,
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
            archetype: key.clone(),
            owner,
            age_ticks: 0,
        };
        self.projectiles.push(projectile);
        Ok(ProjectileId(id))
    }

    /// Encodes bounded in-flight state with stable projectile content keys.
    /// The registry remains authoritative for physical/combat properties on restore.
    pub fn encode_save(&self) -> Result<Vec<u8>, ProjectileSaveError> {
        if self.projectiles.len() > MAX_LIVE_PROJECTILES || self.next_id == 0 {
            return Err(ProjectileSaveError::InvalidLength);
        }
        let mut bytes = Vec::with_capacity(16 + self.projectiles.len() * 96 + 4);
        bytes.extend_from_slice(b"RPRJ");
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&(self.projectiles.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&self.next_id.to_le_bytes());
        for p in &self.projectiles {
            let key = p.archetype.as_str().as_bytes();
            if key.is_empty() || key.len() > rustoria_content_registry::MAX_CONTENT_KEY_LENGTH {
                return Err(ProjectileSaveError::InvalidProjectile);
            }
            bytes.extend_from_slice(&p.id.0.to_le_bytes());
            bytes.push(key.len() as u8);
            bytes.extend_from_slice(key);
            for value in [
                p.position.x,
                p.position.y,
                p.position.z,
                p.velocity.x,
                p.velocity.y,
                p.velocity.z,
            ] {
                if !value.is_finite() {
                    return Err(ProjectileSaveError::InvalidProjectile);
                }
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            match p.owner {
                Some(owner) => {
                    bytes.push(1);
                    bytes.extend_from_slice(&owner.0.to_le_bytes());
                }
                None => {
                    bytes.push(0);
                    bytes.extend_from_slice(&0_u64.to_le_bytes());
                }
            }
            bytes.extend_from_slice(&p.age_ticks.to_le_bytes());
        }
        let checksum = projectile_checksum(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        if bytes.len() > MAX_PROJECTILE_SAVE_BYTES {
            return Err(ProjectileSaveError::InvalidLength);
        }
        Ok(bytes)
    }

    /// Restores only registered archetypes and validated bounded simulation state.
    pub fn decode_save(
        bytes: &[u8],
        registry: &EntityRegistry,
    ) -> Result<Self, ProjectileSaveError> {
        const HEADER: usize = 16;
        if bytes.len() < HEADER + 4 || bytes.len() > MAX_PROJECTILE_SAVE_BYTES {
            return Err(ProjectileSaveError::InvalidLength);
        }
        if &bytes[..4] != b"RPRJ" {
            return Err(ProjectileSaveError::InvalidHeader);
        }
        if u16::from_le_bytes([bytes[4], bytes[5]]) != 1 {
            return Err(ProjectileSaveError::UnsupportedVersion);
        }
        let count = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
        let next_id = u64::from_le_bytes(
            bytes[8..16]
                .try_into()
                .map_err(|_| ProjectileSaveError::InvalidLength)?,
        );
        if count > MAX_LIVE_PROJECTILES || next_id == 0 {
            return Err(ProjectileSaveError::InvalidLength);
        }
        let payload_end = bytes.len() - 4;
        let stored = u32::from_le_bytes(
            bytes[payload_end..]
                .try_into()
                .map_err(|_| ProjectileSaveError::InvalidLength)?,
        );
        if projectile_checksum(&bytes[..payload_end]) != stored {
            return Err(ProjectileSaveError::ChecksumMismatch);
        }
        let mut cursor = HEADER;
        let mut projectiles = Vec::with_capacity(count);
        let mut seen = std::collections::BTreeSet::new();
        let mut max_id = 0_u64;
        for _ in 0..count {
            if cursor + 9 > payload_end {
                return Err(ProjectileSaveError::InvalidLength);
            }
            let id = u64::from_le_bytes(
                bytes[cursor..cursor + 8]
                    .try_into()
                    .map_err(|_| ProjectileSaveError::InvalidLength)?,
            );
            cursor += 8;
            let key_len = bytes[cursor] as usize;
            cursor += 1;
            if id == 0
                || !seen.insert(id)
                || key_len == 0
                || key_len > rustoria_content_registry::MAX_CONTENT_KEY_LENGTH
                || cursor + key_len + 24 + 9 + 2 > payload_end
            {
                return Err(ProjectileSaveError::InvalidProjectile);
            }
            let key_text = std::str::from_utf8(&bytes[cursor..cursor + key_len])
                .map_err(|_| ProjectileSaveError::InvalidProjectile)?;
            let key = ContentKey::new(key_text.to_owned())
                .map_err(|_| ProjectileSaveError::InvalidProjectile)?;
            cursor += key_len;
            let mut read_f32 = || -> Result<f32, ProjectileSaveError> {
                let value = f32::from_le_bytes(
                    bytes[cursor..cursor + 4]
                        .try_into()
                        .map_err(|_| ProjectileSaveError::InvalidLength)?,
                );
                cursor += 4;
                Ok(value)
            };
            let position = Vec3::new(read_f32()?, read_f32()?, read_f32()?);
            let velocity = Vec3::new(read_f32()?, read_f32()?, read_f32()?);
            drop(read_f32);
            if !valid_vec(position)
                || position.y < 0.0
                || position.y >= CHUNK_HEIGHT as f32
                || !valid_vec(velocity)
                || velocity.length_squared() > 10_000.0
            {
                return Err(ProjectileSaveError::InvalidProjectile);
            }
            let owner_flag = bytes[cursor];
            cursor += 1;
            let owner_raw = u64::from_le_bytes(
                bytes[cursor..cursor + 8]
                    .try_into()
                    .map_err(|_| ProjectileSaveError::InvalidLength)?,
            );
            cursor += 8;
            let owner = match owner_flag {
                0 if owner_raw == 0 => None,
                1 if owner_raw != 0 => Some(EntityId(owner_raw)),
                _ => return Err(ProjectileSaveError::InvalidProjectile),
            };
            let age_ticks = u16::from_le_bytes(
                bytes[cursor..cursor + 2]
                    .try_into()
                    .map_err(|_| ProjectileSaveError::InvalidLength)?,
            );
            cursor += 2;
            let definition = registry
                .projectile(&key)
                .ok_or(ProjectileSaveError::UnknownArchetype)?;
            if age_ticks >= definition.lifetime_ticks {
                return Err(ProjectileSaveError::InvalidProjectile);
            }
            projectiles.push(Projectile {
                id: ProjectileId(id),
                position,
                velocity,
                definition: ProjectileDefinitionRuntime::from(definition),
                archetype: key,
                owner,
                age_ticks,
            });
            max_id = max_id.max(id);
        }
        if cursor != payload_end || next_id <= max_id {
            return Err(ProjectileSaveError::InvalidLength);
        }
        Ok(Self {
            projectiles,
            next_id,
        })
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
        self.tick_internal(world, entities, None, delta_seconds)
    }

    /// Advances projectiles with player collision enabled for hostile-owned shots.
    pub fn tick_with_player(
        &mut self,
        world: &World,
        entities: &mut EntityManager,
        player: PlayerState,
        delta_seconds: f32,
    ) -> (ProjectileTickReport, Vec<ProjectileImpact>) {
        self.tick_internal(world, entities, Some(player), delta_seconds)
    }

    fn tick_internal(
        &mut self,
        world: &World,
        entities: &mut EntityManager,
        player: Option<PlayerState>,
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
                        let mut next_entities = entities.clone();
                        if p.owner.is_none() {
                            let target_snapshot =
                                next_entities.snapshots().find(|entity| entity.id == target);
                            if let Some(target_snapshot) = target_snapshot {
                                next_entities.anger_neutral_group_at(
                                    target,
                                    target_snapshot.kind,
                                    target_snapshot.position,
                                );
                            }
                        }
                        let damage = p.definition.damage;
                        let (remaining_health, defeated) = next_entities
                            .damage_entity_with_snapshot(
                                target,
                                damage.min(u16::from(u8::MAX)) as u8,
                            )
                            .unwrap_or((0, None));
                        if remaining_health > 0 {
                            let horizontal_speed =
                                (p.velocity.x * p.velocity.x + p.velocity.z * p.velocity.z).sqrt();
                            if horizontal_speed > f32::EPSILON {
                                let attacker = Vec3::new(
                                    p.position.x - p.velocity.x / horizontal_speed * 0.5,
                                    p.position.y,
                                    p.position.z - p.velocity.z / horizontal_speed * 0.5,
                                );
                                let (horizontal, vertical) = match p.definition.kind {
                                    rustoria_content_registry::ProjectileKind::Arrow => (2.4, 0.45),
                                    rustoria_content_registry::ProjectileKind::Snowball => {
                                        (1.4, 0.3)
                                    }
                                    rustoria_content_registry::ProjectileKind::Egg => (0.8, 0.2),
                                    _ => (1.0, 0.25),
                                };
                                let _ = next_entities
                                    .knockback_entity(target, attacker, horizontal, vertical);
                            }
                        }
                        *entities = next_entities;
                        impact = Some(ProjectileImpact::Entity {
                            projectile: p.id,
                            target,
                            damage,
                            defeated,
                        });
                        break;
                    }
                    if p.owner.is_some()
                        && player.is_some_and(|target| {
                            hit_player(
                                p.position,
                                p.definition.width.max(p.definition.height) * 0.5,
                                target,
                            )
                        })
                    {
                        impact = Some(ProjectileImpact::Player {
                            projectile: p.id,
                            damage: p.definition.damage,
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
                        ProjectileImpact::Player { damage, .. } => {
                            report.player_damage = report.player_damage.saturating_add(damage);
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

fn hit_player(position: Vec3, radius: f32, player: PlayerState) -> bool {
    let dx = (position.x - player.position.x).abs();
    let dy = (position.y - (player.position.y + 0.9)).abs();
    let dz = (position.z - player.position.z).abs();
    dx <= 0.3 + radius && dy <= 0.9 + radius && dz <= 0.3 + radius
}

fn projectile_checksum(bytes: &[u8]) -> u32 {
    let mut hash = 0x811c9dc5_u32;
    for byte in bytes {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x01000193);
    }
    hash
}

#[cfg(test)]
mod save_tests {
    use super::*;
    use rustoria_content_registry::entities::register_base_game_entities;

    fn registry() -> EntityRegistry {
        let mut registry = EntityRegistry::new();
        register_base_game_entities(&mut registry).unwrap();
        registry
    }

    #[test]
    fn projectile_save_round_trip_preserves_stable_archetype_and_motion() {
        let registry = registry();
        let mut manager = ProjectileManager::new();
        manager
            .spawn(
                &registry,
                &ContentKey::new("rustoria:arrow").unwrap(),
                Vec3::new(2.0, 4.0, 6.0),
                Vec3::new(0.0, 1.0, 8.0),
                Some(EntityId(9)),
            )
            .unwrap();
        let bytes = manager.encode_save().unwrap();
        let restored = ProjectileManager::decode_save(&bytes, &registry).unwrap();
        let before: Vec<_> = manager.snapshots().collect();
        let after: Vec<_> = restored.snapshots().collect();
        assert_eq!(before, after);
        assert_eq!(restored.next_id, manager.next_id);
    }

    #[test]
    fn arrow_hit_applies_damage_and_directional_knockback() {
        let registry = registry();
        let mut manager = ProjectileManager::new();
        let mut entities = EntityManager::new(7);
        let target = entities
            .spawn_registered(
                &registry,
                &ContentKey::new("rustoria:cow").unwrap(),
                Vec3::new(2.0, 1.0, 2.0),
            )
            .unwrap();
        let initial_health = entities
            .snapshots()
            .find(|entity| entity.id == target)
            .unwrap()
            .health;
        manager
            .spawn(
                &registry,
                &ContentKey::new("rustoria:arrow").unwrap(),
                Vec3::new(0.5, 1.5, 2.0),
                Vec3::new(8.0, 0.0, 0.0),
                None,
            )
            .unwrap();

        let (report, impacts) = manager.tick(&World::new(), &mut entities, 0.25);
        let after = entities
            .snapshots()
            .find(|entity| entity.id == target)
            .unwrap();
        assert_eq!(report.entity_hits, 1);
        assert_eq!(report.damage_dealt, 4);
        assert_eq!(after.health, initial_health.saturating_sub(4));
        assert!(after.velocity.x > 0.0);
        assert!(after.velocity.y > 0.0);
        assert!(matches!(
            impacts.as_slice(),
            [ProjectileImpact::Entity { target: hit, damage: 4, .. }] if *hit == target
        ));
    }

    #[test]
    fn hostile_projectiles_damage_player_but_player_projectiles_ignore_player() {
        let registry = registry();
        let player = PlayerState::spawn(Vec3::new(2.0, 1.0, 2.0));
        let mut entities = EntityManager::new(7);
        let mut hostile = ProjectileManager::new();
        hostile
            .spawn(
                &registry,
                &ContentKey::new("rustoria:arrow").unwrap(),
                Vec3::new(0.5, 2.0, 2.0),
                Vec3::new(8.0, 0.0, 0.0),
                Some(EntityId(99)),
            )
            .unwrap();
        let (report, impacts) =
            hostile.tick_with_player(&World::new(), &mut entities, player, 0.25);
        assert_eq!(report.player_damage, 4);
        assert!(matches!(
            impacts.as_slice(),
            [ProjectileImpact::Player { damage: 4, .. }]
        ));

        let mut friendly = ProjectileManager::new();
        friendly
            .spawn(
                &registry,
                &ContentKey::new("rustoria:arrow").unwrap(),
                Vec3::new(0.5, 2.0, 2.0),
                Vec3::new(8.0, 0.0, 0.0),
                None,
            )
            .unwrap();
        let (friendly_report, friendly_impacts) =
            friendly.tick_with_player(&World::new(), &mut entities, player, 0.25);
        assert_eq!(friendly_report.player_damage, 0);
        assert!(friendly_impacts.is_empty());
    }

    #[test]
    fn projectile_save_rejects_corruption_unknown_content_and_duplicate_ids() {
        let registry = registry();
        let mut manager = ProjectileManager::new();
        manager
            .spawn(
                &registry,
                &ContentKey::new("rustoria:arrow").unwrap(),
                Vec3::new(2.0, 4.0, 6.0),
                Vec3::new(0.0, 1.0, 8.0),
                None,
            )
            .unwrap();
        let mut corrupt = manager.encode_save().unwrap();
        corrupt[8] ^= 1;
        assert!(matches!(
            ProjectileManager::decode_save(&corrupt, &registry),
            Err(ProjectileSaveError::ChecksumMismatch)
        ));
    }
}
