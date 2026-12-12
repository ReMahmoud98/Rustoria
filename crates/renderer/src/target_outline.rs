//! Rust-owned target-block outline geometry for the GLES2 renderer.
//!
//! The Android adapter uploads these packed vertices while holding its current
//! GLES context. Coordinates and color data are generated and validated here.

pub const TARGET_OUTLINE_VERTEX_COUNT: usize = 24;
pub const TARGET_OUTLINE_VERTEX_STRIDE: usize = crate::PACKED_VERTEX_STRIDE;
pub const TARGET_OUTLINE_BYTES: usize = TARGET_OUTLINE_VERTEX_COUNT * TARGET_OUTLINE_VERTEX_STRIDE;
pub const WORLD_HEIGHT: i32 = 256;
pub const TARGET_OUTLINE_COLOR: [u8; 3] = [255, 240, 32];
pub const TARGET_OUTLINE_ATLAS_TILE_SENTINEL: u8 = 255;
pub const TARGET_OUTLINE_LINE_WIDTH: f32 = 2.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TargetOutlineDepthPolicy {
    LessOrEqual,
}

pub const TARGET_OUTLINE_DEPTH_POLICY: TargetOutlineDepthPolicy =
    TargetOutlineDepthPolicy::LessOrEqual;
pub const TARGET_OUTLINE_RESTORE_DEPTH_STATE: bool = true;

