//! Versioned, bounded player/inventory save data.
//! Player state and inventory are versioned separately from stable-key world chunks.

#![forbid(unsafe_code)]

use crate::survival::{SurvivalSnapshot, SurvivalState};
use crate::{
    inventory::{Inventory, ItemStack, INVENTORY_SLOTS},
    PlayerState, Vec3,
};
use rustoria_content_registry::{
    items::{ContentInventory, ItemRegistry, CRAFTING_INVENTORY_SLOTS},
    stable_inventory::{StableBlockInventory, StableInventoryError, StableItemInventory},
    BlockRegistry, LEGACY_EXTERNAL_BLOCK_ID_START,
};
use rustoria_world::Block;

const MAGIC: &[u8; 4] = b"RPLY";
pub const PLAYER_SAVE_VERSION: u16 = 2;
const HEADER_SIZE: usize = 4 + 2 + 4;
const PLAYER_SIZE: usize = 8 * 4 + 1 + 1 + 8 + 2 + 4 * 4 + 1;
const STACK_SIZE: usize = 4;
pub const PLAYER_SAVE_SIZE: usize = HEADER_SIZE + PLAYER_SIZE + INVENTORY_SLOTS * STACK_SIZE + 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerSaveError {
    InvalidLength,
    InvalidMagic,
    UnsupportedVersion,
    ChecksumMismatch,
    InvalidPlayerState,
    InvalidInventory,
    StableInventory(StableInventoryError),
    MissingLegacyBlockMapping,
    DuplicateLegacyBlockMapping,
    UnknownMappedContentKey,
}

#[derive(Clone, Debug)]
pub struct PlayerSave {
    pub player: PlayerState,
    pub inventory: Inventory,
    pub tick: u64,
    pub survival: SurvivalState,
}

impl PlayerSave {
    pub fn new(player: PlayerState, inventory: Inventory, tick: u64) -> Self {
        Self {
            player,
            inventory,
            tick,
            survival: SurvivalState::new(),
        }
    }

    pub fn with_survival(mut self, survival: SurvivalState) -> Self {
        self.survival = survival;
        self
    }

