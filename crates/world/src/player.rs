//! Bounded authoritative player state and damage rules.
//!
//! This is a portable gameplay model owned and persisted by WorldSession. The
//! Android input/render loop still needs to drive it.

use crate::chunk::CHUNK_HEIGHT;
use crate::{world::World, WorldRules};

const MAGIC: [u8; 4] = *b"RSTP";
const PLAYER_STATE_VERSION: u8 = 3;
const PREVIOUS_PLAYER_STATE_VERSION: u8 = 2;
const LEGACY_PLAYER_STATE_VERSION: u8 = 1;
pub const LEGACY_PLAYER_STATE_SIZE: usize = 35;
pub const PREVIOUS_PLAYER_STATE_SIZE: usize = 37;
pub const PLAYER_STATE_SIZE: usize = 45;
pub const MAX_VIEW_YAW_MILLIDEGREES: i32 = 180_000;
pub const MAX_VIEW_PITCH_MILLIDEGREES: i32 = 89_900;
pub const EXHAUSTION_PER_HUNGER: u16 = 4_000;
pub const MAX_HEALTH_MILLI: u16 = 20_000;
pub const MAX_HUNGER: u8 = 20;
pub const HOTBAR_SLOT_COUNT: u8 = 9;

/// Damage source matters because Peaceful only suppresses hostile-creature damage.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DamageKind {
    Environmental,
    HostileCreature,
}

/// Result of applying one damage event to the authoritative player state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DamageOutcome {
    pub requested_milli: u16,
    pub applied_milli: u16,
    pub health_before_milli: u16,
    pub health_after_milli: u16,
    pub died: bool,
    pub ignored_as_invulnerable: bool,
}

/// Per-frame input axes. Values are clamped to [-1, 1] after validation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerMovementInput {
    pub strafe: f32,
    pub forward: f32,
    pub jump: bool,
}

/// Bounded first-person movement parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerMovementConfig {
    pub walk_speed: f32,
    pub jump_speed: f32,
    pub gravity: f32,
    pub terminal_velocity: f32,
    pub player_radius: f32,
    pub player_height: f32,
    pub max_substep: f32,
}

impl Default for PlayerMovementConfig {
    fn default() -> Self {
        Self {
            walk_speed: 4.3,
            jump_speed: 7.0,
            gravity: 20.0,
            terminal_velocity: 50.0,
            player_radius: 0.3,
            player_height: 1.8,
            max_substep: 0.25,
        }
    }
}

impl PlayerMovementConfig {
    fn validate(self) -> Result<(), PlayerMovementError> {
        let positive_and_finite = [
            self.walk_speed,
            self.jump_speed,
            self.gravity,
            self.terminal_velocity,
            self.player_radius,
            self.player_height,
            self.max_substep,
        ];
        if !positive_and_finite
            .iter()
            .all(|value| value.is_finite() && *value > 0.0)
            || self.walk_speed > 32.0
            || self.jump_speed > 32.0
            || self.gravity > 100.0
            || self.terminal_velocity > 50.0
            || self.player_radius > 1.0
            || self.player_height > 4.0
            || self.player_height <= self.player_radius * 2.0
            || self.max_substep > 0.5
        {
            return Err(PlayerMovementError::InvalidConfig);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerMovementOutcome {
    pub displacement: [f32; 3],
    pub grounded: bool,
    pub collided_horizontal: bool,
    pub collided_vertical: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerMovementError {
    InvalidDeltaTime,
    InvalidInput,
    InvalidConfig,
}

/// Compact player state. Vitals use integer units to avoid floating-point drift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerState {
    position: [f32; 3],
    velocity: [f32; 3],
    yaw_millidegrees: i32,
    pitch_millidegrees: i32,
    health_milli: u16,
    hunger: u8,
    saturation_milli: u16,
    exhaustion_milli: u16,
    selected_hotbar_slot: u8,
}

// All construction and mutation paths reject non-finite floats, so equality
// remains reflexive for every valid PlayerState value.
impl Eq for PlayerState {}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            position: [0.0, 64.0, 0.0],
            velocity: [0.0; 3],
            yaw_millidegrees: 0,
            pitch_millidegrees: 0,
            health_milli: MAX_HEALTH_MILLI,
            hunger: MAX_HUNGER,
            saturation_milli: 5_000,
            exhaustion_milli: 0,
            selected_hotbar_slot: 0,
        }
    }
}

