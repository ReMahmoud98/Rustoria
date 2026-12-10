//! Bounded, save-ready ownership ledger for deterministic structure generation.
//!
//! The ledger stores only region identity, the deterministic plan fingerprint,
//! and per-chunk completion. Structure plans are re-derived from world metadata;
//! authored templates and placement decisions are never trusted from save bytes.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use rustoria_world::ChunkPosition;

use crate::structure_placement::{structure_plan_chunk_positions, StructurePlacement};

pub const MAX_PERSISTED_STRUCTURE_REGIONS: usize = 512;
pub const MAX_STRUCTURE_PLAN_CHUNKS: usize = 25;
pub const MAX_STRUCTURE_REGION_COORDINATE: i64 = 234_375;

const MAGIC: [u8; 4] = *b"RSTR";
const VERSION: u16 = 1;
const HEADER_BYTES: usize = 8;
const ENTRY_BYTES: usize = 29;
const TRAILER_BYTES: usize = 8;
const VALID_CHUNK_MASK: u32 = (1_u32 << MAX_STRUCTURE_PLAN_CHUNKS) - 1;

pub const MAX_STRUCTURE_LEDGER_SAVE_BYTES: usize =
    HEADER_BYTES + MAX_PERSISTED_STRUCTURE_REGIONS * ENTRY_BYTES + TRAILER_BYTES;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StructureLedgerError {
    CapacityReached,
    InvalidPlan,
    PlanMismatch,
    UnknownRegion,
    ChunkNotInPlan,
    InvalidSave,
    ChecksumMismatch,
    UnsupportedVersion,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct StructureRegionRecord {
    plan_fingerprint: u64,
    stamped_chunks: u32,
    rejected: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StructureGenerationLedger {
    regions: BTreeMap<(i64, i64), StructureRegionRecord>,
}

impl StructureGenerationLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.regions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.regions.is_empty()
    }

    pub fn reserve_region(
        &mut self,
        plan: &StructurePlacement,
    ) -> Result<(), StructureLedgerError> {
        let positions = validated_positions(plan)?;
        if positions.is_empty() || positions.len() > MAX_STRUCTURE_PLAN_CHUNKS {
            return Err(StructureLedgerError::InvalidPlan);
        }
        let key = (plan.region_x, plan.region_z);
        let fingerprint = plan_fingerprint(plan);
        if let Some(existing) = self.regions.get(&key) {
            return if existing.plan_fingerprint == fingerprint {
                Ok(())
            } else {
                Err(StructureLedgerError::PlanMismatch)
            };
        }
        if self.regions.len() >= MAX_PERSISTED_STRUCTURE_REGIONS {
            return Err(StructureLedgerError::CapacityReached);
        }
        self.regions.insert(
            key,
            StructureRegionRecord {
                plan_fingerprint: fingerprint,
                ..StructureRegionRecord::default()
            },
        );
        Ok(())
    }

    pub fn chunk_is_stamped(
        &self,
        plan: &StructurePlacement,
        position: ChunkPosition,
    ) -> Result<bool, StructureLedgerError> {
        let positions = validated_positions(plan)?;
        let index = positions
            .iter()
            .position(|candidate| *candidate == position)
            .ok_or(StructureLedgerError::ChunkNotInPlan)?;
        let Some(record) = self.regions.get(&(plan.region_x, plan.region_z)) else {
            return Ok(false);
        };
        ensure_matching_plan(record, plan)?;
        Ok(record.stamped_chunks & (1_u32 << index) != 0)
    }

    pub fn mark_chunk_stamped(
        &mut self,
        plan: &StructurePlacement,
        position: ChunkPosition,
    ) -> Result<(), StructureLedgerError> {
        self.reserve_region(plan)?;
        let positions = validated_positions(plan)?;
        let index = positions
            .iter()
            .position(|candidate| *candidate == position)
            .ok_or(StructureLedgerError::ChunkNotInPlan)?;
        let record = self
            .regions
            .get_mut(&(plan.region_x, plan.region_z))
            .ok_or(StructureLedgerError::UnknownRegion)?;
        if record.rejected {
            return Err(StructureLedgerError::InvalidPlan);
        }
        record.stamped_chunks |= 1_u32 << index;
        Ok(())
    }

    pub fn pending_chunks(
        &self,
        plan: &StructurePlacement,
        budget: usize,
    ) -> Result<Vec<ChunkPosition>, StructureLedgerError> {
        if budget == 0 {
            return Ok(Vec::new());
        }
        let positions = validated_positions(plan)?;
        let Some(record) = self.regions.get(&(plan.region_x, plan.region_z)) else {
            return Ok(positions.into_iter().take(budget).collect());
        };
        ensure_matching_plan(record, plan)?;
        if record.rejected {
            return Ok(Vec::new());
        }
        Ok(positions
            .into_iter()
            .enumerate()
            .filter_map(|(index, position)| {
                (record.stamped_chunks & (1_u32 << index) == 0).then_some(position)
            })
            .take(budget)
            .collect())
    }

    pub fn region_complete(&self, plan: &StructurePlacement) -> Result<bool, StructureLedgerError> {
        let positions = validated_positions(plan)?;
        let Some(record) = self.regions.get(&(plan.region_x, plan.region_z)) else {
            return Ok(false);
        };
        ensure_matching_plan(record, plan)?;
        if record.rejected {
            return Ok(false);
        }
        let required = if positions.len() == 32 {
            u32::MAX
        } else {
            (1_u32 << positions.len()) - 1
        };
        Ok(record.stamped_chunks & required == required)
    }

    pub fn reject_region(&mut self, plan: &StructurePlacement) -> Result<(), StructureLedgerError> {
        self.reserve_region(plan)?;
        let record = self
            .regions
            .get_mut(&(plan.region_x, plan.region_z))
            .ok_or(StructureLedgerError::UnknownRegion)?;
        record.rejected = true;
        Ok(())
    }

    pub fn encode_save(&self) -> Result<Vec<u8>, StructureLedgerError> {
        if self.regions.len() > MAX_PERSISTED_STRUCTURE_REGIONS {
            return Err(StructureLedgerError::InvalidSave);
        }
        let mut bytes =
            Vec::with_capacity(HEADER_BYTES + self.regions.len() * ENTRY_BYTES + TRAILER_BYTES);
        bytes.extend_from_slice(&MAGIC);
        bytes.extend_from_slice(&VERSION.to_le_bytes());
        bytes.extend_from_slice(&(self.regions.len() as u16).to_le_bytes());
        for (&(region_x, region_z), record) in &self.regions {
            if !valid_region(region_x, region_z) || record.stamped_chunks & !VALID_CHUNK_MASK != 0 {
                return Err(StructureLedgerError::InvalidSave);
            }
            bytes.extend_from_slice(&region_x.to_le_bytes());
            bytes.extend_from_slice(&region_z.to_le_bytes());
            bytes.extend_from_slice(&record.plan_fingerprint.to_le_bytes());
            bytes.extend_from_slice(&record.stamped_chunks.to_le_bytes());
            bytes.push(u8::from(record.rejected));
        }
        let checksum = checksum64(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        if bytes.len() > MAX_STRUCTURE_LEDGER_SAVE_BYTES {
            return Err(StructureLedgerError::InvalidSave);
        }
        Ok(bytes)
    }

    pub fn decode_save(bytes: &[u8]) -> Result<Self, StructureLedgerError> {
        if bytes.len() < HEADER_BYTES + TRAILER_BYTES || bytes.get(..4) != Some(&MAGIC) {
            return Err(StructureLedgerError::InvalidSave);
        }
        let version = read_u16(bytes, 4);
        if version != VERSION {
            return Err(StructureLedgerError::UnsupportedVersion);
        }
        let count = usize::from(read_u16(bytes, 6));
        if count > MAX_PERSISTED_STRUCTURE_REGIONS
            || bytes.len() != HEADER_BYTES + count * ENTRY_BYTES + TRAILER_BYTES
            || bytes.len() > MAX_STRUCTURE_LEDGER_SAVE_BYTES
        {
            return Err(StructureLedgerError::InvalidSave);
        }
        let checksum_offset = bytes.len() - TRAILER_BYTES;
        if read_u64(bytes, checksum_offset) != checksum64(&bytes[..checksum_offset]) {
            return Err(StructureLedgerError::ChecksumMismatch);
        }
        let mut regions = BTreeMap::new();
        let mut offset = HEADER_BYTES;
        for _ in 0..count {
            let region_x = read_i64(bytes, offset);
            let region_z = read_i64(bytes, offset + 8);
            let plan_fingerprint = read_u64(bytes, offset + 16);
            let stamped_chunks = read_u32(bytes, offset + 24);
            let flags = bytes[offset + 28];
            offset += ENTRY_BYTES;
            if !valid_region(region_x, region_z)
                || stamped_chunks & !VALID_CHUNK_MASK != 0
                || flags & !1 != 0
                || regions
                    .insert(
                        (region_x, region_z),
                        StructureRegionRecord {
                            plan_fingerprint,
                            stamped_chunks,
                            rejected: flags & 1 != 0,
                        },
                    )
                    .is_some()
            {
                return Err(StructureLedgerError::InvalidSave);
            }
        }
        Ok(Self { regions })
    }
}

fn validated_positions(
    plan: &StructurePlacement,
) -> Result<Vec<ChunkPosition>, StructureLedgerError> {
    if !valid_region(plan.region_x, plan.region_z) {
        return Err(StructureLedgerError::InvalidPlan);
    }
    let region_origin_x = plan
        .region_x
        .checked_mul(crate::structure_placement::STRUCTURE_REGION_BLOCKS)
        .ok_or(StructureLedgerError::InvalidPlan)?;
    let region_origin_z = plan
        .region_z
        .checked_mul(crate::structure_placement::STRUCTURE_REGION_BLOCKS)
        .ok_or(StructureLedgerError::InvalidPlan)?;
    let end_x = plan
        .origin_x
        .checked_add(i64::from(plan.width))
        .ok_or(StructureLedgerError::InvalidPlan)?;
    let end_z = plan
        .origin_z
        .checked_add(i64::from(plan.depth))
        .ok_or(StructureLedgerError::InvalidPlan)?;
    if plan.origin_x < region_origin_x
        || plan.origin_z < region_origin_z
        || end_x > region_origin_x + crate::structure_placement::STRUCTURE_REGION_BLOCKS
        || end_z > region_origin_z + crate::structure_placement::STRUCTURE_REGION_BLOCKS
    {
        return Err(StructureLedgerError::InvalidPlan);
    }
    let positions =
        structure_plan_chunk_positions(plan).map_err(|_| StructureLedgerError::InvalidPlan)?;
    if positions.is_empty() || positions.len() > MAX_STRUCTURE_PLAN_CHUNKS {
        return Err(StructureLedgerError::InvalidPlan);
    }
    Ok(positions)
}

fn valid_region(region_x: i64, region_z: i64) -> bool {
    region_x.unsigned_abs() <= MAX_STRUCTURE_REGION_COORDINATE as u64
        && region_z.unsigned_abs() <= MAX_STRUCTURE_REGION_COORDINATE as u64
}

fn ensure_matching_plan(
    record: &StructureRegionRecord,
    plan: &StructurePlacement,
) -> Result<(), StructureLedgerError> {
    if record.plan_fingerprint == plan_fingerprint(plan) {
        Ok(())
    } else {
        Err(StructureLedgerError::PlanMismatch)
    }
}

fn plan_fingerprint(plan: &StructurePlacement) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in plan
        .structure_key
        .as_str()
        .bytes()
        .chain(plan.origin_x.to_le_bytes())
        .chain(plan.origin_z.to_le_bytes())
        .chain(plan.ground_y.to_le_bytes())
        .chain(plan.width.to_le_bytes())
        .chain(plan.depth.to_le_bytes())
        .chain([plan.rotation_quarters])
        .chain(plan.region_x.to_le_bytes())
        .chain(plan.region_z.to_le_bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn checksum64(bytes: &[u8]) -> u64 {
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

fn read_i64(bytes: &[u8], offset: usize) -> i64 {
    i64::from_le_bytes(
        bytes[offset..offset + 8]
            .try_into()
            .expect("bounded header"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_content_registry::ContentKey;

    fn sample_plan() -> StructurePlacement {
        StructurePlacement {
            structure_key: ContentKey::new("rustoria:forest_shrine".to_owned()).unwrap(),
            origin_x: -19,
            origin_z: -19,
            ground_y: 64,
            width: 16,
            depth: 18,
            rotation_quarters: 3,
            region_x: -1,
            region_z: -1,
        }
    }

    #[test]
    fn structure_region_ledger_tracks_chunks_and_round_trips() {
        let plan = sample_plan();
        let mut ledger = StructureGenerationLedger::new();
        ledger.reserve_region(&plan).unwrap();
        let positions = structure_plan_chunk_positions(&plan).unwrap();
        assert_eq!(positions.len(), 4);
        assert!(!ledger.region_complete(&plan).unwrap());
        for position in positions.iter().take(2) {
            assert!(!ledger.chunk_is_stamped(&plan, *position).unwrap());
            ledger.mark_chunk_stamped(&plan, *position).unwrap();
            assert!(ledger.chunk_is_stamped(&plan, *position).unwrap());
        }
        assert_eq!(ledger.pending_chunks(&plan, 8).unwrap(), positions[2..]);
        let encoded = ledger.encode_save().unwrap();
        let restored = StructureGenerationLedger::decode_save(&encoded).unwrap();
        assert_eq!(restored, ledger);
        assert!(!restored.region_complete(&plan).unwrap());
    }

    #[test]
    fn structure_region_ledger_rejects_plan_drift_and_bad_checksums() {
        let plan = sample_plan();
        let mut ledger = StructureGenerationLedger::new();
        ledger.reserve_region(&plan).unwrap();
        let mut changed = plan.clone();
        changed.origin_x += 1;
        assert_eq!(
            ledger.reserve_region(&changed),
            Err(StructureLedgerError::PlanMismatch)
        );
        let mut encoded = ledger.encode_save().unwrap();
        encoded[HEADER_BYTES] ^= 1;
        assert_eq!(
            StructureGenerationLedger::decode_save(&encoded),
            Err(StructureLedgerError::ChecksumMismatch)
        );
    }

    #[test]
    fn structure_region_ledger_rejects_out_of_plan_chunks_and_caps_regions() {
        let plan = sample_plan();
        let mut ledger = StructureGenerationLedger::new();
        assert_eq!(
            ledger.mark_chunk_stamped(&plan, ChunkPosition { x: 20, z: 20 }),
            Err(StructureLedgerError::ChunkNotInPlan)
        );
        for index in 0..MAX_PERSISTED_STRUCTURE_REGIONS {
            let mut next = plan.clone();
            next.region_x = index as i64;
            next.region_z = 0;
            next.origin_x = index as i64 * 128 + 4;
            next.origin_z = 4;
            ledger.reserve_region(&next).unwrap();
        }
        let mut overflow = plan;
        overflow.region_x = 100;
        overflow.origin_x = 100 * 128 + 4;
        assert_eq!(
            ledger.reserve_region(&overflow),
            Err(StructureLedgerError::CapacityReached)
        );
    }
}
