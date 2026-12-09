//! Bounded world-space item stacks with stable IDs and validated persistence.
//!
//! Owns stack creation, merging, bounded motion, removal, and versioned persistence.

use rustoria_content_registry::ContentKey;
use rustoria_world::World;

pub const MAX_DROPPED_ITEM_STACKS: usize = 48;
pub const MAX_DROPPED_ITEM_STACK_SIZE: u16 = 64;
const MAGIC: [u8; 4] = *b"RDIT";
const VERSION: u16 = 1;
const HEADER: usize = 16;
const ENTRY_FIXED: usize = 40;
const TRAILER: usize = 8;
pub const MAX_DROPPED_ITEM_SAVE_BYTES: usize =
    HEADER + MAX_DROPPED_ITEM_STACKS * (ENTRY_FIXED + 96) + TRAILER;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DroppedItemError {
    InvalidHeader,
    UnsupportedVersion,
    InvalidLength,
    CapacityReached,
    InvalidItem,
    InvalidStack,
    InvalidPosition,
    InvalidVelocity,
    InvalidIdSpace,
    DuplicateId,
    ChecksumMismatch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DroppedItemSnapshot<'a> {
    pub id: u64,
    pub item: &'a ContentKey,
    pub count: u16,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub age_ticks: u32,
}

#[derive(Clone, Debug, PartialEq)]
struct DroppedItem {
    id: u64,
    item: ContentKey,
    count: u16,
    position: [f32; 3],
    velocity: [f32; 3],
    age_ticks: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DroppedItemManager {
    stacks: Vec<DroppedItem>,
    next_id: u64,
}

impl Default for DroppedItemManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DroppedItemManager {
    pub fn new() -> Self {
        Self {
            stacks: Vec::with_capacity(MAX_DROPPED_ITEM_STACKS),
            next_id: 1,
        }
    }

    pub fn len(&self) -> usize {
        self.stacks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.stacks.is_empty()
    }

    pub fn snapshots(&self) -> impl ExactSizeIterator<Item = DroppedItemSnapshot<'_>> {
        self.stacks.iter().map(|stack| DroppedItemSnapshot {
            id: stack.id,
            item: &stack.item,
            count: stack.count,
            position: stack.position,
            velocity: stack.velocity,
            age_ticks: stack.age_ticks,
        })
    }

    /// Adds a stack atomically, merging nearby matching stacks before allocating
    /// new IDs. If the bounded manager cannot hold the complete quantity, it is
    /// left unchanged and CapacityReached is returned.
    pub fn spawn_stack(
        &mut self,
        item: ContentKey,
        count: u16,
        max_stack: u16,
        position: [f32; 3],
        velocity: [f32; 3],
    ) -> Result<(), DroppedItemError> {
        if count == 0 || max_stack == 0 || max_stack > MAX_DROPPED_ITEM_STACK_SIZE {
            return Err(DroppedItemError::InvalidStack);
        }
        if !valid_vector(position) || position[1] < 0.0 || position[1] >= 256.0 {
            return Err(DroppedItemError::InvalidPosition);
        }
        if !valid_vector(velocity) || velocity.iter().any(|value| value.abs() > 64.0) {
            return Err(DroppedItemError::InvalidVelocity);
        }
        if ContentKey::new(item.as_str()).is_err() {
            return Err(DroppedItemError::InvalidItem);
        }

        let mut next = self.clone();
        let mut remaining = count;
        for stack in &mut next.stacks {
            if stack.item != item || distance_squared(stack.position, position) > 2.25 {
                continue;
            }
            let room = max_stack.saturating_sub(stack.count);
            let moved = room.min(remaining);
            stack.count += moved;
            remaining -= moved;
            if remaining == 0 {
                *self = next;
                return Ok(());
            }
        }

        while remaining > 0 {
            if next.stacks.len() >= MAX_DROPPED_ITEM_STACKS || next.next_id == 0 {
                return Err(DroppedItemError::CapacityReached);
            }
            let stack_count = remaining.min(max_stack);
            let id = next.next_id;
            next.next_id = next
                .next_id
                .checked_add(1)
                .ok_or(DroppedItemError::InvalidIdSpace)?;
            next.stacks.push(DroppedItem {
                id,
                item: item.clone(),
                count: stack_count,
                position,
                velocity,
                age_ticks: 0,
            });
            remaining -= stack_count;
        }
        *self = next;
        Ok(())
    }