impl PlayerState {
    pub fn new(position: [f32; 3]) -> Result<Self, PlayerStateError> {
        validate_vector(position)?;
        Ok(Self {
            position,
            ..Self::default()
        })
    }

    pub const fn position(self) -> [f32; 3] {
        self.position
    }

    pub const fn velocity(self) -> [f32; 3] {
        self.velocity
    }

    /// Returns the persisted first-person view angles in degrees (yaw, pitch).
    pub fn view_rotation_degrees(self) -> [f32; 2] {
        [
            self.yaw_millidegrees as f32 / 1_000.0,
            self.pitch_millidegrees as f32 / 1_000.0,
        ]
    }

    /// Returns the normalized first-person look direction in world coordinates.
    /// Yaw zero faces +Z; positive yaw turns toward -X; positive pitch looks upward.
    pub fn view_direction(self) -> [f32; 3] {
        let yaw = self.yaw_millidegrees as f32 * (std::f32::consts::PI / 180_000.0);
        let pitch = self.pitch_millidegrees as f32 * (std::f32::consts::PI / 180_000.0);
        let (sin_yaw, cos_yaw) = yaw.sin_cos();
        let (sin_pitch, cos_pitch) = pitch.sin_cos();
        [-sin_yaw * cos_pitch, sin_pitch, cos_yaw * cos_pitch]
    }

    pub const fn health_milli(self) -> u16 {
        self.health_milli
    }

    pub const fn hunger(self) -> u8 {
        self.hunger
    }

    pub const fn saturation_milli(self) -> u16 {
        self.saturation_milli
    }

    pub const fn exhaustion_milli(self) -> u16 {
        self.exhaustion_milli
    }

    pub const fn selected_hotbar_slot(self) -> u8 {
        self.selected_hotbar_slot
    }

    pub const fn is_alive(self) -> bool {
        self.health_milli > 0
    }

    pub fn set_position(&mut self, position: [f32; 3]) -> Result<(), PlayerStateError> {
        validate_vector(position)?;
        self.position = position;
        Ok(())
    }

    pub fn set_velocity(&mut self, velocity: [f32; 3]) -> Result<(), PlayerStateError> {
        validate_vector(velocity)?;
        self.velocity = velocity;
        Ok(())
    }

    /// Stores a normalized yaw and a pitch clamped to the safe first-person range.
    /// Angles are quantized to millidegrees for deterministic compact persistence.
    pub fn set_view_rotation(
        &mut self,
        yaw_degrees: f32,
        pitch_degrees: f32,
    ) -> Result<(), PlayerStateError> {
        if !yaw_degrees.is_finite() || !pitch_degrees.is_finite() {
            return Err(PlayerStateError::InvalidViewRotation);
        }
        let mut yaw = yaw_degrees.rem_euclid(360.0);
        if yaw >= 180.0 {
            yaw -= 360.0;
        }
        let pitch = pitch_degrees.clamp(-89.9, 89.9);
        self.yaw_millidegrees = (yaw * 1_000.0).round() as i32;
        self.pitch_millidegrees = (pitch * 1_000.0).round() as i32;
        Ok(())
    }

    pub fn set_vitals(
        &mut self,
        health_milli: u16,
        hunger: u8,
        saturation_milli: u16,
    ) -> Result<(), PlayerStateError> {
        validate_vitals(health_milli, hunger, saturation_milli)?;
        self.health_milli = health_milli;
        self.hunger = hunger;
        self.saturation_milli = saturation_milli;
        Ok(())
    }

    pub fn select_hotbar_slot(&mut self, slot: u8) -> Result<(), PlayerStateError> {
        if slot >= HOTBAR_SLOT_COUNT {
            return Err(PlayerStateError::HotbarSlotOutOfRange { slot });
        }
        self.selected_hotbar_slot = slot;
        Ok(())
    }

