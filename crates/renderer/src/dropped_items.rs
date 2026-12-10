//! Bounded CPU geometry for authoritative world dropped-item stacks.
//!
//! Input records are the 36-byte little-endian stream emitted by the engine.
//! Output is a single packed GLES vertex stream plus per-chunk draw ranges.

use std::collections::BTreeMap;

use crate::{Frustum, PACKED_VERTEX_STRIDE};

pub const DROPPED_ITEM_RECORD_BYTES: usize = 36;
pub const MAX_DROPPED_ITEM_RECORDS: usize = 48;
pub const DROPPED_ITEM_VERTICES_PER_STACK: usize = 36;
pub const MAX_DROPPED_ITEM_VERTICES: usize =
    MAX_DROPPED_ITEM_RECORDS * DROPPED_ITEM_VERTICES_PER_STACK;
pub const MAX_DROPPED_ITEM_VERTEX_BYTES: usize = MAX_DROPPED_ITEM_VERTICES * PACKED_VERTEX_STRIDE;
pub const DROPPED_ITEM_HALF_EXTENT: f32 = 0.12;
pub const DROPPED_ITEM_UV_COMPONENTS: usize = 2;
pub const DROPPED_ITEM_UV_OFFSET: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DroppedItemRenderInstance {
    pub id: u64,
    pub presentation_index: u16,
    pub count: u16,
    pub position: [f32; 3],
    pub age_ticks: u32,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DroppedItemDrawRange {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub first_vertex: u16,
    pub vertex_count: u16,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DroppedItemBuildStats {
    pub accepted: usize,
    pub culled: usize,
    pub invalid: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DroppedItemRenderBatch {
    pub vertices: Vec<u8>,
    pub ranges: Vec<DroppedItemDrawRange>,
    pub stats: DroppedItemBuildStats,
}

impl DroppedItemRenderBatch {
    pub fn vertex_count(&self) -> usize {
        self.vertices.len() / PACKED_VERTEX_STRIDE
    }

    pub fn allocated_bytes(&self) -> usize {
        self.vertices.capacity()
            + self.ranges.capacity() * std::mem::size_of::<DroppedItemDrawRange>()
    }
}

/// Decodes the engine's bounded, little-endian 36-byte records.
pub fn decode_dropped_item_records(bytes: &[u8]) -> Option<Vec<DroppedItemRenderInstance>> {
    if bytes.len() % DROPPED_ITEM_RECORD_BYTES != 0
        || bytes.len() > MAX_DROPPED_ITEM_RECORDS * DROPPED_ITEM_RECORD_BYTES
    {
        return None;
    }

    let mut instances = Vec::with_capacity(bytes.len() / DROPPED_ITEM_RECORD_BYTES);
    for record in bytes.chunks_exact(DROPPED_ITEM_RECORD_BYTES) {
        let id = u64::from_le_bytes(record[0..8].try_into().ok()?);
        let presentation_index = u16::from_le_bytes(record[8..10].try_into().ok()?);
        let count = u16::from_le_bytes(record[10..12].try_into().ok()?);
        let mut position = [0.0; 3];
        for (axis, value) in position.iter_mut().enumerate() {
            let offset = 12 + axis * 4;
            *value = f32::from_le_bytes(record[offset..offset + 4].try_into().ok()?);
        }
        let age_ticks = u32::from_le_bytes(record[24..28].try_into().ok()?);
        let yaw = f32::from_le_bytes(record[28..32].try_into().ok()?);
        let pitch = f32::from_le_bytes(record[32..36].try_into().ok()?);
        if id == 0
            || count == 0
            || count > 64
            || position.iter().any(|value| !value.is_finite())
            || position[1] < 0.0
            || position[1] >= 256.0
            || !yaw.is_finite()
            || !pitch.is_finite()
            || yaw.abs() > std::f32::consts::PI
            || pitch.abs() > std::f32::consts::FRAC_PI_2
        {
            return None;
        }
        instances.push(DroppedItemRenderInstance {
            id,
            presentation_index,
            count,
            position,
            age_ticks,
            yaw,
            pitch,
        });
    }
    Some(instances)
}

/// Builds visible item cubes grouped by terrain chunk for the shared MVP path.
/// The caller owns GPU upload and must reserve the resulting byte length first.
pub fn build_dropped_item_render_batch(
    instances: &[DroppedItemRenderInstance],
    matrix: &[f32; 16],
) -> Option<DroppedItemRenderBatch> {
    const FULL_TILE: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let fallback_regions = [Some(FULL_TILE); 24];
    build_dropped_item_render_batch_with_uvs(instances, matrix, &fallback_regions)
}

/// Builds bounded geometry with UV corners indexed by the frozen one-based item presentation index.
pub fn build_dropped_item_render_batch_with_uvs(
    instances: &[DroppedItemRenderInstance],
    matrix: &[f32; 16],
    atlas_uvs: &[Option<[[f32; 2]; 4]>],
) -> Option<DroppedItemRenderBatch> {
    if instances.len() > MAX_DROPPED_ITEM_RECORDS || matrix.iter().any(|value| !value.is_finite()) {
        return None;
    }

    let frustum = Frustum::from_column_major(matrix)?;
    let mut grouped: BTreeMap<(i32, i32), Vec<[u16; 3]>> = BTreeMap::new();
    let mut uvs: BTreeMap<(i32, i32), Vec<[u16; 2]>> = BTreeMap::new();
    let mut stats = DroppedItemBuildStats::default();

    for item in instances {
        if item.id == 0
            || item.count == 0
            || item.count > 64
            || item.position.iter().any(|value| !value.is_finite())
            || item.position[1] < 0.0
            || item.position[1] >= 256.0
            || !item.yaw.is_finite()
            || !item.pitch.is_finite()
            || item.yaw.abs() > std::f32::consts::PI
            || item.pitch.abs() > std::f32::consts::FRAC_PI_2
        {
            stats.invalid += 1;
            continue;
        }

        let Some(item_uvs) = atlas_uvs
            .get(usize::from(item.presentation_index))
            .and_then(|uvs| *uvs)
        else {
            stats.invalid += 1;
            continue;
        };
        if item_uvs
            .iter()
            .flatten()
            .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
        {
            stats.invalid += 1;
            continue;
        }

        let [x, y, z] = item.position;
        let center = [x / 16.0 * 0.28, y * 0.0175 - 1.12, z / 16.0 * 0.28];
        if !frustum.is_sphere_visible(
            center[0],
            center[1],
            center[2],
            DROPPED_ITEM_HALF_EXTENT * 0.0175 + 0.004,
        ) {
            stats.culled += 1;
            continue;
        }

        let chunk_x = (x / 16.0).floor() as i32;
        let chunk_z = (z / 16.0).floor() as i32;
        let key = (chunk_x, chunk_z);
        let local_x = (x - chunk_x as f32 * 16.0) * 256.0;
        let local_z = (z - chunk_z as f32 * 16.0) * 256.0;
        let y_fixed = y * 256.0;
        let half = (DROPPED_ITEM_HALF_EXTENT + f32::from(item.count.min(64)) * 0.0005) * 256.0;
        let phase = (item.age_ticks as f32 * 0.075).rem_euclid(std::f32::consts::TAU);
        let (sin_phase, cos_phase) = phase.sin_cos();
        let bob = (phase * 0.5).sin() * 18.0;
        let center_y = y_fixed + bob;
        let (sin_yaw, cos_yaw) = item.yaw.sin_cos();
        let (sin_pitch, cos_pitch) = item.pitch.sin_cos();
        let vertices = grouped.entry(key).or_default();
        let item_uv_values = uvs.entry(key).or_default();

        for (face_index, face) in CUBE_FACES.iter().enumerate() {
            for corner in face {
                let offset_x = if corner[0] == 0 { -half } else { half };
                let offset_y = if corner[1] == 0 { -half } else { half };
                let offset_z = if corner[2] == 0 { -half } else { half };
                // Preserve the idle spin, then orient from authoritative projectile velocity.
                let spin_x = offset_x * cos_phase - offset_z * sin_phase;
                let spin_z = offset_x * sin_phase + offset_z * cos_phase;
                let pitched_y = offset_y * cos_pitch - spin_z * sin_pitch;
                let pitched_z = offset_y * sin_pitch + spin_z * cos_pitch;
                let rotated_x = spin_x * cos_yaw + pitched_z * sin_yaw;
                let rotated_z = -spin_x * sin_yaw + pitched_z * cos_yaw;
                vertices.push([
                    (local_x + rotated_x).clamp(0.0, 4095.0) as u16,
                    (center_y + pitched_y).clamp(0.0, 65535.0) as u16,
                    (local_z + rotated_z).clamp(0.0, 4095.0) as u16,
                ]);
                let uv_corner = face_uv_corner(face_index, *corner);
                let uv = item_uvs[uv_corner];
                item_uv_values.push([
                    (uv[0].clamp(0.0, 1.0) * 65535.0).round() as u16,
                    (uv[1].clamp(0.0, 1.0) * 65535.0).round() as u16,
                ]);
            }
        }
        stats.accepted += 1;
    }

    let mut batch = DroppedItemRenderBatch {
        vertices: Vec::with_capacity(
            stats.accepted * DROPPED_ITEM_VERTICES_PER_STACK * PACKED_VERTEX_STRIDE,
        ),
        ranges: Vec::with_capacity(grouped.len()),
        stats,
    };

    for (key, positions) in grouped {
        let first_vertex = batch.vertex_count();
        let item_uv_values = uvs.remove(&key)?;
        for (position, uv) in positions.into_iter().zip(item_uv_values) {
            for coordinate in position {
                batch.vertices.extend_from_slice(&coordinate.to_ne_bytes());
            }
            for coordinate in uv {
                batch.vertices.extend_from_slice(&coordinate.to_ne_bytes());
            }
        }

        let count = batch.vertex_count().checked_sub(first_vertex)?;
        batch.ranges.push(DroppedItemDrawRange {
            chunk_x: key.0,
            chunk_z: key.1,
            first_vertex: u16::try_from(first_vertex).ok()?,
            vertex_count: u16::try_from(count).ok()?,
        });
    }

    if batch.vertices.len() > MAX_DROPPED_ITEM_VERTEX_BYTES {
        return None;
    }
    Some(batch)
}

/// Maps each cube vertex to the correct 2D orientation for its face.
fn face_uv_corner(face_index: usize, corner: [u8; 3]) -> usize {
    let (horizontal, vertical) = match face_index {
        0 => (corner[0], corner[1]),     // front: X/Y
        1 => (1 - corner[0], corner[1]), // back: mirrored X/Y
        2 => (corner[2], corner[1]),     // left: Z/Y
        3 => (1 - corner[2], corner[1]), // right: mirrored Z/Y
        4 => (corner[0], 1 - corner[2]), // top: X/Z
        5 => (corner[0], corner[2]),     // bottom: X/Z
        _ => return 0,
    };
    match (horizontal, vertical) {
        (0, 0) => 3,
        (1, 0) => 2,
        (1, 1) => 1,
        (0, 1) => 0,
        _ => 0,
    }
}

const CUBE_FACES: [[[u8; 3]; 6]; 6] = [
    [
        [0, 0, 1],
        [1, 0, 1],
        [1, 1, 1],
        [0, 0, 1],
        [1, 1, 1],
        [0, 1, 1],
    ],
    [
        [1, 0, 0],
        [0, 0, 0],
        [0, 1, 0],
        [1, 0, 0],
        [0, 1, 0],
        [1, 1, 0],
    ],
    [
        [0, 0, 0],
        [0, 0, 1],
        [0, 1, 1],
        [0, 0, 0],
        [0, 1, 1],
        [0, 1, 0],
    ],
    [
        [1, 0, 1],
        [1, 0, 0],
        [1, 1, 0],
        [1, 0, 1],
        [1, 1, 0],
        [1, 1, 1],
    ],
    [
        [0, 1, 1],
        [1, 1, 1],
        [1, 1, 0],
        [0, 1, 1],
        [1, 1, 0],
        [0, 1, 0],
    ],
    [
        [0, 0, 0],
        [1, 0, 0],
        [1, 0, 1],
        [0, 0, 0],
        [1, 0, 1],
        [0, 0, 1],
    ],
];

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> [f32; 16] {
        [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]
    }

    fn record(id: u64, index: u16, count: u16, position: [f32; 3], age_ticks: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&id.to_le_bytes());
        bytes.extend_from_slice(&index.to_le_bytes());
        bytes.extend_from_slice(&count.to_le_bytes());
        for value in position {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&age_ticks.to_le_bytes());
        bytes.extend_from_slice(&0.0_f32.to_le_bytes());
        bytes.extend_from_slice(&0.0_f32.to_le_bytes());
        bytes
    }

    #[test]
    fn decoder_validates_record_size_identity_stack_and_height() {
        let bytes = record(7, 3, 4, [2.5, 8.0, 1.25], 120);
        let decoded = decode_dropped_item_records(&bytes).unwrap();
        assert_eq!(decoded[0].id, 7);
        assert_eq!(decoded[0].presentation_index, 3);
        assert_eq!(decoded[0].count, 4);
        assert_eq!(decoded[0].position, [2.5, 8.0, 1.25]);
        assert_eq!(decoded[0].age_ticks, 120);
        assert_eq!(decoded[0].yaw, 0.0);
        assert_eq!(decoded[0].pitch, 0.0);
        assert!(decode_dropped_item_records(&bytes[..23]).is_none());
        assert!(decode_dropped_item_records(&record(0, 0, 1, [0.0; 3], 0)).is_none());
        assert!(decode_dropped_item_records(&record(1, 0, 65, [0.0; 3], 0)).is_none());
    }

    #[test]
    fn builder_emits_packed_cubes_grouped_by_chunk() {
        let mut bytes = record(1, 2, 1, [2.5, 8.0, 1.25], 0);
        bytes.extend_from_slice(&record(2, 3, 8, [18.0, 10.0, 1.0], 0));
        let decoded = decode_dropped_item_records(&bytes).unwrap();
        let batch = build_dropped_item_render_batch(&decoded, &identity()).unwrap();
        assert_eq!(batch.stats.accepted, 2);
        assert_eq!(batch.stats.culled, 0);
        assert_eq!(batch.vertex_count(), 72);
        assert_eq!(batch.vertices.len(), 72 * PACKED_VERTEX_STRIDE);
        assert_eq!(batch.ranges.len(), 2);
        assert_eq!(batch.ranges[0].chunk_x, 0);
        assert_eq!(batch.ranges[1].chunk_x, 1);
        assert_eq!(batch.ranges[0].vertex_count, 36);
    }

    #[test]
    fn dropped_item_geometry_animates_from_authoritative_age_without_extra_vertices() {
        let base = DroppedItemRenderInstance {
            id: 1,
            presentation_index: 2,
            count: 1,
            position: [2.5, 8.0, 1.25],
            age_ticks: 0,
            yaw: 0.0,
            pitch: 0.0,
        };
        let later = DroppedItemRenderInstance {
            age_ticks: 45,
            ..base
        };
        let first = build_dropped_item_render_batch(&[base], &identity()).unwrap();
        let second = build_dropped_item_render_batch(&[later], &identity()).unwrap();
        assert_eq!(first.vertex_count(), second.vertex_count());
        assert_eq!(first.vertices.len(), second.vertices.len());
        assert_ne!(first.vertices, second.vertices);
    }

    #[test]
    fn projectile_geometry_follows_velocity_yaw_and_pitch() {
        let base = DroppedItemRenderInstance {
            id: 1,
            presentation_index: 2,
            count: 1,
            position: [2.5, 8.0, 1.25],
            age_ticks: 0,
            yaw: 0.0,
            pitch: 0.0,
        };
        let aligned = build_dropped_item_render_batch(&[base], &identity()).unwrap();
        let oriented = build_dropped_item_render_batch(
            &[DroppedItemRenderInstance {
                yaw: std::f32::consts::FRAC_PI_2,
                pitch: std::f32::consts::FRAC_PI_4,
                ..base
            }],
            &identity(),
        )
        .unwrap();
        assert_eq!(aligned.vertex_count(), oriented.vertex_count());
        assert_ne!(aligned.vertices, oriented.vertices);
    }

    #[test]
    fn atlas_uvs_are_packed_into_the_existing_ten_byte_vertex_stride() {
        const UVS: [[f32; 2]; 4] = [[0.125, 0.25], [0.25, 0.25], [0.25, 0.5], [0.125, 0.5]];
        let regions = [None, Some(UVS)];
        let item = DroppedItemRenderInstance {
            id: 1,
            presentation_index: 1,
            count: 1,
            position: [2.5, 8.0, 1.25],
            age_ticks: 0,
            yaw: 0.0,
            pitch: 0.0,
        };
        let batch =
            build_dropped_item_render_batch_with_uvs(&[item], &identity(), &regions).unwrap();
        assert_eq!(
            batch.vertices.len(),
            DROPPED_ITEM_VERTICES_PER_STACK * PACKED_VERTEX_STRIDE
        );
        let first_uv = &batch.vertices[DROPPED_ITEM_UV_OFFSET..DROPPED_ITEM_UV_OFFSET + 4];
        assert_eq!(
            u16::from_ne_bytes(first_uv[0..2].try_into().unwrap()),
            (0.125_f32 * 65535.0).round() as u16
        );
        assert_eq!(
            u16::from_ne_bytes(first_uv[2..4].try_into().unwrap()),
            (0.5_f32 * 65535.0).round() as u16
        );
    }

    #[test]
    fn each_cube_face_maps_its_own_two_axes_to_the_complete_tile() {
        let corners = [
            [0, 0, 1],
            [1, 0, 1],
            [1, 1, 1],
            [0, 1, 1],
            [1, 0, 0],
            [0, 0, 0],
            [0, 1, 0],
            [1, 1, 0],
            [0, 0, 0],
            [0, 0, 1],
            [0, 1, 1],
            [0, 1, 0],
            [1, 0, 1],
            [1, 0, 0],
            [1, 1, 0],
            [1, 1, 1],
            [0, 1, 1],
            [1, 1, 1],
            [1, 1, 0],
            [0, 1, 0],
            [0, 0, 0],
            [1, 0, 0],
            [1, 0, 1],
            [0, 0, 1],
        ];
        for face in 0..6 {
            let mapped: Vec<_> = corners[face * 4..face * 4 + 4]
                .iter()
                .map(|corner| face_uv_corner(face, *corner))
                .collect();
            assert_eq!(mapped, vec![3, 2, 1, 0], "face {face} UV orientation");
        }
    }

    #[test]
    fn builder_skips_items_without_registered_atlas_regions() {
        let item = DroppedItemRenderInstance {
            id: 1,
            presentation_index: 24,
            count: 1,
            position: [2.5, 8.0, 1.25],
            age_ticks: 0,
            yaw: 0.0,
            pitch: 0.0,
        };
        let batch = build_dropped_item_render_batch_with_uvs(&[item], &identity(), &[]).unwrap();
        assert_eq!(batch.stats.invalid, 1);
        assert!(batch.vertices.is_empty());
    }

    #[test]
    fn builder_culls_outside_items_and_rejects_oversized_input() {
        let items = [DroppedItemRenderInstance {
            id: 1,
            presentation_index: 0,
            count: 1,
            position: [200.0, 20.0, 200.0],
            age_ticks: 0,
            yaw: 0.0,
            pitch: 0.0,
        }];
        let batch = build_dropped_item_render_batch(&items, &identity()).unwrap();
        assert_eq!(batch.stats.culled, 1);
        assert!(batch.vertices.is_empty());
        assert!(build_dropped_item_render_batch(
            &vec![items[0]; MAX_DROPPED_ITEM_RECORDS + 1],
            &identity()
        )
        .is_none());
    }
}
