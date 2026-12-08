//! Allocation-free sphere/frustum visibility tests for the GLES renderer.

/// Six normalized clip planes extracted from a column-major MVP matrix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frustum {
    planes: [[f32; 4]; 6],
}

impl Frustum {
    /// Builds a frustum from the same column-major matrix layout used by GLES.
    /// Returns None for matrices containing NaN or infinity.
    pub fn from_column_major(matrix: &[f32; 16]) -> Option<Self> {
        if !matrix.iter().all(|value| value.is_finite()) {
            return None;
        }

        let raw_planes = [
            [
                matrix[3] + matrix[0],
                matrix[7] + matrix[4],
                matrix[11] + matrix[8],
                matrix[15] + matrix[12],
            ],
            [
                matrix[3] - matrix[0],
                matrix[7] - matrix[4],
                matrix[11] - matrix[8],
                matrix[15] - matrix[12],
            ],
            [
                matrix[3] + matrix[1],
                matrix[7] + matrix[5],
                matrix[11] + matrix[9],
                matrix[15] + matrix[13],
            ],
            [
                matrix[3] - matrix[1],
                matrix[7] - matrix[5],
                matrix[11] - matrix[9],
                matrix[15] - matrix[13],
            ],
            [
                matrix[3] + matrix[2],
                matrix[7] + matrix[6],
                matrix[11] + matrix[10],
                matrix[15] + matrix[14],
            ],
            [
                matrix[3] - matrix[2],
                matrix[7] - matrix[6],
                matrix[11] - matrix[10],
                matrix[15] - matrix[14],
            ],
        ];

        let mut planes = [[0.0; 4]; 6];
        for (output, plane) in planes.iter_mut().zip(raw_planes) {
            let length = (plane[0] * plane[0] + plane[1] * plane[1] + plane[2] * plane[2]).sqrt();
            if !length.is_finite() {
                return None;
            }
            if length <= 0.000_001 {
                *output = [0.0, 0.0, 0.0, f32::INFINITY];
            } else {
                let inverse_length = 1.0 / length;
                *output = [
                    plane[0] * inverse_length,
                    plane[1] * inverse_length,
                    plane[2] * inverse_length,
                    plane[3] * inverse_length,
                ];
            }
        }

        Some(Self { planes })
    }

    /// Returns false for invalid sphere data so bad input cannot leak into draw decisions.
    pub fn is_sphere_visible(&self, x: f32, y: f32, z: f32, radius: f32) -> bool {
        if !x.is_finite() || !y.is_finite() || !z.is_finite() || !radius.is_finite() || radius < 0.0
        {
            return false;
        }

        for plane in self.planes {
            let distance = plane[0] * x + plane[1] * y + plane[2] * z + plane[3];
            if distance < -radius {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> [f32; 16] {
        [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]
    }

    #[test]
    fn accepts_spheres_inside_and_intersecting_clip_planes() {
        let frustum = Frustum::from_column_major(&identity()).unwrap();
        assert!(frustum.is_sphere_visible(0.0, 0.0, 0.0, 0.0));
        assert!(frustum.is_sphere_visible(1.4, 0.0, 0.0, 0.5));
        assert!(frustum.is_sphere_visible(-1.4, 0.0, 0.0, 0.5));
    }

    #[test]
    fn rejects_spheres_outside_each_clip_plane() {
        let frustum = Frustum::from_column_major(&identity()).unwrap();
        for center in [
            (2.0, 0.0, 0.0),
            (-2.0, 0.0, 0.0),
            (0.0, 2.0, 0.0),
            (0.0, -2.0, 0.0),
            (0.0, 0.0, 2.0),
            (0.0, 0.0, -2.0),
        ] {
            assert!(!frustum.is_sphere_visible(center.0, center.1, center.2, 0.1));
        }
    }

    #[test]
    fn degenerate_clip_plane_does_not_cull_everything() {
        let mut matrix = identity();
        matrix[3] = 0.0;
        matrix[0] = 0.0;
        let frustum = Frustum::from_column_major(&matrix).unwrap();
        assert!(frustum.is_sphere_visible(0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn rejects_overflowed_plane_coefficients() {
        let mut matrix = identity();
        matrix[3] = f32::MAX;
        matrix[0] = f32::MAX;
        assert!(Frustum::from_column_major(&matrix).is_none());
    }

    #[test]
    fn rejects_non_finite_matrix_and_sphere_inputs() {
        let mut matrix = identity();
        matrix[5] = f32::NAN;
        assert!(Frustum::from_column_major(&matrix).is_none());

        let frustum = Frustum::from_column_major(&identity()).unwrap();
        assert!(!frustum.is_sphere_visible(f32::INFINITY, 0.0, 0.0, 1.0));
        assert!(!frustum.is_sphere_visible(0.0, 0.0, 0.0, -1.0));
    }
}