    /// Adds movement exhaustion. Saturation is consumed before hunger, at
    /// four exhaustion units per hunger/saturation point.
    pub fn apply_exhaustion(&mut self, amount_milli: u16) -> u8 {
        if !self.is_alive() || amount_milli == 0 {
            return 0;
        }
        let before = self.hunger;
        let mut accumulated = u32::from(self.exhaustion_milli) + u32::from(amount_milli);
        let threshold = u32::from(EXHAUSTION_PER_HUNGER);
        while accumulated >= threshold {
            accumulated -= threshold;
            if self.saturation_milli > 0 {
                self.saturation_milli = self.saturation_milli.saturating_sub(1_000);
            } else if self.hunger > 0 {
                self.hunger -= 1;
            }
        }
        self.exhaustion_milli = accumulated as u16;
        self.hunger.saturating_sub(before)
    }

    /// Restores hunger and saturation from a registered food item.
    /// Returns false when hunger is already full.
    pub fn restore_food(&mut self, hunger: u8, saturation_milli: u16) -> bool {
        if !self.is_alive() || self.hunger >= MAX_HUNGER || hunger == 0 {
            return false;
        }
        self.hunger = self.hunger.saturating_add(hunger).min(MAX_HUNGER);
        let saturation_cap = u16::from(self.hunger) * 1_000;
        self.saturation_milli = self
            .saturation_milli
            .saturating_add(saturation_milli)
            .min(saturation_cap);
        true
    }

    /// Restores a dead player to a supplied spawn position without changing
    /// world inventory. WorldSession enforces the world's respawn policy.
    pub(crate) fn respawn(&mut self, position: [f32; 3]) -> Result<(), PlayerStateError> {
        validate_vector(position)?;
        self.position = position;
        self.velocity = [0.0; 3];
        self.health_milli = MAX_HEALTH_MILLI;
        self.hunger = MAX_HUNGER;
        self.saturation_milli = 5_000;
        self.exhaustion_milli = 0;
        Ok(())
    }

    /// Applies damage using world rules. Creative and Spectator are invulnerable;
    /// Peaceful suppresses hostile damage but not environmental damage.
    /// Hardcore death is recorded on the rules object and never deletes world data.
    pub fn apply_damage(
        &mut self,
        requested_milli: u16,
        kind: DamageKind,
        rules: &mut WorldRules,
    ) -> DamageOutcome {
        let before = self.health_milli;
        if requested_milli == 0 || !self.is_alive() {
            return DamageOutcome {
                requested_milli,
                applied_milli: 0,
                health_before_milli: before,
                health_after_milli: before,
                died: false,
                ignored_as_invulnerable: false,
            };
        }

        if rules.game_mode().capabilities().invulnerable {
            return DamageOutcome {
                requested_milli,
                applied_milli: 0,
                health_before_milli: before,
                health_after_milli: before,
                died: false,
                ignored_as_invulnerable: true,
            };
        }

        let multiplier = match kind {
            DamageKind::Environmental => 1_000,
            DamageKind::HostileCreature => rules.hostile_damage_permille(),
        };
        let scaled = (u32::from(requested_milli) * u32::from(multiplier)).div_ceil(1_000);
        let applied = scaled.min(u32::from(before)) as u16;
        self.health_milli = before - applied;
        let died = before > 0 && self.health_milli == 0;
        if died {
            rules.record_player_death();
        }

        DamageOutcome {
            requested_milli,
            applied_milli: applied,
            health_before_milli: before,
            health_after_milli: self.health_milli,
            died,
            ignored_as_invulnerable: false,
        }
    }

