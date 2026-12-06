//! Versioned, bounded player/inventory save data.
//! World chunks remain in rustoria-world's transactional snapshot format.

#![forbid(unsafe_code)]

use crate::{inventory::{Inventory, InventoryError, ItemStack, INVENTORY_SLOTS, HOTBAR_SLOTS, MAX_STACK_SIZE}, PlayerState, Vec3};
use rustoria_world::Block;

const MAGIC: &[u8; 4] = b"RPLY";
pub const PLAYER_SAVE_VERSION: u16 = 1;
const HEADER_SIZE: usize = 4 + 2 + 4;
const PLAYER_SIZE: usize = 7 * 4 + 1 + 1 + 2;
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
}

#[derive(Clone, Debug)]
pub struct PlayerSave {
    pub player: PlayerState,
    pub inventory: Inventory,
    pub tick: u64,
}

impl PlayerSave {
    pub fn new(player: PlayerState, inventory: Inventory, tick: u64) -> Self {
        Self { player, inventory, tick }
    }

    pub fn encode(&self) -> Result<Vec<u8>, PlayerSaveError> {
        if !valid_player(self.player) { return Err(PlayerSaveError::InvalidPlayerState); }
        let mut bytes = Vec::with_capacity(PLAYER_SAVE_SIZE);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&PLAYER_SAVE_VERSION.to_le_bytes());
        bytes.extend_from_slice(&(PLAYER_SAVE_SIZE as u32).to_le_bytes());
        for value in [self.player.position.x, self.player.position.y, self.player.position.z,
            self.player.velocity.x, self.player.velocity.y, self.player.velocity.z,
            self.player.yaw] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&self.player.pitch.to_le_bytes());
        bytes.push(u8::from(self.player.on_ground));
        bytes.push(self.inventory.selected_hotbar() as u8);
        bytes.extend_from_slice(&self.tick.to_le_bytes());
        for stack in self.inventory.snapshot_slots() {
            bytes.extend_from_slice(&stack.block.0.to_le_bytes());
            bytes.extend_from_slice(&stack.count.to_le_bytes());
        }
        let checksum = checksum32(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        if bytes.len() != PLAYER_SAVE_SIZE { return Err(PlayerSaveError::InvalidLength); }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, PlayerSaveError> {
        if bytes.len() != PLAYER_SAVE_SIZE { return Err(PlayerSaveError::InvalidLength); }
        if &bytes[0..4] != MAGIC { return Err(PlayerSaveError::InvalidMagic); }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version != PLAYER_SAVE_VERSION { return Err(PlayerSaveError::UnsupportedVersion); }
        let declared = u32::from_le_bytes(bytes[6..10].try_into().map_err(|_| PlayerSaveError::InvalidLength)?) as usize;
        if declared != bytes.len() { return Err(PlayerSaveError::InvalidLength); }
        let stored_checksum = u32::from_le_bytes(bytes[bytes.len()-4..].try_into().map_err(|_| PlayerSaveError::InvalidLength)?);
        if checksum32(&bytes[..bytes.len()-4]) != stored_checksum { return Err(PlayerSaveError::ChecksumMismatch); }

        let mut cursor = 10;
        let mut read_f32 = || -> Result<f32, PlayerSaveError> {
            let value = f32::from_le_bytes(bytes[cursor..cursor+4].try_into().map_err(|_| PlayerSaveError::InvalidLength)?);
            cursor += 4;
            Ok(value)
        };
        let position = Vec3::new(read_f32()?, read_f32()?, read_f32()?);
        let velocity = Vec3::new(read_f32()?, read_f32()?, read_f32()?);
        let yaw = read_f32()?;
        let pitch = read_f32()?;
        let on_ground = match bytes[cursor] { 0 => false, 1 => true, _ => return Err(PlayerSaveError::InvalidPlayerState) };
        cursor += 1;
        let selected = bytes[cursor] as usize;
        cursor += 1;
        let tick = u64::from_le_bytes(bytes[cursor..cursor+8].try_into().map_err(|_| PlayerSaveError::InvalidLength)?);
        cursor += 8;

        let mut slots = [ItemStack::EMPTY; INVENTORY_SLOTS];
        for slot in &mut slots {
            let block = u16::from_le_bytes([bytes[cursor], bytes[cursor+1]]);
            let count = u16::from_le_bytes([bytes[cursor+2], bytes[cursor+3]]);
            cursor += STACK_SIZE;
            *slot = ItemStack { block: Block(block), count };
        }
        if cursor != bytes.len()-4 { return Err(PlayerSaveError::InvalidLength); }
        let player = PlayerState { position, velocity, yaw, pitch, on_ground };
        if !valid_player(player) { return Err(PlayerSaveError::InvalidPlayerState); }
        let inventory = Inventory::from_snapshot(slots, selected).map_err(|_| PlayerSaveError::InvalidInventory)?;
        Ok(Self { player, inventory, tick })
    }
}

fn valid_player(player: PlayerState) -> bool {
    [player.position.x, player.position.y, player.position.z, player.velocity.x,
        player.velocity.y, player.velocity.z, player.yaw, player.pitch].iter().all(|v| v.is_finite())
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

    #[test]
    fn player_inventory_round_trip_preserves_state() {
        let mut inventory = Inventory::new();
        inventory.insert(Block(7), 12).unwrap();
        inventory.select_hotbar(2);
        let player = PlayerState {
            position: Vec3::new(3.5, 12.0, -4.5),
            velocity: Vec3::new(0.2, 0.0, -0.3),
            yaw: 1.2, pitch: -0.4, on_ground: true,
        };
        let save = PlayerSave::new(player, inventory, 987);
        let encoded = save.encode().unwrap();
        assert_eq!(encoded.len(), PLAYER_SAVE_SIZE);
        let decoded = PlayerSave::decode(&encoded).unwrap();
        assert_eq!(decoded.player, player);
        assert_eq!(decoded.inventory.selected_hotbar(), 2);
        assert_eq!(decoded.inventory.slot(0).unwrap().block, Block(7));
        assert_eq!(decoded.inventory.slot(0).unwrap().count, 12);
        assert_eq!(decoded.tick, 987);
    }

    #[test]
    fn rejects_corrupt_and_wrong_version_data() {
        let save = PlayerSave::new(PlayerState::spawn(Vec3::new(1.0, 2.0, 3.0)), Inventory::new(), 0);
        let mut bytes = save.encode().unwrap();
        bytes[20] ^= 0x80;
        assert_eq!(PlayerSave::decode(&bytes), Err(PlayerSaveError::ChecksumMismatch));
        let mut bytes = save.encode().unwrap();
        bytes[4] = 99;
        assert_eq!(PlayerSave::decode(&bytes), Err(PlayerSaveError::UnsupportedVersion));
    }
}