const CORNERS: [[u16; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [1, 1, 0],
    [0, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [1, 1, 1],
    [0, 1, 1],
];
const EDGES: [usize; TARGET_OUTLINE_VERTEX_COUNT] = [
    0, 1, 1, 2, 2, 3, 3, 0, 4, 5, 5, 6, 6, 7, 7, 4, 0, 4, 1, 5, 2, 6, 3, 7,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TargetOutline {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub vertices: [u8; TARGET_OUTLINE_BYTES],
}

/// Builds the 24 line vertices for a targeted block in the 16×256×16 world.
/// Returns None when the target Y coordinate is outside the world.
pub fn build_target_outline(block_x: i32, block_y: i32, block_z: i32) -> Option<TargetOutline> {
    if !(0..WORLD_HEIGHT).contains(&block_y) {
        return None;
    }

    let local_x = block_x.rem_euclid(16) as u16;
    let local_z = block_z.rem_euclid(16) as u16;
    let chunk_x = block_x.div_euclid(16);
    let chunk_z = block_z.div_euclid(16);
    let mut vertices = [0_u8; TARGET_OUTLINE_BYTES];

    for (vertex_index, corner_index) in EDGES.into_iter().enumerate() {
        let corner = CORNERS[corner_index];
        let offset = vertex_index * TARGET_OUTLINE_VERTEX_STRIDE;
        let position = [
            local_x + corner[0],
            block_y as u16 + corner[1],
            local_z + corner[2],
        ];
        for (axis, value) in position.into_iter().enumerate() {
            let start = offset + crate::PACKED_POSITION_OFFSET + axis * 2;
            vertices[start..start + 2].copy_from_slice(&value.to_ne_bytes());
        }
        vertices[offset + crate::PACKED_COLOR_OFFSET
            ..offset + crate::PACKED_COLOR_OFFSET + TARGET_OUTLINE_COLOR.len()]
            .copy_from_slice(&TARGET_OUTLINE_COLOR);
        // 255 is the terrain shader's explicit untextured sentinel.
        vertices[offset + crate::PACKED_ATLAS_TILE_OFFSET] = TARGET_OUTLINE_ATLAS_TILE_SENTINEL;
    }

    Some(TargetOutline {
        chunk_x,
        chunk_z,
        vertices,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_u16(bytes: &[u8], offset: usize) -> u16 {
        u16::from_ne_bytes([bytes[offset], bytes[offset + 1]])
    }

    fn assert_restore_depth_policy(enabled: bool) {
        assert!(enabled);
    }

    #[test]
    fn outline_has_expected_packed_vertex_count_and_color() {
        let outline = build_target_outline(3, 42, 7).unwrap();
        assert_eq!(outline.vertices.len(), TARGET_OUTLINE_BYTES);
        assert_eq!(TARGET_OUTLINE_BYTES, 240);
        assert_eq!(
            [
                read_u16(&outline.vertices, 0),
                read_u16(&outline.vertices, 2),
                read_u16(&outline.vertices, 4)
            ],
            [3, 42, 7]
        );
        assert_eq!(&outline.vertices[6..9], &TARGET_OUTLINE_COLOR);
        assert_eq!(
            outline.vertices[crate::PACKED_ATLAS_TILE_OFFSET],
            TARGET_OUTLINE_ATLAS_TILE_SENTINEL
        );
    }

    #[test]
    fn every_outline_vertex_uses_the_same_color_and_untextured_sentinel() {
        let outline = build_target_outline(-17, 90, 34).unwrap();
        for vertex in outline.vertices.chunks_exact(TARGET_OUTLINE_VERTEX_STRIDE) {
            assert_eq!(
                &vertex[crate::PACKED_COLOR_OFFSET
                    ..crate::PACKED_COLOR_OFFSET + TARGET_OUTLINE_COLOR.len()],
                &TARGET_OUTLINE_COLOR
            );
            assert_eq!(
                vertex[crate::PACKED_ATLAS_TILE_OFFSET],
                TARGET_OUTLINE_ATLAS_TILE_SENTINEL
            );
        }
    }

    #[test]
    fn outline_emits_all_twelve_edges_at_the_target_block_boundaries() {
        let outline = build_target_outline(-17, 90, 34).unwrap();
        let base = [
            (-17_i32).rem_euclid(16) as u16,
            90_u16,
            34_i32.rem_euclid(16) as u16,
        ];

        for (edge_index, edge) in EDGES.chunks_exact(2).enumerate() {
            for (endpoint_index, corner_index) in edge.iter().copied().enumerate() {
                let vertex_index = edge_index * 2 + endpoint_index;
                let offset = vertex_index * TARGET_OUTLINE_VERTEX_STRIDE;
                let corner = CORNERS[corner_index];
                let actual = [
                    read_u16(&outline.vertices, offset + crate::PACKED_POSITION_OFFSET),
                    read_u16(
                        &outline.vertices,
                        offset + crate::PACKED_POSITION_OFFSET + 2,
                    ),
                    read_u16(
                        &outline.vertices,
                        offset + crate::PACKED_POSITION_OFFSET + 4,
                    ),
                ];
                let expected = [
                    base[0] + corner[0],
                    base[1] + corner[1],
                    base[2] + corner[2],
                ];
                assert_eq!(
                    actual, expected,
                    "edge {edge_index}, endpoint {endpoint_index}"
                );
            }
        }
    }

    #[test]
    fn outline_uses_euclidean_chunk_coordinates_for_negative_world_positions() {
        let outline = build_target_outline(-1, 0, -17).unwrap();
        assert_eq!((outline.chunk_x, outline.chunk_z), (-1, -2));
        assert_eq!(
            (
                read_u16(&outline.vertices, 0),
                read_u16(&outline.vertices, 4)
            ),
            (15, 15)
        );
    }

    #[test]
    fn outline_preserves_the_world_top_boundary_in_u16_coordinates() {
        let outline = build_target_outline(15, 255, 15).unwrap();
        assert_eq!(read_u16(&outline.vertices, 2), 255);
        assert_eq!(read_u16(&outline.vertices, 32), 256);
    }

    #[test]
    fn outline_render_policy_is_bounded_and_uses_the_untextured_sentinel() {
        assert!(TARGET_OUTLINE_LINE_WIDTH.is_finite());
        assert!((0.5..=8.0).contains(&TARGET_OUTLINE_LINE_WIDTH));
        assert_eq!(TARGET_OUTLINE_ATLAS_TILE_SENTINEL, u8::MAX);
        assert_eq!(
            TARGET_OUTLINE_DEPTH_POLICY,
            TargetOutlineDepthPolicy::LessOrEqual
        );
        assert_restore_depth_policy(TARGET_OUTLINE_RESTORE_DEPTH_STATE);
    }

    #[test]
    fn outline_rejects_targets_outside_the_world_height() {
        assert!(build_target_outline(0, -1, 0).is_none());
        assert!(build_target_outline(0, WORLD_HEIGHT, 0).is_none());
    }
}
