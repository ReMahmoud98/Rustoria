//! Deterministic camera and projection transforms for the GLES renderer.

const HORIZONTAL_WORLD_SCALE: f32 = 0.28 / 16.0;
const VERTICAL_WORLD_SCALE: f32 = 0.0175;
const FIELD_OF_VIEW_DEGREES: f32 = 52.0;
const NEAR_PLANE: f32 = 0.1;
const FAR_PLANE: f32 = 30.0;

/// Builds a column-major GLES view-projection matrix from Rust gameplay pose data.
pub fn view_projection_matrix(pose: &[f32; 5], width: u32, height: u32) -> Option<[f32; 16]> {
    if width == 0 || height == 0 || !pose.iter().all(|value| value.is_finite()) {
        return None;
    }

    let yaw = pose[3];
    let pitch = pose[4];
    let sin_yaw = yaw.sin();
    let cos_yaw = yaw.cos();
    let sin_pitch = pitch.sin();
    let cos_pitch = pitch.cos();

    let eye = [
        pose[0] * HORIZONTAL_WORLD_SCALE,
        pose[1] * VERTICAL_WORLD_SCALE - 1.12 + 1.62 * VERTICAL_WORLD_SCALE,
        pose[2] * HORIZONTAL_WORLD_SCALE,
    ];
    let target = [
        eye[0] - sin_yaw * cos_pitch * HORIZONTAL_WORLD_SCALE,
        eye[1] - sin_pitch * VERTICAL_WORLD_SCALE,
        eye[2] + cos_yaw * cos_pitch * HORIZONTAL_WORLD_SCALE,
    ];
    if !eye
        .iter()
        .chain(target.iter())
        .all(|value| value.is_finite())
    {
        return None;
    }

    let view = look_at(eye, target, [0.0, 1.0, 0.0])?;
    let aspect = width as f32 / height as f32;
    let projection = perspective(FIELD_OF_VIEW_DEGREES, aspect, NEAR_PLANE, FAR_PLANE)?;
    let result = multiply4(&projection, &view);
    result
        .iter()
        .all(|value| value.is_finite())
        .then_some(result)
}

fn perspective(field_of_view_degrees: f32, aspect: f32, near: f32, far: f32) -> Option<[f32; 16]> {
    if !aspect.is_finite() || aspect <= 0.0 || near <= 0.0 || far <= near {
        return None;
    }
    let focal = 1.0 / (field_of_view_degrees.to_radians() * 0.5).tan();
    let range_inverse = 1.0 / (near - far);
    let mut matrix = [0.0; 16];
    matrix[0] = focal / aspect;
    matrix[5] = focal;
    matrix[10] = (far + near) * range_inverse;
    matrix[11] = -1.0;
    matrix[14] = 2.0 * far * near * range_inverse;
    matrix
        .iter()
        .all(|value| value.is_finite())
        .then_some(matrix)
}

fn look_at(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> Option<[f32; 16]> {
    let forward = normalize(subtract(target, eye))?;
    let side = normalize(cross(forward, up))?;
    let corrected_up = cross(side, forward);

    let mut matrix = [0.0; 16];
    matrix[0] = side[0];
    matrix[1] = corrected_up[0];
    matrix[2] = -forward[0];
    matrix[4] = side[1];
    matrix[5] = corrected_up[1];
    matrix[6] = -forward[1];
    matrix[8] = side[2];
    matrix[9] = corrected_up[2];
    matrix[10] = -forward[2];
    matrix[12] = -dot(side, eye);
    matrix[13] = -dot(corrected_up, eye);
    matrix[14] = dot(forward, eye);
    matrix[15] = 1.0;
    matrix
        .iter()
        .all(|value| value.is_finite())
        .then_some(matrix)
}

fn multiply4(left: &[f32; 16], right: &[f32; 16]) -> [f32; 16] {
    let mut result = [0.0; 16];
    for column in 0..4 {
        for row in 0..4 {
            result[column * 4 + row] = left[row] * right[column * 4]
                + left[4 + row] * right[column * 4 + 1]
                + left[8 + row] * right[column * 4 + 2]
                + left[12 + row] * right[column * 4 + 3];
        }
    }
    result
}

fn subtract(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [left[0] - right[0], left[1] - right[1], left[2] - right[2]]
}

fn cross(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

fn dot(left: [f32; 3], right: [f32; 3]) -> f32 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

fn normalize(vector: [f32; 3]) -> Option<[f32; 3]> {
    let length = dot(vector, vector).sqrt();
    if !length.is_finite() || length <= 0.000_001 {
        return None;
    }
    let inverse = 1.0 / length;
    Some([
        vector[0] * inverse,
        vector[1] * inverse,
        vector[2] * inverse,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_finite_column_major_matrix_for_default_pose() {
        let matrix = view_projection_matrix(&[0.0; 5], 720, 600).unwrap();
        assert!(matrix.iter().all(|value| value.is_finite()));
        assert!(matrix[0].abs() > 0.0);
        assert!(matrix[5] > 0.0);
        assert_eq!(matrix[11].abs(), 1.0);
    }

    #[test]
    fn yaw_and_pitch_change_the_view_transform() {
        let neutral = view_projection_matrix(&[0.0; 5], 720, 600).unwrap();
        let rotated = view_projection_matrix(&[0.0, 0.0, 0.0, 0.7, -0.25], 720, 600).unwrap();
        assert_ne!(neutral, rotated);
    }

    #[test]
    fn viewport_aspect_ratio_changes_horizontal_projection() {
        let landscape = view_projection_matrix(&[0.0; 5], 720, 600).unwrap();
        let portrait = view_projection_matrix(&[0.0; 5], 600, 720).unwrap();
        assert_ne!(landscape[0], portrait[0]);
        assert_eq!(landscape[5], portrait[5]);
    }

    #[test]
    fn rejects_invalid_viewport_and_non_finite_pose() {
        assert!(view_projection_matrix(&[0.0; 5], 0, 600).is_none());
        assert!(view_projection_matrix(&[0.0; 5], 720, 0).is_none());
        assert!(view_projection_matrix(&[f32::NAN, 0.0, 0.0, 0.0, 0.0], 720, 600).is_none());
    }

    #[test]
    fn rejects_pose_values_that_overflow_camera_coordinates() {
        assert!(view_projection_matrix(
            &[f32::MAX, f32::MAX, f32::MAX, 0.0, 0.0],
            720,
            600
        )
        .is_none());
    }
}