    pub fn encode(&self) -> Result<Vec<u8>, PlayerSaveError> {
        if !valid_player(self.player) {
            return Err(PlayerSaveError::InvalidPlayerState);
        }
        let mut bytes = Vec::with_capacity(PLAYER_SAVE_SIZE);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&PLAYER_SAVE_VERSION.to_le_bytes());
        bytes.extend_from_slice(&(PLAYER_SAVE_SIZE as u32).to_le_bytes());
        for value in [
            self.player.position.x,
            self.player.position.y,
            self.player.position.z,
            self.player.velocity.x,
            self.player.velocity.y,
            self.player.velocity.z,
            self.player.yaw,
        ] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&self.player.pitch.to_le_bytes());
        bytes.push(u8::from(self.player.on_ground));
        bytes.push(self.inventory.selected_hotbar() as u8);
        bytes.extend_from_slice(&self.tick.to_le_bytes());
        let survival = self.survival.snapshot();
        bytes.push(survival.health);
        bytes.push(survival.food);
        for value in [
            survival.saturation,
            survival.exhaustion,
            survival.regen_elapsed,
            survival.starvation_elapsed,
        ] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.push(u8::from(survival.enabled));
        for stack in self.inventory.snapshot_slots() {
            bytes.extend_from_slice(&stack.block.0.to_le_bytes());
            bytes.extend_from_slice(&stack.count.to_le_bytes());
        }
        let checksum = checksum32(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        if bytes.len() != PLAYER_SAVE_SIZE {
            return Err(PlayerSaveError::InvalidLength);
        }
        Ok(bytes)
    }

    /// Encodes player state using stable namespaced inventory keys (RPLY v3).
    /// The v2 decoder remains available for legacy saves; v3 never persists runtime IDs.
    pub fn encode_stable(&self, registry: &BlockRegistry) -> Result<Vec<u8>, PlayerSaveError> {
        let legacy = self.encode()?;
        let slots = self
            .inventory
            .snapshot_slots()
            .map(|stack| (stack.block, stack.count));
        let stable =
            StableBlockInventory::from_runtime(slots, self.inventory.selected_hotbar(), registry)
                .map_err(PlayerSaveError::StableInventory)?
                .encode()
                .map_err(PlayerSaveError::StableInventory)?;
        let mut bytes = Vec::with_capacity(10 + PLAYER_SIZE + 2 + stable.len() + 4);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&3u16.to_le_bytes());
        let declared_offset = bytes.len();
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&legacy[HEADER_SIZE..HEADER_SIZE + PLAYER_SIZE]);
        bytes.extend_from_slice(&(stable.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&stable);
        let declared = bytes.len() + 4;
        bytes[declared_offset..declared_offset + 4]
            .copy_from_slice(&(declared as u32).to_le_bytes());
        let checksum = checksum32(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        if bytes.len() > rustoria_world::MAX_PLAYER_SNAPSHOT_SIZE {
            return Err(PlayerSaveError::InvalidLength);
        }
        Ok(bytes)
    }

    /// Migrates a legacy v2 numeric-ID save only when the caller supplies an
    /// explicit mapping from every occupied legacy block ID to a registered
    /// stable content key. No numeric-ID assumptions or fallback mappings are made.
    pub fn migrate_v2_to_stable(
        bytes: &[u8],
        legacy_mapping: &[(Block, rustoria_content_registry::ContentKey)],
        registry: &BlockRegistry,
    ) -> Result<Vec<u8>, PlayerSaveError> {
        let legacy = Self::decode(bytes)?;
        let mut slots = legacy.inventory.snapshot_slots();
        for stack in &mut slots {
            if stack.is_empty() {
                continue;
            }
            let key = if stack.block.0 < LEGACY_EXTERNAL_BLOCK_ID_START {
                registry
                    .key_for(stack.block)
                    .cloned()
                    .ok_or(PlayerSaveError::UnknownMappedContentKey)?
            } else {
                let mut matches = legacy_mapping
                    .iter()
                    .filter(|(old_id, _)| *old_id == stack.block);
                let (_, key) = matches
                    .next()
                    .ok_or(PlayerSaveError::MissingLegacyBlockMapping)?;
                if matches.next().is_some() {
                    return Err(PlayerSaveError::DuplicateLegacyBlockMapping);
                }
                key.clone()
            };
            let definition = registry
                .get(&key)
                .ok_or(PlayerSaveError::UnknownMappedContentKey)?;
            stack.block = definition.runtime_id;
        }
        let inventory = Inventory::from_snapshot(slots, legacy.inventory.selected_hotbar())
            .map_err(|_| PlayerSaveError::InvalidInventory)?;
        Self::new(legacy.player, inventory, legacy.tick)
            .with_survival(legacy.survival)
            .encode_stable(registry)
    }

    /// Decodes v3 stable-key saves and resolves every inventory key against the
    /// active registry. Unknown content is an error; no numeric fallback is used.
    pub fn decode_stable(bytes: &[u8], registry: &BlockRegistry) -> Result<Self, PlayerSaveError> {
        if bytes.len() < HEADER_SIZE + PLAYER_SIZE + 2 + 4
            || bytes.len() > rustoria_world::MAX_PLAYER_SNAPSHOT_SIZE
        {
            return Err(PlayerSaveError::InvalidLength);
        }
        if &bytes[..4] != MAGIC {
            return Err(PlayerSaveError::InvalidMagic);
        }
        if u16::from_le_bytes([bytes[4], bytes[5]]) != 3 {
            return Err(PlayerSaveError::UnsupportedVersion);
        }
        let declared = u32::from_le_bytes(
            bytes[6..10]
                .try_into()
                .map_err(|_| PlayerSaveError::InvalidLength)?,
        ) as usize;
        if declared != bytes.len() {
            return Err(PlayerSaveError::InvalidLength);
        }
        let payload_end = bytes.len() - 4;
        let stored = u32::from_le_bytes(
            bytes[payload_end..]
                .try_into()
                .map_err(|_| PlayerSaveError::InvalidLength)?,
        );
        if checksum32(&bytes[..payload_end]) != stored {
            return Err(PlayerSaveError::ChecksumMismatch);
        }
        let stable_len_offset = HEADER_SIZE + PLAYER_SIZE;
        let stable_len =
            u16::from_le_bytes([bytes[stable_len_offset], bytes[stable_len_offset + 1]]) as usize;
        let stable_start = stable_len_offset + 2;
        if stable_start.checked_add(stable_len) != Some(payload_end) {
            return Err(PlayerSaveError::InvalidLength);
        }
        let stable = StableBlockInventory::decode(&bytes[stable_start..payload_end], registry)
            .map_err(PlayerSaveError::StableInventory)?;
        let (runtime_slots, selected) = stable
            .to_runtime(registry)
            .map_err(PlayerSaveError::StableInventory)?;

        // Reconstruct a bounded v2 in-memory representation, then reuse its
        // complete player/survival/inventory validator without mutating a session.
        let mut legacy = Vec::with_capacity(PLAYER_SAVE_SIZE);
        legacy.extend_from_slice(MAGIC);
        legacy.extend_from_slice(&PLAYER_SAVE_VERSION.to_le_bytes());
        legacy.extend_from_slice(&(PLAYER_SAVE_SIZE as u32).to_le_bytes());
        legacy.extend_from_slice(&bytes[HEADER_SIZE..HEADER_SIZE + PLAYER_SIZE]);
        for (block, count) in runtime_slots {
            legacy.extend_from_slice(&block.0.to_le_bytes());
            legacy.extend_from_slice(&count.to_le_bytes());
        }
        // The legacy prefix stores the hotbar selection, while stable inventory
        // is authoritative; rewrite that byte before checksumming.
        legacy[HEADER_SIZE + 32 + 1] = selected as u8;
        let checksum = checksum32(&legacy);
        legacy.extend_from_slice(&checksum.to_le_bytes());
        Self::decode(&legacy)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, PlayerSaveError> {
        if bytes.len() != PLAYER_SAVE_SIZE {
            return Err(PlayerSaveError::InvalidLength);
        }
        if &bytes[0..4] != MAGIC {
            return Err(PlayerSaveError::InvalidMagic);
        }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version != PLAYER_SAVE_VERSION {
            return Err(PlayerSaveError::UnsupportedVersion);
        }
        let declared = u32::from_le_bytes(
            bytes[6..10]
                .try_into()
                .map_err(|_| PlayerSaveError::InvalidLength)?,
        ) as usize;
        if declared != bytes.len() {
            return Err(PlayerSaveError::InvalidLength);
        }
        let stored_checksum = u32::from_le_bytes(
            bytes[bytes.len() - 4..]
                .try_into()
                .map_err(|_| PlayerSaveError::InvalidLength)?,
        );
        if checksum32(&bytes[..bytes.len() - 4]) != stored_checksum {
            return Err(PlayerSaveError::ChecksumMismatch);
        }

        let mut cursor = 10;
        let mut read_f32 = || -> Result<f32, PlayerSaveError> {
            let value = f32::from_le_bytes(
                bytes[cursor..cursor + 4]
                    .try_into()
                    .map_err(|_| PlayerSaveError::InvalidLength)?,
            );
            cursor += 4;
            Ok(value)
        };
        let position = Vec3::new(read_f32()?, read_f32()?, read_f32()?);
        let velocity = Vec3::new(read_f32()?, read_f32()?, read_f32()?);
        let yaw = read_f32()?;
        let pitch = read_f32()?;
        drop(read_f32);
        let on_ground = match bytes[cursor] {
            0 => false,
            1 => true,
            _ => return Err(PlayerSaveError::InvalidPlayerState),
        };
        cursor += 1;
        let selected = bytes[cursor] as usize;
        cursor += 1;
        let tick = u64::from_le_bytes(
            bytes[cursor..cursor + 8]
                .try_into()
                .map_err(|_| PlayerSaveError::InvalidLength)?,
        );
        cursor += 8;
        let health = bytes[cursor];
        cursor += 1;
        let food = bytes[cursor];
        cursor += 1;
        let mut read_survival_f32 = || -> Result<f32, PlayerSaveError> {
            let value = f32::from_le_bytes(
                bytes[cursor..cursor + 4]
                    .try_into()
                    .map_err(|_| PlayerSaveError::InvalidLength)?,
            );
            cursor += 4;
            Ok(value)
        };
        let saturation = read_survival_f32()?;
        let exhaustion = read_survival_f32()?;
        let regen_elapsed = read_survival_f32()?;
        let starvation_elapsed = read_survival_f32()?;
        drop(read_survival_f32);
        let enabled = match bytes[cursor] {
            0 => false,
            1 => true,
            _ => return Err(PlayerSaveError::InvalidPlayerState),
        };
        cursor += 1;
        let survival = SurvivalState::from_snapshot(SurvivalSnapshot {
            health,
            food,
            saturation,
            exhaustion,
            regen_elapsed,
            starvation_elapsed,
            enabled,
        })
        .map_err(|_| PlayerSaveError::InvalidPlayerState)?;

        let mut slots = [ItemStack::EMPTY; INVENTORY_SLOTS];
        for slot in &mut slots {
            let block = u16::from_le_bytes([bytes[cursor], bytes[cursor + 1]]);
            let count = u16::from_le_bytes([bytes[cursor + 2], bytes[cursor + 3]]);
            cursor += STACK_SIZE;
            *slot = ItemStack {
                block: Block(block),
                count,
            };
        }
        if cursor != bytes.len() - 4 {
            return Err(PlayerSaveError::InvalidLength);
        }
        let player = PlayerState {
            position,
            velocity,
            yaw,
            pitch,
            on_ground,
        };
        if !valid_player(player) {
            return Err(PlayerSaveError::InvalidPlayerState);
        }
        let inventory = Inventory::from_snapshot(slots, selected)
            .map_err(|_| PlayerSaveError::InvalidInventory)?;
        Ok(Self {
            player,
            inventory,
            tick,
            survival,
        })
    }
}

/// Content-key player snapshot. Unlike PlayerSave v2/v3, this format can retain
/// non-block items such as planks and sticks without coercing them into blocks.
#[derive(Clone, Debug, PartialEq)]
pub struct ContentPlayerSave {
    pub player: PlayerState,
    pub inventory: ContentInventory,
    pub tick: u64,
    pub survival: SurvivalState,
}

impl ContentPlayerSave {
    pub const VERSION: u16 = 5;

    pub fn new(
        player: PlayerState,
        inventory: ContentInventory,
        tick: u64,
        survival: SurvivalState,
    ) -> Self {
        Self {
            player,
            inventory,
            tick,
            survival,
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, PlayerSaveError> {
        if !valid_player(self.player) {
            return Err(PlayerSaveError::InvalidPlayerState);
        }
        let mut legacy_inventory = Inventory::new();
        legacy_inventory.select_hotbar(self.inventory.selected_hotbar());
        let legacy_prefix = PlayerSave::new(self.player, legacy_inventory, self.tick)
            .with_survival(self.survival)
            .encode()?;
        let stable = StableItemInventory::from_inventory(&self.inventory)
            .encode()
            .map_err(PlayerSaveError::StableInventory)?;

        let mut bytes = Vec::with_capacity(HEADER_SIZE + PLAYER_SIZE + 2 + stable.len() + 4);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&Self::VERSION.to_le_bytes());
        let declared_offset = bytes.len();
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&legacy_prefix[HEADER_SIZE..HEADER_SIZE + PLAYER_SIZE]);
        bytes.extend_from_slice(&(stable.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&stable);
        let declared = bytes.len() + 4;
        bytes[declared_offset..declared_offset + 4]
            .copy_from_slice(&(declared as u32).to_le_bytes());
        let checksum = checksum32(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        if bytes.len() > rustoria_world::MAX_PLAYER_SNAPSHOT_SIZE {
            return Err(PlayerSaveError::InvalidLength);
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8], registry: &ItemRegistry) -> Result<Self, PlayerSaveError> {
        if bytes.len() < HEADER_SIZE + PLAYER_SIZE + 2 + 4
            || bytes.len() > rustoria_world::MAX_PLAYER_SNAPSHOT_SIZE
        {
            return Err(PlayerSaveError::InvalidLength);
        }
        if &bytes[..4] != MAGIC {
            return Err(PlayerSaveError::InvalidMagic);
        }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version != 4 && version != Self::VERSION {
            return Err(PlayerSaveError::UnsupportedVersion);
        }
        let declared = u32::from_le_bytes(
            bytes[6..10]
                .try_into()
                .map_err(|_| PlayerSaveError::InvalidLength)?,
        ) as usize;
        if declared != bytes.len() {
            return Err(PlayerSaveError::InvalidLength);
        }
        let payload_end = bytes.len() - 4;
        let stored = u32::from_le_bytes(
            bytes[payload_end..]
                .try_into()
                .map_err(|_| PlayerSaveError::InvalidLength)?,
        );
        if checksum32(&bytes[..payload_end]) != stored {
            return Err(PlayerSaveError::ChecksumMismatch);
        }

        let stable_len_offset = HEADER_SIZE + PLAYER_SIZE;
        let stable_len =
            u16::from_le_bytes([bytes[stable_len_offset], bytes[stable_len_offset + 1]]) as usize;
        let stable_start = stable_len_offset + 2;
        if stable_start.checked_add(stable_len) != Some(payload_end) {
            return Err(PlayerSaveError::InvalidLength);
        }
        let stable = StableItemInventory::decode(&bytes[stable_start..payload_end], registry)
            .map_err(PlayerSaveError::StableInventory)?;

        // Reuse the established v2 player/survival validator with an empty
        // legacy block inventory; the RITM payload remains authoritative.
        let mut legacy = Vec::with_capacity(PLAYER_SAVE_SIZE);
        legacy.extend_from_slice(MAGIC);
        legacy.extend_from_slice(&PLAYER_SAVE_VERSION.to_le_bytes());
        legacy.extend_from_slice(&(PLAYER_SAVE_SIZE as u32).to_le_bytes());
        legacy.extend_from_slice(&bytes[HEADER_SIZE..HEADER_SIZE + PLAYER_SIZE]);
        legacy.extend(std::iter::repeat(0).take(INVENTORY_SLOTS * STACK_SIZE));
        let legacy_checksum = checksum32(&legacy);
        legacy.extend_from_slice(&legacy_checksum.to_le_bytes());
        let player_state = PlayerSave::decode(&legacy)?;
        if stable.selected_hotbar() != player_state.inventory.selected_hotbar() {
            return Err(PlayerSaveError::InvalidInventory);
        }
        let inventory = stable
            .to_inventory(registry)
            .map_err(PlayerSaveError::StableInventory)?;
        Ok(Self {
            player: player_state.player,
            inventory,
            tick: player_state.tick,
            survival: player_state.survival,
        })
    }

    /// Converts an existing block-only save only when every occupied block has
    /// an explicit registered placeable-item binding.
    pub fn from_legacy(
        legacy: PlayerSave,
        blocks: &BlockRegistry,
        items: &ItemRegistry,
    ) -> Result<Self, PlayerSaveError> {
        let mut slots = [(Block::AIR, 0); CRAFTING_INVENTORY_SLOTS];
        for (index, stack) in legacy.inventory.snapshot_slots().into_iter().enumerate() {
            slots[index] = (stack.block, stack.count);
        }
        let inventory = ContentInventory::from_block_slots(
            slots,
            legacy.inventory.selected_hotbar(),
            blocks,
            items,
        )
        .map_err(|_| PlayerSaveError::InvalidInventory)?;
        Ok(Self {
            player: legacy.player,
            inventory,
            tick: legacy.tick,
            survival: legacy.survival,
        })
    }
}

fn valid_player(player: PlayerState) -> bool {
    [
        player.position.x,
        player.position.y,
        player.position.z,
        player.velocity.x,
        player.velocity.y,
        player.velocity.z,
        player.yaw,
        player.pitch,
    ]
    .iter()
    .all(|v| v.is_finite())
        && player.position.y >= 0.0
        && player.position.y < rustoria_world::CHUNK_HEIGHT as f32
        && player.pitch.abs() <= 1.5534
}

fn checksum32(bytes: &[u8]) -> u32 {
    let mut hash = 0x811c9dc5u32;
    for byte in bytes {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(0x01000193);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_content_registry::stable_inventory::STABLE_INVENTORY_SLOTS;

    #[test]
    fn player_inventory_round_trip_preserves_state() {
        let mut inventory = Inventory::new();
        let legacy_external_block = Block(LEGACY_EXTERNAL_BLOCK_ID_START);
        inventory.insert(legacy_external_block, 12).unwrap();
        inventory.select_hotbar(2);
        let player = PlayerState {
            position: Vec3::new(3.5, 12.0, -4.5),
            velocity: Vec3::new(0.2, 0.0, -0.3),
            yaw: 1.2,
            pitch: -0.4,
            on_ground: true,
        };
        let save = PlayerSave::new(player, inventory, 987);
        let encoded = save.encode().unwrap();
        assert_eq!(encoded.len(), PLAYER_SAVE_SIZE);
        let decoded = PlayerSave::decode(&encoded).unwrap();
        assert_eq!(decoded.player, player);
        assert_eq!(decoded.inventory.selected_hotbar(), 2);
        assert_eq!(
            decoded.inventory.slot(0).unwrap().block,
            legacy_external_block
        );
        assert_eq!(decoded.inventory.slot(0).unwrap().count, 12);
        assert_eq!(decoded.tick, 987);
        assert_eq!(decoded.survival, save.survival);
    }

    #[test]
    fn stable_v3_player_save_round_trips_by_content_key() {
        let registry = BlockRegistry::new();
        let mut inventory = Inventory::new();
        inventory.insert(Block::STONE, 12).unwrap();
        inventory.select_hotbar(2);
        let player = PlayerState {
            position: Vec3::new(3.5, 12.0, -4.5),
            velocity: Vec3::new(0.2, 0.0, -0.3),
            yaw: 1.2,
            pitch: -0.4,
            on_ground: true,
        };
        let save = PlayerSave::new(player, inventory, 987);
        let encoded = save.encode_stable(&registry).unwrap();
        assert_eq!(u16::from_le_bytes([encoded[4], encoded[5]]), 3);
        let decoded = PlayerSave::decode_stable(&encoded, &registry).unwrap();
        assert_eq!(decoded.player, player);
        assert_eq!(decoded.inventory.slot(0).unwrap().block, Block::STONE);
        assert_eq!(decoded.inventory.slot(0).unwrap().count, 12);
        assert_eq!(decoded.inventory.selected_hotbar(), 2);
        assert_eq!(decoded.tick, 987);
    }

    #[test]
    fn stable_v3_rejects_unknown_runtime_and_missing_content() {
        let empty_registry = BlockRegistry::new();
        let mut inventory = Inventory::new();
        inventory.insert(Block(777), 1).unwrap();
        let save = PlayerSave::new(PlayerState::spawn(Vec3::new(1.0, 2.0, 3.0)), inventory, 0);
        assert!(matches!(
            save.encode_stable(&empty_registry),
            Err(PlayerSaveError::StableInventory(
                StableInventoryError::UnknownContentKey
            ))
        ));

        let mut with_content = BlockRegistry::new();
        with_content
            .register_builtin_block(
                rustoria_content_registry::ContentKey::new("rustoria:ruby").unwrap(),
                Block(12),
                true,
                true,
                0,
            )
            .unwrap();
        let mut content_inventory = Inventory::new();
        content_inventory.insert(Block(12), 3).unwrap();
        let content_save = PlayerSave::new(
            PlayerState::spawn(Vec3::new(1.0, 2.0, 3.0)),
            content_inventory,
            0,
        );
        let bytes = content_save.encode_stable(&with_content).unwrap();
        assert!(matches!(
            PlayerSave::decode_stable(&bytes, &empty_registry),
            Err(PlayerSaveError::StableInventory(
                StableInventoryError::UnknownContentKey
            ))
        ));
    }

    #[test]
    fn stable_v3_checksum_and_legacy_v2_reader_are_preserved() {
        let registry = BlockRegistry::new();
        let save = PlayerSave::new(
            PlayerState::spawn(Vec3::new(1.0, 2.0, 3.0)),
            Inventory::new(),
            0,
        );
        let legacy = save.encode().unwrap();
        assert_eq!(PlayerSave::decode(&legacy).unwrap().tick, 0);
        let mut stable = save.encode_stable(&registry).unwrap();
        let last = stable.len() - 5;
        stable[last] ^= 0x40;
        assert!(matches!(
            PlayerSave::decode_stable(&stable, &registry),
            Err(PlayerSaveError::ChecksumMismatch)
        ));
    }

    #[test]
    fn legacy_v2_migration_requires_explicit_mapping_and_preserves_player_state() {
        let registry = BlockRegistry::new();
        let mut inventory = Inventory::new();
        let legacy_external_block = Block(LEGACY_EXTERNAL_BLOCK_ID_START);
        inventory.insert(legacy_external_block, 12).unwrap();
        inventory.select_hotbar(2);
        let player = PlayerState {
            position: Vec3::new(3.5, 12.0, -4.5),
            velocity: Vec3::new(0.2, 0.0, -0.3),
            yaw: 1.2,
            pitch: -0.4,
            on_ground: true,
        };
        let mut survival = SurvivalState::new();
        survival.apply_damage(3);
        let legacy = PlayerSave::new(player, inventory, 987)
            .with_survival(survival)
            .encode()
            .unwrap();
        let mapping = [(
            legacy_external_block,
            rustoria_content_registry::ContentKey::new("rustoria:stone").unwrap(),
        )];

        let migrated = PlayerSave::migrate_v2_to_stable(&legacy, &mapping, &registry).unwrap();
        let restored = PlayerSave::decode_stable(&migrated, &registry).unwrap();
        assert_eq!(restored.player, player);
        assert_eq!(restored.inventory.slot(0).unwrap().block, Block::STONE);
        assert_eq!(restored.inventory.slot(0).unwrap().count, 12);
        assert_eq!(restored.inventory.selected_hotbar(), 2);
        assert_eq!(restored.tick, 987);
        assert_eq!(restored.survival, survival);
    }

    #[test]
    fn legacy_v2_migration_rejects_missing_duplicate_and_unknown_mappings() {
        let registry = BlockRegistry::new();
        let mut inventory = Inventory::new();
        let legacy_external_block = Block(LEGACY_EXTERNAL_BLOCK_ID_START);
        inventory.insert(legacy_external_block, 1).unwrap();
        let legacy = PlayerSave::new(PlayerState::spawn(Vec3::new(1.0, 2.0, 3.0)), inventory, 0)
            .encode()
            .unwrap();
        assert_eq!(
            PlayerSave::migrate_v2_to_stable(&legacy, &[], &registry),
            Err(PlayerSaveError::MissingLegacyBlockMapping)
        );
        let key = rustoria_content_registry::ContentKey::new("rustoria:stone").unwrap();
        let duplicate = [
            (legacy_external_block, key.clone()),
            (legacy_external_block, key),
        ];
        assert_eq!(
            PlayerSave::migrate_v2_to_stable(&legacy, &duplicate, &registry),
            Err(PlayerSaveError::DuplicateLegacyBlockMapping)
        );
        let unknown = [(
            legacy_external_block,
            rustoria_content_registry::ContentKey::new("example:missing").unwrap(),
        )];
        assert_eq!(
            PlayerSave::migrate_v2_to_stable(&legacy, &unknown, &registry),
            Err(PlayerSaveError::UnknownMappedContentKey)
        );
    }

    #[test]
    fn rejects_corrupt_and_wrong_version_data() {
        let save = PlayerSave::new(
            PlayerState::spawn(Vec3::new(1.0, 2.0, 3.0)),
            Inventory::new(),
            0,
        );
        let mut bytes = save.encode().unwrap();
        bytes[20] ^= 0x80;
        assert!(matches!(
            PlayerSave::decode(&bytes),
            Err(PlayerSaveError::ChecksumMismatch)
        ));
        let mut bytes = save.encode().unwrap();
        bytes[4] = 99;
        assert!(matches!(
            PlayerSave::decode(&bytes),
            Err(PlayerSaveError::UnsupportedVersion)
        ));
    }

    #[test]
    fn content_player_save_v5_preserves_tool_durability_and_non_block_items() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        inventory
            .insert_registered(
                rustoria_content_registry::ContentKey::new("rustoria:stone").unwrap(),
                12,
                &content.items,
            )
            .unwrap();
        inventory
            .insert_registered(
                rustoria_content_registry::ContentKey::new("rustoria:stick").unwrap(),
                5,
                &content.items,
            )
            .unwrap();
        inventory
            .insert_registered(
                rustoria_content_registry::ContentKey::new("rustoria:iron_pickaxe").unwrap(),
                1,
                &content.items,
            )
            .unwrap();
        inventory
            .set_tool_durability(2, 73, &content.items)
            .unwrap();
        inventory
            .insert_registered_at(
                CRAFTING_INVENTORY_SLOTS - 1,
                rustoria_content_registry::ContentKey::new("rustoria:apple").unwrap(),
                4,
                &content.items,
            )
            .unwrap();
        inventory.select_hotbar(3);
        let player = PlayerState::spawn(Vec3::new(2.5, 8.0, 3.5));
        let mut survival = SurvivalState::new();
        survival.apply_damage(3);
        let save = ContentPlayerSave::new(player, inventory.clone(), 456, survival);
        let encoded = save.encode().unwrap();
        assert_eq!(
            u16::from_le_bytes([encoded[4], encoded[5]]),
            ContentPlayerSave::VERSION
        );
        let restored = ContentPlayerSave::decode(&encoded, &content.items).unwrap();
        assert_eq!(restored.player, player);
        assert_eq!(restored.inventory, inventory);
        assert_eq!(
            restored
                .inventory
                .slot(CRAFTING_INVENTORY_SLOTS - 1)
                .unwrap()
                .item
                .as_str(),
            "rustoria:apple"
        );
        assert_eq!(restored.tick, 456);
        assert_eq!(restored.survival, survival);
    }

    #[test]
    fn content_player_save_v4_remains_readable_with_full_tool_durability_defaults() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        inventory
            .insert_registered(
                rustoria_content_registry::ContentKey::new("rustoria:iron_pickaxe").unwrap(),
                1,
                &content.items,
            )
            .unwrap();
        inventory
            .set_tool_durability(0, 73, &content.items)
            .unwrap();
        let encoded = ContentPlayerSave::new(
            PlayerState::spawn(Vec3::new(1.0, 2.0, 3.0)),
            inventory,
            7,
            SurvivalState::new(),
        )
        .encode()
        .unwrap();

        // Recreate the original 27-slot RPLY v4 / RITM v1 payload.
        let stable = {
            let mut bytes = Vec::new();
            bytes.extend_from_slice(b"RITM");
            bytes.extend_from_slice(&1_u16.to_le_bytes());
            bytes.push(STABLE_INVENTORY_SLOTS as u8);
            bytes.push(0);
            let key = b"rustoria:iron_pickaxe";
            bytes.push(1);
            bytes.extend_from_slice(&1_u16.to_le_bytes());
            bytes.push(key.len() as u8);
            bytes.extend_from_slice(key);
            bytes.extend(std::iter::repeat(0).take(STABLE_INVENTORY_SLOTS - 1));
            let checksum = checksum32(&bytes);
            bytes.extend_from_slice(&checksum.to_le_bytes());
            bytes
        };

        let mut legacy = Vec::new();
        legacy.extend_from_slice(MAGIC);
        legacy.extend_from_slice(&4_u16.to_le_bytes());
        legacy.extend_from_slice(&0_u32.to_le_bytes());
        legacy.extend_from_slice(&encoded[HEADER_SIZE..HEADER_SIZE + PLAYER_SIZE]);
        legacy.extend_from_slice(&(stable.len() as u16).to_le_bytes());
        legacy.extend_from_slice(&stable);
        let declared = (legacy.len() + 4) as u32;
        legacy[6..10].copy_from_slice(&declared.to_le_bytes());
        let checksum = checksum32(&legacy);
        legacy.extend_from_slice(&checksum.to_le_bytes());

        let restored = ContentPlayerSave::decode(&legacy, &content.items).unwrap();
        assert_eq!(restored.inventory.tool_durability(0), Some(250));
        assert_eq!(
            restored.inventory.slot(0).unwrap().item.as_str(),
            "rustoria:iron_pickaxe"
        );
        assert!(restored.inventory.slot(STABLE_INVENTORY_SLOTS).is_none());
    }
    #[test]
    fn content_player_save_rejects_unknown_items_and_checksum_damage() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut inventory = ContentInventory::new();
        inventory
            .insert(
                rustoria_content_registry::ContentKey::new("example:missing").unwrap(),
                1,
                64,
            )
            .unwrap();
        let save = ContentPlayerSave::new(
            PlayerState::spawn(Vec3::new(1.0, 2.0, 3.0)),
            inventory,
            0,
            SurvivalState::new(),
        );
        let encoded = save.encode().unwrap();
        assert_eq!(
            ContentPlayerSave::decode(&encoded, &content.items),
            Err(PlayerSaveError::StableInventory(
                StableInventoryError::UnknownContentKey
            ))
        );

        let mut valid_inventory = ContentInventory::new();
        valid_inventory
            .insert_registered(
                rustoria_content_registry::ContentKey::new("rustoria:stick").unwrap(),
                1,
                &content.items,
            )
            .unwrap();
        let mut damaged = ContentPlayerSave::new(
            PlayerState::spawn(Vec3::new(1.0, 2.0, 3.0)),
            valid_inventory,
            0,
            SurvivalState::new(),
        )
        .encode()
        .unwrap();
        let last = damaged.len() - 5;
        damaged[last] ^= 0x20;
        assert_eq!(
            ContentPlayerSave::decode(&damaged, &content.items),
            Err(PlayerSaveError::ChecksumMismatch)
        );
    }

    #[test]
    fn content_player_save_converts_only_explicitly_bound_legacy_blocks() {
        let content = rustoria_content_registry::BaseGameContent::new();
        let mut legacy_inventory = Inventory::new();
        legacy_inventory.insert(Block::STONE, 7).unwrap();
        legacy_inventory.select_hotbar(2);
        let legacy = PlayerSave::new(
            PlayerState::spawn(Vec3::new(1.0, 2.0, 3.0)),
            legacy_inventory,
            19,
        );
        let migrated =
            ContentPlayerSave::from_legacy(legacy, &content.blocks, &content.items).unwrap();
        assert_eq!(
            migrated.inventory.slot(0).unwrap().item.as_str(),
            "rustoria:stone"
        );
        assert_eq!(migrated.inventory.selected_hotbar(), 2);
        assert_eq!(migrated.tick, 19);
    }
}
