//! Allocation-free GLES draw-list construction.
//!
//! Android supplies opaque GLES buffer names and the camera matrix. Rust owns
//! visibility decisions, candidate validation, and the ordered draw command list.

use crate::frustum::Frustum;
use crate::gpu_memory::MAX_GPU_RESIDENT_CHUNKS;

pub const GLES_DRAW_RECORD_BYTES: usize = 16;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DrawListStats {
    pub visible: usize,
    pub culled: usize,
}

/// Builds compact draw commands from [chunk_x, chunk_z, GL buffer, vertex_count]
/// native-endian i32 records. Output records retain the same layout and contain
/// only visible, valid candidates. No allocation is performed.
pub fn build_gles_draw_commands(
    matrix: &[f32; 16],
    candidates: &[u8],
    output: &mut [u8],
    count: usize,
) -> Option<DrawListStats> {
    if count > MAX_GPU_RESIDENT_CHUNKS {
        return None;
    }
    let required = count.checked_mul(GLES_DRAW_RECORD_BYTES)?;
    if candidates.len() < required || output.len() < required {
        return None;
    }
    let frustum = Frustum::from_column_major(matrix)?;
    let mut stats = DrawListStats::default();

    for candidate in candidates[..required].chunks_exact(GLES_DRAW_RECORD_BYTES) {
        let chunk_x = i32::from_ne_bytes(candidate[0..4].try_into().ok()?);
        let chunk_z = i32::from_ne_bytes(candidate[4..8].try_into().ok()?);
        let buffer = i32::from_ne_bytes(candidate[8..12].try_into().ok()?);
        let vertex_count = i32::from_ne_bytes(candidate[12..16].try_into().ok()?);

        let valid = buffer > 0 && vertex_count > 0;
        let visible = valid
            && frustum.is_sphere_visible(
                (chunk_x as f32 + 0.5) * 0.28,
                0.025,
                (chunk_z as f32 + 0.5) * 0.28,
                0.72,
            );
        if visible {
            let start = stats.visible * GLES_DRAW_RECORD_BYTES;
            output[start..start + GLES_DRAW_RECORD_BYTES].copy_from_slice(candidate);
            stats.visible += 1;
        } else {
            stats.culled += 1;
        }
    }

    Some(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> [f32; 16] {
        [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]
    }

    fn candidate(x: i32, z: i32, buffer: i32, vertices: i32, output: &mut Vec<u8>) {
        for value in [x, z, buffer, vertices] {
            output.extend_from_slice(&value.to_ne_bytes());
        }
    }

    #[test]
    fn draw_list_contains_only_visible_valid_gles_buffers() {
        let mut input = Vec::new();
        candidate(0, 0, 7, 36, &mut input);
        candidate(10, 0, 8, 24, &mut input);
        candidate(0, 0, 0, 12, &mut input);
        let mut output = [0u8; 48];

        let stats = build_gles_draw_commands(&identity(), &input, &mut output, 3).unwrap();

        assert_eq!(
            stats,
            DrawListStats {
                visible: 1,
                culled: 2
            }
        );
        assert_eq!(&output[..16], &input[..16]);
    }

    #[test]
    fn draw_list_rejects_invalid_matrix_and_undersized_buffers() {
        let mut invalid = identity();
        invalid[0] = f32::NAN;
        let input = [0u8; GLES_DRAW_RECORD_BYTES];
        let mut output = [0u8; GLES_DRAW_RECORD_BYTES];
        assert!(build_gles_draw_commands(&invalid, &input, &mut output, 1).is_none());
        assert!(build_gles_draw_commands(&identity(), &input[..8], &mut output, 1).is_none());
        assert!(build_gles_draw_commands(&identity(), &input, &mut output[..8], 1).is_none());
    }

    #[test]
    fn draw_list_enforces_the_rust_resident_chunk_bound() {
        let count = MAX_GPU_RESIDENT_CHUNKS + 1;
        let input = vec![0u8; count * GLES_DRAW_RECORD_BYTES];
        let mut output = vec![0u8; count * GLES_DRAW_RECORD_BYTES];
        assert!(build_gles_draw_commands(&identity(), &input, &mut output, count).is_none());
    }

    #[test]
    fn draw_list_handles_empty_candidate_sets_without_allocating() {
        let stats = build_gles_draw_commands(&identity(), &[], &mut [], 0).unwrap();
        assert_eq!(stats, DrawListStats::default());
    }
}