    /// Advances bounded item motion against the authoritative loaded world.
    /// Missing chunks act as solid streaming boundaries so items cannot fall
    /// into unloaded space. The caller supplies fixed-step simulation time.
    pub fn tick(&mut self, world: &World, delta_seconds: f32) {
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
            return;
        }
        let dt = delta_seconds.min(0.05);
        for stack in &mut self.stacks {
            stack.age_ticks = stack.age_ticks.saturating_add(1);
            stack.velocity[1] = (stack.velocity[1] - 18.0 * dt).max(-24.0);

            let next_y = stack.position[1] + stack.velocity[1] * dt;
            if next_y <= 0.15 {
                stack.position[1] = 0.15;
                stack.velocity[1] = 0.0;
            } else if item_cell_blocked(world, stack.position[0], next_y - 0.15, stack.position[2])
            {
                stack.position[1] = (next_y - 0.15).floor() + 1.15;
                stack.velocity[1] = 0.0;
            } else {
                stack.position[1] = next_y;
            }

            let next_x = stack.position[0] + stack.velocity[0] * dt;
            if item_cell_blocked(world, next_x, stack.position[1], stack.position[2]) {
                stack.velocity[0] = 0.0;
            } else {
                stack.position[0] = next_x;
            }

            let next_z = stack.position[2] + stack.velocity[2] * dt;
            if item_cell_blocked(world, stack.position[0], stack.position[1], next_z) {
                stack.velocity[2] = 0.0;
            } else {
                stack.position[2] = next_z;
            }

            stack.velocity[0] *= 0.82;
            stack.velocity[2] *= 0.82;
            if stack.velocity[0].abs() < 0.01 {
                stack.velocity[0] = 0.0;
            }
            if stack.velocity[2].abs() < 0.01 {
                stack.velocity[2] = 0.0;
            }
        }
        self.stacks.retain(|stack| {
            stack.age_ticks < 18_000
                && valid_vector(stack.position)
                && stack.position[1] >= 0.0
                && stack.position[1] < 256.0
        });
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let Some(index) = self.stacks.iter().position(|stack| stack.id == id) else {
            return false;
        };
        self.stacks.swap_remove(index);
        true
    }

    /// Encodes a compact little-endian snapshot with a corruption-detection digest.
    pub fn encode_save(&self) -> Result<Vec<u8>, DroppedItemError> {
        if self.stacks.len() > MAX_DROPPED_ITEM_STACKS || self.next_id == 0 {
            return Err(DroppedItemError::InvalidIdSpace);
        }
        let mut bytes = Vec::with_capacity(MAX_DROPPED_ITEM_SAVE_BYTES);
        bytes.extend_from_slice(&MAGIC);
        bytes.extend_from_slice(&VERSION.to_le_bytes());
        bytes.extend_from_slice(&(self.stacks.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&self.next_id.to_le_bytes());
        for stack in &self.stacks {
            let key = stack.item.as_str().as_bytes();
            if key.is_empty()
                || key.len() > 96
                || stack.count == 0
                || stack.count > 64
                || !valid_vector(stack.position)
                || stack.position[1] < 0.0
                || stack.position[1] >= 256.0
                || !valid_vector(stack.velocity)
                || stack.velocity.iter().any(|value| value.abs() > 64.0)
            {
                return Err(DroppedItemError::InvalidStack);
            }
            bytes.extend_from_slice(&stack.id.to_le_bytes());
            bytes.extend_from_slice(&stack.count.to_le_bytes());
            bytes.push(key.len() as u8);
            bytes.push(0);
            for value in stack.position.into_iter().chain(stack.velocity) {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            bytes.extend_from_slice(&stack.age_ticks.to_le_bytes());
            bytes.extend_from_slice(key);
        }
        let digest = digest64(&bytes);
        bytes.extend_from_slice(&digest.to_le_bytes());
        if bytes.len() > MAX_DROPPED_ITEM_SAVE_BYTES {
            return Err(DroppedItemError::InvalidLength);
        }
        Ok(bytes)
    }

    /// Decodes into a fresh manager and publishes no partial state on failure.
    pub fn decode_save(bytes: &[u8]) -> Result<Self, DroppedItemError> {
        if bytes.len() < HEADER + TRAILER || bytes.get(..4) != Some(&MAGIC[..]) {
            return Err(DroppedItemError::InvalidHeader);
        }
        if read_u16(bytes, 4) != VERSION {
            return Err(DroppedItemError::UnsupportedVersion);
        }
        let count = usize::from(read_u16(bytes, 6));
        let next_id = read_u64(bytes, 8);
        if count > MAX_DROPPED_ITEM_STACKS || next_id == 0 {
            return Err(DroppedItemError::InvalidIdSpace);
        }
        let checksum_at = bytes.len() - TRAILER;
        if read_u64(bytes, checksum_at) != digest64(&bytes[..checksum_at]) {
            return Err(DroppedItemError::ChecksumMismatch);
        }
        let mut offset = HEADER;
        let mut stacks = Vec::with_capacity(MAX_DROPPED_ITEM_STACKS);
        let mut maximum_id = 0_u64;
        for _ in 0..count {
            if offset
                .checked_add(ENTRY_FIXED)
                .map_or(true, |end| end > checksum_at)
            {
                return Err(DroppedItemError::InvalidLength);
            }
            let id = read_u64(bytes, offset);
            let stack_count = read_u16(bytes, offset + 8);
            let key_len = usize::from(bytes[offset + 10]);
            if bytes[offset + 11] != 0 || key_len == 0 || key_len > 96 {
                return Err(DroppedItemError::InvalidStack);
            }
            let mut values = [0.0_f32; 6];
            for (index, value) in values.iter_mut().enumerate() {
                let start = offset + 12 + index * 4;
                *value =
                    f32::from_le_bytes(bytes[start..start + 4].try_into().expect("bounded entry"));
            }
            let age_ticks = read_u32(bytes, offset + 36);
            let key_start = offset + ENTRY_FIXED;
            let key_end = key_start
                .checked_add(key_len)
                .ok_or(DroppedItemError::InvalidLength)?;
            if key_end > checksum_at || id == 0 || stack_count == 0 || stack_count > 64 {
                return Err(DroppedItemError::InvalidStack);
            }
            let key = std::str::from_utf8(&bytes[key_start..key_end])
                .map_err(|_| DroppedItemError::InvalidItem)?;
            let item = ContentKey::new(key).map_err(|_| DroppedItemError::InvalidItem)?;
            let position = [values[0], values[1], values[2]];
            let velocity = [values[3], values[4], values[5]];
            if !valid_vector(position)
                || position[1] < 0.0
                || position[1] >= 256.0
                || !valid_vector(velocity)
                || velocity.iter().any(|value| value.abs() > 64.0)
            {
                return Err(DroppedItemError::InvalidPosition);
            }
            if stacks.iter().any(|stack: &DroppedItem| stack.id == id) {
                return Err(DroppedItemError::DuplicateId);
            }
            maximum_id = maximum_id.max(id);
            stacks.push(DroppedItem {
                id,
                item,
                count: stack_count,
                position,
                velocity,
                age_ticks,
            });
            offset = key_end;
        }
        if offset != checksum_at {
            return Err(DroppedItemError::InvalidLength);
        }
        if next_id <= maximum_id {
            return Err(DroppedItemError::InvalidIdSpace);
        }
        Ok(Self { stacks, next_id })
    }
}

fn item_cell_blocked(world: &World, x: f32, y: f32, z: f32) -> bool {
    if !x.is_finite() || !y.is_finite() || !z.is_finite() || y < 0.0 || y >= 256.0 {
        return true;
    }
    world
        .get_block(x.floor() as i32, y.floor() as usize, z.floor() as i32)
        .map_or(true, |block| !block.is_air())
}

fn valid_vector(values: [f32; 3]) -> bool {
    values
        .iter()
        .all(|value| value.is_finite() && value.abs() <= i32::MAX as f32 / 2.0)
}
fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}
fn digest64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}
fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("bounded header"),
    )
}
fn read_u64(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(
        bytes[offset..offset + 8]
            .try_into()
            .expect("bounded header"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> ContentKey {
        ContentKey::new("rustoria:raw_beef").unwrap()
    }

    #[test]
    fn nearby_matching_stacks_merge_before_allocating() {
        let mut manager = DroppedItemManager::new();
        manager
            .spawn_stack(key(), 40, 64, [2.0, 3.0, 4.0], [0.0; 3])
            .unwrap();
        manager
            .spawn_stack(key(), 30, 64, [2.5, 3.0, 4.0], [0.0; 3])
            .unwrap();
        let stacks: Vec<_> = manager.snapshots().collect();
        assert_eq!(stacks.len(), 2);
        assert_eq!(stacks[0].count, 64);
        assert_eq!(stacks[1].count, 6);
    }

    #[test]
    fn spawn_is_atomic_when_bounded_capacity_is_exhausted() {
        let mut manager = DroppedItemManager::new();
        for index in 0..MAX_DROPPED_ITEM_STACKS {
            let item = ContentKey::new(format!("rustoria:item_{index}")).unwrap();
            manager
                .spawn_stack(item, 1, 1, [index as f32 * 3.0, 2.0, 0.0], [0.0; 3])
                .unwrap();
        }
        let before = manager.encode_save().unwrap();
        assert_eq!(
            manager.spawn_stack(key(), 1, 1, [500.0, 2.0, 0.0], [0.0; 3]),
            Err(DroppedItemError::CapacityReached)
        );
        assert_eq!(manager.encode_save().unwrap(), before);
    }

    #[test]
    fn save_round_trip_preserves_stack_identity_and_motion() {
        let mut manager = DroppedItemManager::new();
        manager
            .spawn_stack(key(), 7, 64, [8.0, 4.0, 9.0], [1.0, 2.0, -1.0])
            .unwrap();
        let bytes = manager.encode_save().unwrap();
        let restored = DroppedItemManager::decode_save(&bytes).unwrap();
        assert_eq!(restored.snapshots().next().unwrap().count, 7);
        assert_eq!(
            restored.snapshots().next().unwrap().position,
            [8.0, 4.0, 9.0]
        );
        assert_eq!(restored.encode_save().unwrap(), bytes);
    }

    #[test]
    fn physics_settles_items_on_loaded_floor() {
        use rustoria_world::{Chunk, ChunkPosition, World};

        let mut world = World::new();
        let mut chunk = Chunk::new(ChunkPosition::default());
        for z in 0..16 {
            for x in 0..16 {
                chunk.set(x, 0, z, rustoria_world::Block::STONE);
            }
        }
        world.insert_chunk(chunk);

        let mut manager = DroppedItemManager::new();
        manager
            .spawn_stack(key(), 2, 64, [2.5, 3.0, 2.5], [0.0, 0.0, 0.0])
            .unwrap();
        for _ in 0..120 {
            manager.tick(&world, 1.0 / 60.0);
        }
        let settled = manager.snapshots().next().unwrap();
        assert!((1.14..=1.16).contains(&settled.position[1]));
        assert_eq!(settled.velocity[1], 0.0);
    }

    #[test]
    fn decoder_rejects_corruption_and_invalid_trailing_data() {
        let mut manager = DroppedItemManager::new();
        manager
            .spawn_stack(key(), 1, 64, [1.0, 1.0, 1.0], [0.0; 3])
            .unwrap();
        let mut bytes = manager.encode_save().unwrap();
        bytes[HEADER] ^= 1;
        assert_eq!(
            DroppedItemManager::decode_save(&bytes),
            Err(DroppedItemError::ChecksumMismatch)
        );
        let mut bytes = manager.encode_save().unwrap();
        bytes.insert(bytes.len() - TRAILER, 0);
        let digest = digest64(&bytes[..bytes.len() - TRAILER]);
        let end = bytes.len();
        bytes[end - 8..].copy_from_slice(&digest.to_le_bytes());
        assert_eq!(
            DroppedItemManager::decode_save(&bytes),
            Err(DroppedItemError::InvalidLength)
        );
    }
}