    /// Advances bounded player physics against loaded world blocks.
    /// Missing chunks are treated as solid until streaming supplies them, so
    /// the player cannot fall through terrain that has not loaded yet.
    pub fn step_movement(
        &mut self,
        input: PlayerMovementInput,
        delta_seconds: f32,
        world: &World,
        config: PlayerMovementConfig,
    ) -> Result<PlayerMovementOutcome, PlayerMovementError> {
        config.validate()?;
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
            return Err(PlayerMovementError::InvalidDeltaTime);
        }
        if !input.strafe.is_finite() || !input.forward.is_finite() {
            return Err(PlayerMovementError::InvalidInput);
        }

        let delta_seconds = delta_seconds.min(0.1);
        let mut strafe = input.strafe.clamp(-1.0, 1.0);
        let mut forward = input.forward.clamp(-1.0, 1.0);
        let input_length = (strafe * strafe + forward * forward).sqrt();
        if input_length > 1.0 {
            strafe /= input_length;
            forward /= input_length;
        }

        let before = self.position;
        let mut grounded = collides(
            world,
            [self.position[0], self.position[1] - 0.02, self.position[2]],
            config,
        );
        let yaw = self.yaw_millidegrees as f32 * (std::f32::consts::PI / 180_000.0);
        let (sin_yaw, cos_yaw) = yaw.sin_cos();
        let world_strafe = strafe * cos_yaw - forward * sin_yaw;
        let world_forward = strafe * sin_yaw + forward * cos_yaw;
        self.velocity[0] = world_strafe * config.walk_speed;
        self.velocity[2] = world_forward * config.walk_speed;
        if input.jump && grounded {
            self.velocity[1] = config.jump_speed;
            grounded = false;
        }
        self.velocity[1] =
            (self.velocity[1] - config.gravity * delta_seconds).max(-config.terminal_velocity);

        let displacement = [
            self.velocity[0] * delta_seconds,
            self.velocity[1] * delta_seconds,
            self.velocity[2] * delta_seconds,
        ];
        let largest_step = displacement
            .iter()
            .fold(0.0_f32, |largest, value| largest.max(value.abs()));
        let steps = (largest_step / config.max_substep).ceil().clamp(1.0, 32.0) as usize;
        let step = [
            displacement[0] / steps as f32,
            displacement[1] / steps as f32,
            displacement[2] / steps as f32,
        ];
        let mut collided_horizontal = false;
        let mut collided_vertical = false;

        for _ in 0..steps {
            for axis in [0_usize, 2, 1] {
                let mut candidate = self.position;
                candidate[axis] += step[axis];
                if collides(world, candidate, config) {
                    self.velocity[axis] = 0.0;
                    if axis == 1 {
                        collided_vertical = true;
                        if step[axis] < 0.0 {
                            grounded = true;
                        }
                    } else {
                        collided_horizontal = true;
                    }
                } else {
                    self.position = candidate;
                }
            }
        }

        if collides(
            world,
            [self.position[0], self.position[1] - 0.02, self.position[2]],
            config,
        ) {
            grounded = true;
            if self.velocity[1] < 0.0 {
                self.velocity[1] = 0.0;
            }
        }

