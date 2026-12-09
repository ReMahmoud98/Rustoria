//! Original blocky villager model geometry derived from stable appearance metadata.
//!
//! This module builds deterministic CPU meshes. It does not depend on Android,
//! GLES, external assets, or a mod loader; callers upload the returned buffers
//! through the renderer's normal owner-thread path.

use rustoria_content_registry::villages::{
    VillagerAgeGroup, VillagerAppearance, VillagerGender, VillagerStyle,
};

pub const MAX_VILLAGER_MODEL_VERTICES: usize = 384;
pub const MAX_VILLAGER_MODEL_INDICES: usize = 576;
pub const MAX_VILLAGER_MODEL_INSTANCES: usize = 64;
pub const VILLAGER_MODEL_VERTEX_STRIDE: usize = 16;
pub const MAX_VILLAGER_MODEL_BATCH_VERTICES: usize =
    MAX_VILLAGER_MODEL_INSTANCES * MAX_VILLAGER_MODEL_INDICES;
pub const MAX_VILLAGER_MODEL_BATCH_BYTES: usize =
    MAX_VILLAGER_MODEL_BATCH_VERTICES * VILLAGER_MODEL_VERTEX_STRIDE;

#[derive(Clone, Debug, PartialEq)]
pub struct VillagerModelInstance {
    pub position: [f32; 3],
    pub appearance: VillagerAppearance,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VillagerModelRenderBatch {
    /// Interleaved world-space XYZ float32 and normalized RGBA8 vertex records.
    pub vertices: Vec<u8>,
    pub vertex_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VillagerModelVertex {
    pub position: [f32; 3],
    pub color: [u8; 4],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VillagerModelMesh {
    pub vertices: Vec<VillagerModelVertex>,
    pub indices: Vec<u16>,
}

/// Builds a bounded world-space vertex batch from up to 64 registered villager instances.
pub fn build_villager_model_render_batch(
    instances: &[VillagerModelInstance],
) -> Option<VillagerModelRenderBatch> {
    if instances.len() > MAX_VILLAGER_MODEL_INSTANCES
        || instances.iter().any(|instance| {
            instance
                .position
                .iter()
                .any(|coordinate| !coordinate.is_finite() || coordinate.abs() > 30_000_000.0)
        })
    {
        return None;
    }
    let mut batch = VillagerModelRenderBatch {
        vertices: Vec::with_capacity(
            instances.len() * MAX_VILLAGER_MODEL_INDICES * VILLAGER_MODEL_VERTEX_STRIDE,
        ),
        vertex_count: 0,
    };
    for instance in instances {
        let mesh = build_villager_model(&instance.appearance);
        for index in &mesh.indices {
            let vertex = mesh.vertices.get(usize::from(*index))?;
            for axis in 0..3 {
                let world = instance.position[axis] + vertex.position[axis];
                if !world.is_finite() {
                    return None;
                }
                batch.vertices.extend_from_slice(&world.to_ne_bytes());
            }
            batch.vertices.extend_from_slice(&vertex.color);
            batch.vertex_count += 1;
            if batch.vertex_count > MAX_VILLAGER_MODEL_BATCH_VERTICES
                || batch.vertices.len() > MAX_VILLAGER_MODEL_BATCH_BYTES
            {
                return None;
            }
        }
    }
    Some(batch)
}

/// Builds a deterministic low-poly model with distinct clothing, hair, and accessory shapes.
pub fn build_villager_model(appearance: &VillagerAppearance) -> VillagerModelMesh {
    let mut mesh = VillagerModelMesh {
        vertices: Vec::with_capacity(264),
        indices: Vec::with_capacity(396),
    };
    let skin = skin_color(appearance.face_variant);
    let robe = outfit_color(appearance.outfit_variant);
    let accent = accent_color(appearance.accent_palette);
    let hair = hair_color(appearance.accent_palette, appearance.style);
    let scale = match appearance.age_group {
        VillagerAgeGroup::Youth => 0.82,
        VillagerAgeGroup::Adult => 1.0,
        VillagerAgeGroup::Elder => 0.96,
    };

    // Legs, robe, arms, head, and nose form the common silhouette.
    append_box(
        &mut mesh,
        [-0.27, 0.00, -0.17],
        [-0.06, 0.66, 0.17],
        accent,
        scale,
    );
    append_box(
        &mut mesh,
        [0.06, 0.00, -0.17],
        [0.27, 0.66, 0.17],
        accent,
        scale,
    );
    append_box(
        &mut mesh,
        [-0.31, 0.62, -0.20],
        [0.31, 1.38, 0.20],
        robe,
        scale,
    );
    append_box(
        &mut mesh,
        [-0.45, 0.76, -0.16],
        [-0.29, 1.30, 0.16],
        robe,
        scale,
    );
    append_box(
        &mut mesh,
        [0.29, 0.76, -0.16],
        [0.45, 1.30, 0.16],
        robe,
        scale,
    );
    append_box(
        &mut mesh,
        [-0.23, 1.34, -0.19],
        [0.23, 1.80, 0.19],
        skin,
        scale,
    );
    append_box(
        &mut mesh,
        [-0.045, 1.52, -0.29],
        [0.045, 1.63, -0.18],
        skin,
        scale,
    );

    // Hair silhouette varies by presentation, without tying colors to gender.
    match appearance.gender {
        VillagerGender::Feminine => {
            append_box(
                &mut mesh,
                [-0.25, 1.70, -0.20],
                [0.25, 1.88, 0.20],
                hair,
                scale,
            );
            append_box(
                &mut mesh,
                [-0.27, 1.38, -0.12],
                [-0.20, 1.72, 0.18],
                hair,
                scale,
            );
            append_box(
                &mut mesh,
                [0.20, 1.38, -0.12],
                [0.27, 1.72, 0.18],
                hair,
                scale,
            );
        }
        VillagerGender::Masculine => {
            append_box(
                &mut mesh,
                [-0.24, 1.69, -0.18],
                [0.24, 1.83, 0.18],
                hair,
                scale,
            );
            append_box(
                &mut mesh,
                [-0.25, 1.53, -0.18],
                [-0.20, 1.70, 0.16],
                hair,
                scale,
            );
            append_box(
                &mut mesh,
                [0.20, 1.53, -0.18],
                [0.25, 1.70, 0.16],
                hair,
                scale,
            );
        }
        VillagerGender::Neutral => {
            append_box(
                &mut mesh,
                [-0.24, 1.72, -0.20],
                [0.24, 1.80, 0.20],
                hair,
                scale,
            );
            append_box(
                &mut mesh,
                [-0.25, 1.61, -0.205],
                [0.25, 1.67, -0.18],
                accent,
                scale,
            );
        }
    }

    // Profession-neutral style details make the seven built-in styles readable.
    match appearance.style {
        VillagerStyle::Classic => {
            append_box(
                &mut mesh,
                [-0.32, 0.68, -0.215],
                [0.32, 0.77, -0.195],
                accent,
                scale,
            );
        }
        VillagerStyle::Traveler => {
            append_box(
                &mut mesh,
                [0.23, 0.83, 0.10],
                [0.39, 1.18, 0.25],
                accent,
                scale,
            );
            append_box(
                &mut mesh,
                [-0.33, 1.30, -0.22],
                [0.33, 1.36, 0.22],
                accent,
                scale,
            );
        }
        VillagerStyle::Artisan => {
            append_box(
                &mut mesh,
                [-0.22, 0.78, -0.225],
                [0.22, 1.30, -0.205],
                accent,
                scale,
            );
            append_box(
                &mut mesh,
                [-0.20, 0.75, -0.235],
                [0.20, 0.82, -0.205],
                hair,
                scale,
            );
        }
        VillagerStyle::Scholar => {
            append_box(
                &mut mesh,
                [-0.29, 1.78, -0.24],
                [0.29, 1.88, 0.24],
                accent,
                scale,
            );
            append_box(
                &mut mesh,
                [-0.16, 1.88, -0.15],
                [0.16, 1.98, 0.15],
                hair,
                scale,
            );
        }
        VillagerStyle::Merchant => {
            append_box(
                &mut mesh,
                [-0.34, 1.75, -0.25],
                [0.34, 1.82, 0.25],
                accent,
                scale,
            );
            append_box(
                &mut mesh,
                [-0.18, 1.82, -0.16],
                [0.18, 1.96, 0.16],
                hair,
                scale,
            );
        }
        VillagerStyle::Elder => {
            append_box(
                &mut mesh,
                [-0.33, 1.18, -0.22],
                [0.33, 1.28, 0.22],
                accent,
                scale,
            );
            append_box(
                &mut mesh,
                [-0.25, 1.71, -0.20],
                [0.25, 1.84, 0.20],
                hair,
                scale,
            );
        }
        VillagerStyle::Youthful => {
            append_box(
                &mut mesh,
                [-0.28, 1.25, -0.22],
                [0.28, 1.34, 0.22],
                accent,
                scale,
            );
        }
    }

    if appearance.accessory_variant != 0 {
        let side: f32 = if appearance.accessory_variant % 2 == 0 {
            -1.0
        } else {
            1.0
        };
        let x0: f32 = side * 0.30;
        let x1: f32 = side * 0.47;
        append_box(
            &mut mesh,
            [x0.min(x1), 1.38, -0.05],
            [x0.max(x1), 1.53, 0.18],
            accent,
            scale,
        );
    }

    debug_assert!(mesh.vertices.len() <= MAX_VILLAGER_MODEL_VERTICES);
    debug_assert!(mesh.indices.len() <= MAX_VILLAGER_MODEL_INDICES);
    mesh
}

fn append_box(
    mesh: &mut VillagerModelMesh,
    min: [f32; 3],
    max: [f32; 3],
    color: [u8; 4],
    scale: f32,
) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let faces = [
        [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
        [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]],
        [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]],
        [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
        [[x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]],
        [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
    ];
    for face in faces {
        let base = mesh.vertices.len() as u16;
        for position in face {
            mesh.vertices.push(VillagerModelVertex {
                position: [
                    position[0] * scale,
                    position[1] * scale,
                    position[2] * scale,
                ],
                color,
            });
        }
        mesh.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn skin_color(variant: u8) -> [u8; 4] {
    const COLORS: [[u8; 4]; 8] = [
        [224, 181, 145, 255],
        [190, 135, 99, 255],
        [144, 94, 66, 255],
        [240, 207, 177, 255],
        [172, 120, 87, 255],
        [205, 158, 123, 255],
        [126, 82, 60, 255],
        [232, 192, 160, 255],
    ];
    COLORS[usize::from(variant) % COLORS.len()]
}

fn outfit_color(variant: u8) -> [u8; 4] {
    const COLORS: [[u8; 4]; 8] = [
        [113, 81, 62, 255],
        [56, 91, 117, 255],
        [102, 119, 75, 255],
        [133, 87, 120, 255],
        [153, 112, 57, 255],
        [76, 105, 100, 255],
        [117, 86, 86, 255],
        [88, 91, 125, 255],
    ];
    COLORS[usize::from(variant) % COLORS.len()]
}

fn accent_color(variant: u8) -> [u8; 4] {
    const COLORS: [[u8; 4]; 8] = [
        [202, 163, 77, 255],
        [163, 78, 72, 255],
        [69, 139, 130, 255],
        [102, 103, 167, 255],
        [174, 121, 65, 255],
        [128, 151, 82, 255],
        [170, 111, 151, 255],
        [112, 139, 171, 255],
    ];
    COLORS[usize::from(variant) % COLORS.len()]
}

fn hair_color(palette: u8, style: VillagerStyle) -> [u8; 4] {
    let base = match palette % 4 {
        0 => [73, 51, 39, 255],
        1 => [135, 86, 54, 255],
        2 => [191, 151, 91, 255],
        _ => [61, 62, 67, 255],
    };
    match style {
        VillagerStyle::Elder => [base[0] / 2 + 80, base[1] / 2 + 80, base[2] / 2 + 80, 255],
        _ => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn appearance(style: VillagerStyle, age_group: VillagerAgeGroup) -> VillagerAppearance {
        VillagerAppearance {
            style,
            gender: VillagerGender::Neutral,
            age_group,
            face_variant: 2,
            outfit_variant: 3,
            accent_palette: 4,
            accessory_variant: 1,
        }
    }

    #[test]
    fn villager_models_are_deterministic_bounded_and_have_valid_indices() {
        let mesh =
            build_villager_model(&appearance(VillagerStyle::Classic, VillagerAgeGroup::Adult));
        assert!(!mesh.vertices.is_empty());
        assert_eq!(mesh.indices.len() % 3, 0);
        assert!(mesh.vertices.len() <= MAX_VILLAGER_MODEL_VERTICES);
        assert!(mesh.indices.len() <= MAX_VILLAGER_MODEL_INDICES);
        assert!(mesh
            .indices
            .iter()
            .all(|index| usize::from(*index) < mesh.vertices.len()));
        assert!(mesh.vertices.iter().all(|vertex| {
            vertex
                .position
                .iter()
                .all(|coordinate| coordinate.is_finite())
        }));
        assert_eq!(
            mesh,
            build_villager_model(&appearance(VillagerStyle::Classic, VillagerAgeGroup::Adult))
        );
    }

    #[test]
    fn villager_render_batch_translates_world_positions_and_enforces_limits() {
        let instance = VillagerModelInstance {
            position: [12.0, 5.0, -7.0],
            appearance: appearance(VillagerStyle::Traveler, VillagerAgeGroup::Adult),
        };
        let batch = build_villager_model_render_batch(std::slice::from_ref(&instance)).unwrap();
        assert_eq!(
            batch.vertices.len(),
            batch.vertex_count * VILLAGER_MODEL_VERTEX_STRIDE
        );
        assert!(batch.vertex_count > 0);
        let x = f32::from_ne_bytes(batch.vertices[0..4].try_into().unwrap());
        let y = f32::from_ne_bytes(batch.vertices[4..8].try_into().unwrap());
        let z = f32::from_ne_bytes(batch.vertices[8..12].try_into().unwrap());
        assert!((x - (12.0 - 0.27)).abs() < f32::EPSILON);
        assert!((y - 5.0).abs() < f32::EPSILON);
        assert!((z - (-7.0 + 0.17)).abs() < f32::EPSILON);
        let too_many = vec![instance; MAX_VILLAGER_MODEL_INSTANCES + 1];
        assert!(build_villager_model_render_batch(&too_many).is_none());
    }

    #[test]
    fn villager_styles_and_age_groups_change_model_geometry_or_palette() {
        let classic =
            build_villager_model(&appearance(VillagerStyle::Classic, VillagerAgeGroup::Adult));
        let scholar =
            build_villager_model(&appearance(VillagerStyle::Scholar, VillagerAgeGroup::Adult));
        let youth =
            build_villager_model(&appearance(VillagerStyle::Classic, VillagerAgeGroup::Youth));
        assert_ne!(classic, scholar);
        assert_ne!(classic, youth);
        assert!(
            youth
                .vertices
                .iter()
                .map(|v| v.position[1])
                .fold(0.0, f32::max)
                < classic
                    .vertices
                    .iter()
                    .map(|v| v.position[1])
                    .fold(0.0, f32::max)
        );
    }
}