        Ok(PlayerMovementOutcome {
            displacement: [
                self.position[0] - before[0],
                self.position[1] - before[1],
                self.position[2] - before[2],
            ],
            grounded,
            collided_horizontal,
            collided_vertical,
        })
    }

    /// Encodes a fixed-size, versioned record without heap allocation.
    pub fn to_bytes(self) -> [u8; PLAYER_STATE_SIZE] {
        let mut bytes = [0; PLAYER_STATE_SIZE];
        bytes[0..4].copy_from_slice(&MAGIC);
        bytes[4] = PLAYER_STATE_VERSION;
        let mut offset = 5;
        for value in self.position.into_iter().chain(self.velocity) {
            bytes[offset..offset + 4].copy_from_slice(&value.to_bits().to_le_bytes());
            offset += 4;
        }
        bytes[offset..offset + 2].copy_from_slice(&self.health_milli.to_le_bytes());
        offset += 2;
        bytes[offset] = self.hunger;
        offset += 1;
        bytes[offset..offset + 2].copy_from_slice(&self.saturation_milli.to_le_bytes());
        offset += 2;
        bytes[offset] = self.selected_hotbar_slot;
        offset += 1;
        bytes[offset..offset + 2].copy_from_slice(&self.exhaustion_milli.to_le_bytes());
        offset += 2;
        bytes[offset..offset + 4].copy_from_slice(&self.yaw_millidegrees.to_le_bytes());
        offset += 4;
        bytes[offset..offset + 4].copy_from_slice(&self.pitch_millidegrees.to_le_bytes());
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PlayerStateError> {
        if bytes.len() != LEGACY_PLAYER_STATE_SIZE
            && bytes.len() != PREVIOUS_PLAYER_STATE_SIZE
            && bytes.len() != PLAYER_STATE_SIZE
        {
            return Err(PlayerStateError::InvalidLength {
                expected: PLAYER_STATE_SIZE,
                actual: bytes.len(),
            });
        }
        if bytes[0..4] != MAGIC {
            return Err(PlayerStateError::InvalidMagic);
        }
        let version = bytes[4];
        if !matches!(
            (version, bytes.len()),
            (LEGACY_PLAYER_STATE_VERSION, LEGACY_PLAYER_STATE_SIZE)
                | (PREVIOUS_PLAYER_STATE_VERSION, PREVIOUS_PLAYER_STATE_SIZE)
                | (PLAYER_STATE_VERSION, PLAYER_STATE_SIZE)
        ) {
            return Err(PlayerStateError::UnsupportedVersion { found: version });
        }

        let mut offset = 5;
        let mut vector = [0.0_f32; 6];
        for value in &mut vector {
            let bits = u32::from_le_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ]);
            *value = f32::from_bits(bits);
            offset += 4;
        }
        let position = [vector[0], vector[1], vector[2]];
        let velocity = [vector[3], vector[4], vector[5]];
        validate_vector(position)?;
        validate_vector(velocity)?;

        let health_milli = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
        offset += 2;
        let hunger = bytes[offset];
        offset += 1;
        let saturation_milli = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
        offset += 2;
        let selected_hotbar_slot = bytes[offset];
        offset += 1;
        let exhaustion_milli = if version >= PREVIOUS_PLAYER_STATE_VERSION {
            let value = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
            offset += 2;
            value
        } else {
            0
        };
        let (yaw_millidegrees, pitch_millidegrees) = if version == PLAYER_STATE_VERSION {
            let yaw =
                i32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("fixed field"));
            offset += 4;
            let pitch =
                i32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("fixed field"));
            if !(-MAX_VIEW_YAW_MILLIDEGREES..MAX_VIEW_YAW_MILLIDEGREES).contains(&yaw)
                || !(-MAX_VIEW_PITCH_MILLIDEGREES..=MAX_VIEW_PITCH_MILLIDEGREES).contains(&pitch)
            {
                return Err(PlayerStateError::InvalidViewRotation);
            }
            (yaw, pitch)
        } else {
            (0, 0)
        };
        if exhaustion_milli >= EXHAUSTION_PER_HUNGER {
            return Err(PlayerStateError::ExhaustionOutOfRange {
                exhaustion_milli,
                maximum_exclusive: EXHAUSTION_PER_HUNGER,
            });
        }
        validate_vitals(health_milli, hunger, saturation_milli)?;
        if selected_hotbar_slot >= HOTBAR_SLOT_COUNT {
            return Err(PlayerStateError::HotbarSlotOutOfRange {
                slot: selected_hotbar_slot,
            });
        }

        Ok(Self {
            position,
            velocity,
            yaw_millidegrees,
            pitch_millidegrees,
            health_milli,
            hunger,
            saturation_milli,
            exhaustion_milli,
            selected_hotbar_slot,
        })
    }
}

fn collides(world: &World, position: [f32; 3], config: PlayerMovementConfig) -> bool {
    let min_x = (position[0] - config.player_radius).floor() as i32;
    let max_x = (position[0] + config.player_radius - 0.0001).floor() as i32;
    let min_y = position[1].floor() as i32;
    let max_y = (position[1] + config.player_height - 0.0001).floor() as i32;
    let min_z = (position[2] - config.player_radius).floor() as i32;
    let max_z = (position[2] + config.player_radius - 0.0001).floor() as i32;

    for y in min_y..=max_y {
        if y < 0 {
            return true;
        }
        if y >= CHUNK_HEIGHT as i32 {
            continue;
        }
        for z in min_z..=max_z {
            for x in min_x..=max_x {
                match world.get_block(x, y as usize, z) {
                    Some(block) if block.is_air() => {}
                    Some(_) | None => return true,
                }
            }
        }
    }
    false
}

fn validate_vector(vector: [f32; 3]) -> Result<(), PlayerStateError> {
    if vector.iter().all(|value| value.is_finite()) {
        Ok(())
    } else {
        Err(PlayerStateError::NonFiniteVector)
    }
}

fn validate_vitals(
    health_milli: u16,
    hunger: u8,
    saturation_milli: u16,
) -> Result<(), PlayerStateError> {
    if health_milli > MAX_HEALTH_MILLI {
        return Err(PlayerStateError::HealthOutOfRange {
            health_milli,
            maximum: MAX_HEALTH_MILLI,
        });
    }
    if hunger > MAX_HUNGER {
        return Err(PlayerStateError::HungerOutOfRange { hunger });
    }
    let maximum_saturation = u16::from(hunger) * 1_000;
    if saturation_milli > maximum_saturation {
        return Err(PlayerStateError::SaturationExceedsHunger {
            saturation_milli,
            maximum: maximum_saturation,
        });
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerStateError {
    InvalidLength {
        expected: usize,
        actual: usize,
    },
    InvalidMagic,
    UnsupportedVersion {
        found: u8,
    },
    NonFiniteVector,
    HealthOutOfRange {
        health_milli: u16,
        maximum: u16,
    },
    HungerOutOfRange {
        hunger: u8,
    },
    SaturationExceedsHunger {
        saturation_milli: u16,
        maximum: u16,
    },
    ExhaustionOutOfRange {
        exhaustion_milli: u16,
        maximum_exclusive: u16,
    },
    InvalidViewRotation,
    HotbarSlotOutOfRange {
        slot: u8,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Difficulty, GameMode};

    fn survival_rules(difficulty: Difficulty) -> WorldRules {
        WorldRules::new(GameMode::Survival, difficulty, false).unwrap()
    }

    #[test]
    fn default_state_has_valid_vitals_and_hotbar_selection() {
        let player = PlayerState::default();
        assert!(player.is_alive());
        assert_eq!(player.health_milli(), MAX_HEALTH_MILLI);
        assert_eq!(player.hunger(), MAX_HUNGER);
        assert_eq!(player.selected_hotbar_slot(), 0);
    }

    #[test]
    fn state_round_trips_fixed_size_record() {
        let mut player = PlayerState::new([12.5, 70.0, -4.25]).unwrap();
        player.set_velocity([0.25, -0.5, 1.0]).unwrap();
        player.set_vitals(17_500, 12, 4_000).unwrap();
        player.select_hotbar_slot(8).unwrap();
        let bytes = player.to_bytes();
        assert_eq!(bytes.len(), PLAYER_STATE_SIZE);
        assert_eq!(PlayerState::from_bytes(&bytes), Ok(player));
    }

    #[test]
    fn rejects_non_finite_coordinates_and_invalid_hotbar_slots() {
        assert_eq!(
            PlayerState::new([f32::NAN, 0.0, 0.0]),
            Err(PlayerStateError::NonFiniteVector)
        );
        let mut player = PlayerState::default();
        assert_eq!(
            player.set_velocity([0.0, f32::INFINITY, 0.0]),
            Err(PlayerStateError::NonFiniteVector)
        );
        assert_eq!(
            player.select_hotbar_slot(9),
            Err(PlayerStateError::HotbarSlotOutOfRange { slot: 9 })
        );
    }

    #[test]
    fn rejects_invalid_vitals_and_corrupt_records() {
        let mut player = PlayerState::default();
        assert_eq!(
            player.set_vitals(20_001, 20, 0),
            Err(PlayerStateError::HealthOutOfRange {
                health_milli: 20_001,
                maximum: 20_000,
            })
        );
        assert_eq!(
            player.set_vitals(20_000, 2, 2_001),
            Err(PlayerStateError::SaturationExceedsHunger {
                saturation_milli: 2_001,
                maximum: 2_000,
            })
        );
        let mut bytes = player.to_bytes();
        bytes[0] = b'X';
        assert_eq!(
            PlayerState::from_bytes(&bytes),
            Err(PlayerStateError::InvalidMagic)
        );
    }

    #[test]
    fn peaceful_suppresses_hostile_damage_but_not_environmental_damage() {
        let mut player = PlayerState::default();
        let mut rules = survival_rules(Difficulty::Peaceful);
        let hostile = player.apply_damage(2_000, DamageKind::HostileCreature, &mut rules);
        assert_eq!(hostile.applied_milli, 0);
        assert_eq!(player.health_milli(), MAX_HEALTH_MILLI);

        let environmental = player.apply_damage(2_000, DamageKind::Environmental, &mut rules);
        assert_eq!(environmental.applied_milli, 2_000);
        assert_eq!(player.health_milli(), 18_000);
    }

    #[test]
    fn difficulty_scales_hostile_damage_only() {
        for (difficulty, expected) in [
            (Difficulty::Easy, 750),
            (Difficulty::Normal, 1_000),
            (Difficulty::Hard, 1_500),
        ] {
            let mut player = PlayerState::default();
            let mut rules = survival_rules(difficulty);
            let result = player.apply_damage(1_000, DamageKind::HostileCreature, &mut rules);
            assert_eq!(result.applied_milli, expected);
        }
    }

    #[test]
    fn creative_and_spectator_ignore_damage() {
        let mut player = PlayerState::default();
        let mut creative = WorldRules::new(GameMode::Creative, Difficulty::Normal, false).unwrap();
        let result = player.apply_damage(5_000, DamageKind::Environmental, &mut creative);
        assert!(result.ignored_as_invulnerable);
        assert_eq!(player.health_milli(), MAX_HEALTH_MILLI);
    }

    #[test]
    fn hardcore_death_event_locks_progression_and_exposes_spectator_mode() {
        let mut player = PlayerState::default();
        player.set_vitals(1_000, 20, 5_000).unwrap();
        let mut rules = WorldRules::new(GameMode::Survival, Difficulty::Hard, true).unwrap();
        let result = player.apply_damage(2_000, DamageKind::Environmental, &mut rules);
        assert!(result.died);
        assert_eq!(player.health_milli(), 0);
        assert!(rules.is_progression_locked());
        assert_eq!(rules.game_mode(), GameMode::Spectator);
        assert!(!rules.can_respawn());
    }

    #[test]
    fn exhaustion_consumes_saturation_before_hunger_and_round_trips() {
        let mut player = PlayerState::default();
        player.set_vitals(20_000, 20, 1_000).unwrap();

        assert_eq!(player.apply_exhaustion(2_000), 0);
        assert_eq!(player.exhaustion_milli(), 2_000);
        assert_eq!(player.saturation_milli(), 1_000);
        assert_eq!(player.hunger(), 20);

        player.apply_exhaustion(2_000);
        assert_eq!(player.saturation_milli(), 0);
        assert_eq!(player.hunger(), 20);
        player.apply_exhaustion(4_000);
        assert_eq!(player.hunger(), 19);

        let bytes = player.to_bytes();
        assert_eq!(PlayerState::from_bytes(&bytes), Ok(player));
    }

    #[test]
    fn legacy_player_state_records_migrate_with_zero_exhaustion() {
        let current = PlayerState::default().to_bytes();
        let mut legacy = current[..LEGACY_PLAYER_STATE_SIZE].to_vec();
        legacy[4] = LEGACY_PLAYER_STATE_VERSION;
        assert_eq!(PlayerState::from_bytes(&legacy), Ok(PlayerState::default()));
    }

    #[test]
    fn food_restores_hunger_and_caps_saturation_to_hunger_level() {
        let mut player = PlayerState::default();
        player.set_vitals(20_000, 17, 0).unwrap();
        assert!(player.restore_food(5, 3_000));
        assert_eq!(player.hunger(), 20);
        assert_eq!(player.saturation_milli(), 3_000);
        assert!(!player.restore_food(4, 2_000));
        assert_eq!(player.hunger(), 20);
    }

    #[test]
    fn respawn_restores_vitals_movement_and_exhaustion() {
        let mut player = PlayerState::default();
        player.set_vitals(20_000, 20, 5_000).unwrap();
        player.apply_exhaustion(2_000);
        player.set_vitals(0, 0, 0).unwrap();
        player.set_velocity([3.0, -4.0, 2.0]).unwrap();
        player.respawn([8.5, 24.0, -3.5]).unwrap();

        assert_eq!(player.position(), [8.5, 24.0, -3.5]);
        assert_eq!(player.velocity(), [0.0; 3]);
        assert_eq!(player.health_milli(), MAX_HEALTH_MILLI);
        assert_eq!(player.hunger(), MAX_HUNGER);
        assert_eq!(player.saturation_milli(), 5_000);
        assert_eq!(player.exhaustion_milli(), 0);
    }
    #[test]
    fn view_rotation_normalizes_yaw_clamps_pitch_and_round_trips() {
        let mut player = PlayerState::default();
        player.set_view_rotation(270.0, 120.0).unwrap();
        assert_eq!(player.view_rotation_degrees(), [-90.0, 89.9]);
        let bytes = player.to_bytes();
        assert_eq!(PlayerState::from_bytes(&bytes), Ok(player));
    }

    #[test]
    fn view_rotation_rejects_non_finite_values() {
        let mut player = PlayerState::default();
        assert_eq!(
            player.set_view_rotation(f32::NAN, 0.0),
            Err(PlayerStateError::InvalidViewRotation)
        );
        assert_eq!(
            player.set_view_rotation(0.0, f32::INFINITY),
            Err(PlayerStateError::InvalidViewRotation)
        );
    }

    #[test]
    fn previous_player_state_v2_migrates_with_zero_view_rotation() {
        let current = PlayerState::default().to_bytes();
        let mut previous = current[..PREVIOUS_PLAYER_STATE_SIZE].to_vec();
        previous[4] = PREVIOUS_PLAYER_STATE_VERSION;
        assert_eq!(
            PlayerState::from_bytes(&previous),
            Ok(PlayerState::default())
        );
    }

    #[test]
    fn forward_movement_follows_persisted_yaw() {
        let mut world = World::new();
        world.insert_chunk(crate::Chunk::new(crate::ChunkPosition { x: 0, z: 0 }));
        let mut player = PlayerState::new([8.5, 10.0, 8.5]).unwrap();
        player.set_view_rotation(90.0, 0.0).unwrap();

        player
            .step_movement(
                PlayerMovementInput {
                    forward: 1.0,
                    ..PlayerMovementInput::default()
                },
                0.1,
                &world,
                PlayerMovementConfig::default(),
            )
            .unwrap();

        assert!(player.position()[0] < 8.5);
        assert!((player.position()[2] - 8.5).abs() < 0.001);
    }
    #[test]
    fn view_direction_matches_yaw_and_pitch_conventions() {
        let mut player = PlayerState::default();
        assert_eq!(player.view_direction(), [0.0, 0.0, 1.0]);

        player.set_view_rotation(90.0, 0.0).unwrap();
        let right_angle = player.view_direction();
        assert!((right_angle[0] + 1.0).abs() < 0.001);
        assert!(right_angle[1].abs() < 0.001);
        assert!(right_angle[2].abs() < 0.001);

        player.set_view_rotation(0.0, 30.0).unwrap();
        let upward = player.view_direction();
        assert!((upward[1] - 0.5).abs() < 0.001);
        let length = (upward[0] * upward[0]
            + upward[1] * upward[1]
            + upward[2] * upward[2])
            .sqrt();
        assert!((length - 1.0).abs() < 0.001);
    }

}
