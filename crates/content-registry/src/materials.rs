//! Deterministic block materials and texture-atlas metadata.
//! Pixel assets are supplied by the original asset pipeline; this crate
//! only validates identifiers and computes stable atlas coordinates.

#![forbid(unsafe_code)]

use crate::ContentKey;
use std::collections::BTreeMap;

pub const TEXTURE_TILE_SIZE: u16 = 16;
pub const ATLAS_COLUMNS: u16 = 16;
pub const ATLAS_PIXEL_WIDTH: u16 = ATLAS_COLUMNS * TEXTURE_TILE_SIZE;
pub const ATLAS_PIXEL_HEIGHT: u16 = ATLAS_PIXEL_WIDTH;
pub const MAX_ATLAS_TILES: usize = ATLAS_COLUMNS as usize * ATLAS_COLUMNS as usize;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[repr(u8)]
pub enum BlockFace {
    Top = 0,
    Bottom = 1,
    North = 2,
    South = 3,
    East = 4,
    West = 5,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BlockMaterial {
    pub faces: [ContentKey; 6],
    pub transparent: bool,
    pub emissive: bool,
}

impl BlockMaterial {
    pub fn uniform(texture: ContentKey) -> Self {
        Self {
            faces: std::array::from_fn(|_| texture.clone()),
            transparent: false,
            emissive: false,
        }
    }
    pub fn texture_for(&self, face: BlockFace) -> &ContentKey {
        &self.faces[face as usize]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AtlasRegion {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl AtlasRegion {
    pub fn uv_min(self) -> [f32; 2] {
        [
            f32::from(self.x) / f32::from(ATLAS_PIXEL_WIDTH),
            f32::from(self.y) / f32::from(ATLAS_PIXEL_HEIGHT),
        ]
    }
    pub fn uv_max(self) -> [f32; 2] {
        [
            f32::from(self.x + self.width) / f32::from(ATLAS_PIXEL_WIDTH),
            f32::from(self.y + self.height) / f32::from(ATLAS_PIXEL_HEIGHT),
        ]
    }

    /// Returns the four normalized UV corners in top-left, top-right,
    /// bottom-right, bottom-left order. Coordinates address texel centers,
    /// avoiding sampling across adjacent atlas tiles with linear filtering.
    pub fn uv_corners(self) -> [[f32; 2]; 4] {
        let half_texel_x = 0.5 / f32::from(ATLAS_PIXEL_WIDTH);
        let half_texel_y = 0.5 / f32::from(ATLAS_PIXEL_HEIGHT);
        let min = self.uv_min();
        let max = self.uv_max();
        let left = min[0] + half_texel_x;
        let top = min[1] + half_texel_y;
        let right = (max[0] - half_texel_x).max(left);
        let bottom = (max[1] - half_texel_y).max(top);
        [[left, top], [right, top], [right, bottom], [left, bottom]]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MaterialError {
    DuplicateTexture,
    DuplicateBlockMaterial,
    UnknownTexture,
    AtlasFull,
}

#[derive(Default)]
pub struct MaterialRegistry {
    textures: BTreeMap<ContentKey, AtlasRegion>,
    materials: BTreeMap<ContentKey, BlockMaterial>,
}

/// Registers the original Rustoria base-game material identifiers.
/// Pixel files are intentionally supplied by the project asset pipeline,
/// not copied from any third-party game.
pub fn register_base_materials(registry: &mut MaterialRegistry) -> Result<(), MaterialError> {
    let texture_keys = [
        "rustoria:block_stone",
        "rustoria:block_dirt",
        "rustoria:block_grass_top",
        "rustoria:block_grass_side",
        "rustoria:block_bedrock",
        "rustoria:block_sand",
        "rustoria:block_wood_side",
        "rustoria:block_wood_top",
        "rustoria:block_leaves",
        "rustoria:block_coal_ore",
        "rustoria:block_iron_ore",
        "rustoria:item_wooden_pickaxe",
        "rustoria:item_stone_pickaxe",
        "rustoria:item_iron_pickaxe",
        "rustoria:item_apple",
        "rustoria:item_bread",
        "rustoria:item_raw_beef",
        "rustoria:item_leather",
        "rustoria:item_wool",
        "rustoria:item_mutton",
        "rustoria:item_rotten_flesh",
    ];
    for value in texture_keys {
        let key = ContentKey::new(value).map_err(|_| MaterialError::UnknownTexture)?;
        registry.register_texture(key)?;
    }
    let stone =
        ContentKey::new("rustoria:block_stone").map_err(|_| MaterialError::UnknownTexture)?;
    let dirt = ContentKey::new("rustoria:block_dirt").map_err(|_| MaterialError::UnknownTexture)?;
    let grass_top =
        ContentKey::new("rustoria:block_grass_top").map_err(|_| MaterialError::UnknownTexture)?;
    let grass_side =
        ContentKey::new("rustoria:block_grass_side").map_err(|_| MaterialError::UnknownTexture)?;
    let bedrock =
        ContentKey::new("rustoria:block_bedrock").map_err(|_| MaterialError::UnknownTexture)?;
    let sand = ContentKey::new("rustoria:block_sand").map_err(|_| MaterialError::UnknownTexture)?;
    let wood_side =
        ContentKey::new("rustoria:block_wood_side").map_err(|_| MaterialError::UnknownTexture)?;
    let wood_top =
        ContentKey::new("rustoria:block_wood_top").map_err(|_| MaterialError::UnknownTexture)?;
    let leaves =
        ContentKey::new("rustoria:block_leaves").map_err(|_| MaterialError::UnknownTexture)?;
    let coal_ore =
        ContentKey::new("rustoria:block_coal_ore").map_err(|_| MaterialError::UnknownTexture)?;
    let iron_ore =
        ContentKey::new("rustoria:block_iron_ore").map_err(|_| MaterialError::UnknownTexture)?;

    registry.register_block_material(
        ContentKey::new("rustoria:stone").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial::uniform(stone),
    )?;
    registry.register_block_material(
        ContentKey::new("rustoria:dirt").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial::uniform(dirt.clone()),
    )?;
    registry.register_block_material(
        ContentKey::new("rustoria:grass").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial {
            faces: [
                grass_top,
                dirt,
                grass_side.clone(),
                grass_side.clone(),
                grass_side.clone(),
                grass_side,
            ],
            transparent: false,
            emissive: false,
        },
    )?;
    registry.register_block_material(
        ContentKey::new("rustoria:bedrock").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial::uniform(bedrock),
    )?;
    registry.register_block_material(
        ContentKey::new("rustoria:sand").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial::uniform(sand),
    )?;
    registry.register_block_material(
        ContentKey::new("rustoria:log").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial {
            faces: [
                wood_top.clone(),
                wood_top,
                wood_side.clone(),
                wood_side.clone(),
                wood_side.clone(),
                wood_side,
            ],
            transparent: false,
            emissive: false,
        },
    )?;
    registry.register_block_material(
        ContentKey::new("rustoria:leaves").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial {
            faces: std::array::from_fn(|_| leaves.clone()),
            transparent: true,
            emissive: false,
        },
    )?;
    registry.register_block_material(
        ContentKey::new("rustoria:coal_ore").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial::uniform(coal_ore),
    )?;
    registry.register_block_material(
        ContentKey::new("rustoria:iron_ore").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial::uniform(iron_ore),
    )?;
    registry.rebuild_atlas()
}

impl MaterialRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one 16x16 original/licensed texture tile.
    pub fn register_texture(&mut self, key: ContentKey) -> Result<(), MaterialError> {
        if self.textures.contains_key(&key) {
            return Err(MaterialError::DuplicateTexture);
        }
        if self.textures.len() >= MAX_ATLAS_TILES {
            return Err(MaterialError::AtlasFull);
        }
        self.textures.insert(
            key,
            AtlasRegion {
                x: 0,
                y: 0,
                width: TEXTURE_TILE_SIZE,
                height: TEXTURE_TILE_SIZE,
            },
        );
        Ok(())
    }

    pub fn register_block_material(
        &mut self,
        block_key: ContentKey,
        material: BlockMaterial,
    ) -> Result<(), MaterialError> {
        if self.materials.contains_key(&block_key) {
            return Err(MaterialError::DuplicateBlockMaterial);
        }
        if material
            .faces
            .iter()
            .any(|key| !self.textures.contains_key(key))
        {
            return Err(MaterialError::UnknownTexture);
        }
        self.materials.insert(block_key, material);
        Ok(())
    }

    /// Assigns stable atlas positions in sorted key order. Pixel generation is
    /// performed by the asset pipeline; Rust remains the mapping authority.
    pub fn rebuild_atlas(&mut self) -> Result<(), MaterialError> {
        if self.textures.len() > MAX_ATLAS_TILES {
            return Err(MaterialError::AtlasFull);
        }
        for (index, region) in self.textures.values_mut().enumerate() {
            let column = index % ATLAS_COLUMNS as usize;
            let row = index / ATLAS_COLUMNS as usize;
            region.x = column as u16 * TEXTURE_TILE_SIZE;
            region.y = row as u16 * TEXTURE_TILE_SIZE;
        }
        Ok(())
    }

    /// Builds the original built-in pixel atlas in deterministic RGBA8 form.
    /// The fixed 256x256 image is GLES2-friendly and uses nearest-neighbor tiles.
    /// Pixel patterns are generated from stable texture keys; no external art is copied.
    pub fn build_rgba_atlas(&self) -> Vec<u8> {
        let width = usize::from(ATLAS_PIXEL_WIDTH);
        let height = usize::from(ATLAS_PIXEL_HEIGHT);
        let mut pixels = vec![0; width * height * 4];
        for (key, region) in &self.textures {
            for y in 0..region.height {
                for x in 0..region.width {
                    let color = generated_texture_pixel(key.as_str(), x, y);
                    let pixel_x = usize::from(region.x + x);
                    let pixel_y = usize::from(region.y + y);
                    let offset = (pixel_y * width + pixel_x) * 4;
                    pixels[offset..offset + 4].copy_from_slice(&color);
                }
            }
        }
        pixels
    }

    pub fn atlas_region(&self, key: &ContentKey) -> Option<AtlasRegion> {
        self.textures.get(key).copied()
    }
    pub fn material(&self, block_key: &ContentKey) -> Option<&BlockMaterial> {
        self.materials.get(block_key)
    }
    pub fn textures(&self) -> impl Iterator<Item = (&ContentKey, AtlasRegion)> {
        self.textures.iter().map(|(key, region)| (key, *region))
    }

    pub fn materials(&self) -> impl Iterator<Item = (&ContentKey, &BlockMaterial)> {
        self.materials.iter()
    }

    pub fn texture_count(&self) -> usize {
        self.textures.len()
    }
    pub fn material_count(&self) -> usize {
        self.materials.len()
    }
}

fn texture_seed(key: &str) -> u32 {
    key.bytes().fold(2_166_136_261_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    })
}

fn pixel_noise(seed: u32, x: u16, y: u16) -> u32 {
    let mut value =
        seed ^ u32::from(x).wrapping_mul(0x9E37_79B9) ^ u32::from(y).wrapping_mul(0x85EB_CA6B);
    value ^= value >> 16;
    value = value.wrapping_mul(0x7FEB_352D);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846C_A68B);
    value ^ (value >> 16)
}

/// Small, deterministic original pixel-art tiles for the built-in catalogue.
fn generated_texture_pixel(key: &str, x: u16, y: u16) -> [u8; 4] {
    let noise = pixel_noise(texture_seed(key), x, y);
    let shade = (noise % 19) as i16 - 9;
    let rgb = if key.ends_with("block_grass_top") {
        [62_i16, 142, 55]
    } else if key.ends_with("block_grass_side") && y < 4 {
        [68, 151, 58]
    } else if key.ends_with("block_dirt") || (key.ends_with("block_grass_side") && y >= 4) {
        if noise % 9 == 0 {
            [112, 76, 48]
        } else {
            [126, 86, 54]
        }
    } else if key.ends_with("block_sand") {
        if noise % 7 == 0 {
            [207, 181, 112]
        } else {
            [224, 199, 132]
        }
    } else if key.ends_with("block_wood_side") {
        let grain = (x % 5 == 0) || (x % 7 == 1 && noise % 3 == 0);
        if grain {
            [91, 57, 32]
        } else {
            [151, 103, 58]
        }
    } else if key.ends_with("block_wood_top") {
        let dx = i32::from(x) - 7;
        let dy = i32::from(y) - 7;
        let distance_squared = dx * dx + dy * dy;
        let mut radius = 0;
        while (radius + 1) * (radius + 1) <= distance_squared {
            radius += 1;
        }
        let ring = radius % 5;
        if ring == 0 {
            [91, 57, 34]
        } else {
            [166, 119, 70]
        }
    } else if key.ends_with("block_leaves") {
        if noise % 6 == 0 {
            [0, 0, 0]
        } else if noise % 3 == 0 {
            [45, 112, 43]
        } else {
            [65, 137, 52]
        }
    } else if key.ends_with("block_coal_ore") {
        if noise % 8 == 0 {
            [35, 35, 37]
        } else {
            [112, 112, 108]
        }
    } else if key.ends_with("block_iron_ore") {
        if noise % 9 == 0 {
            [174, 119, 91]
        } else {
            [128, 126, 120]
        }
    } else if key.ends_with("block_bedrock") {
        if noise % 4 == 0 {
            [49, 49, 53]
        } else {
            [78, 78, 82]
        }
    } else if key.ends_with("item_wooden_pickaxe")
        || key.ends_with("item_stone_pickaxe")
        || key.ends_with("item_iron_pickaxe")
    {
        let handle = (4..=13).contains(&x)
            && (3..=12).contains(&y)
            && (i32::from(x) + i32::from(y) - 16).abs() <= 1;
        let head = (2..=12).contains(&x) && (2..=5).contains(&y) && (x <= 5 || y <= 3 || x >= 10);
        if head {
            if key.ends_with("wooden_pickaxe") {
                [139, 91, 48]
            } else if key.ends_with("stone_pickaxe") {
                [139, 145, 150]
            } else {
                [213, 187, 112]
            }
        } else if handle {
            [103, 68, 39]
        } else {
            [0, 0, 0]
        }
    } else if key.ends_with("item_apple") {
        let dx = i32::from(x) - 8;
        let dy = i32::from(y) - 10;
        if (dx * dx) / 2 + dy * dy <= 27 {
            [196, 48, 42]
        } else if (5..=10).contains(&x) && (2..=4).contains(&y) {
            [68, 137, 54]
        } else if x == 8 && y == 5 {
            [92, 64, 35]
        } else {
            [0, 0, 0]
        }
    } else if key.ends_with("item_bread") {
        let dx = i32::from(x) - 8;
        let dy = i32::from(y) - 9;
        if dx * dx + dy * dy * 2 <= 43 {
            if noise % 7 == 0 {
                [218, 177, 105]
            } else {
                [177, 119, 62]
            }
        } else {
            [0, 0, 0]
        }
    } else if key.ends_with("item_raw_beef") || key.ends_with("item_mutton") {
        if noise % 5 == 0 {
            [224, 188, 164]
        } else {
            [151, 62, 59]
        }
    } else if key.ends_with("item_leather") {
        if noise % 6 == 0 {
            [111, 67, 39]
        } else {
            [155, 104, 62]
        }
    } else if key.ends_with("item_wool") {
        if noise % 4 == 0 {
            [205, 199, 180]
        } else {
            [235, 229, 210]
        }
    } else if key.ends_with("item_rotten_flesh") {
        if noise % 5 == 0 {
            [92, 102, 56]
        } else {
            [133, 76, 65]
        }
    } else {
        let seed_color = texture_seed(key);
        [
            72 + ((seed_color & 0x7F) as i16),
            72 + (((seed_color >> 8) & 0x7F) as i16),
            72 + (((seed_color >> 16) & 0x7F) as i16),
        ]
    };
    let adjust = |channel: i16| channel.saturating_add(shade).clamp(0, 255) as u8;
    let alpha = if key.ends_with("block_leaves") || key.starts_with("rustoria:item_") {
        if rgb == [0, 0, 0] {
            0
        } else {
            255
        }
    } else {
        255
    };
    [adjust(rgb[0]), adjust(rgb[1]), adjust(rgb[2]), alpha]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(value: &str) -> ContentKey {
        ContentKey::new(value).unwrap()
    }

    #[test]
    fn atlas_layout_is_deterministic_and_uses_fixed_tiles() {
        let mut registry = MaterialRegistry::new();
        registry.register_texture(key("rustoria:stone")).unwrap();
        registry.register_texture(key("rustoria:dirt")).unwrap();
        registry.rebuild_atlas().unwrap();
        assert_eq!(
            registry.atlas_region(&key("rustoria:dirt")).unwrap(),
            AtlasRegion {
                x: 0,
                y: 0,
                width: 16,
                height: 16
            }
        );
        assert_eq!(
            registry.atlas_region(&key("rustoria:stone")).unwrap(),
            AtlasRegion {
                x: 16,
                y: 0,
                width: 16,
                height: 16
            }
        );
        assert_eq!(
            registry
                .atlas_region(&key("rustoria:dirt"))
                .unwrap()
                .uv_max(),
            [0.0625, 0.0625]
        );
        assert_eq!(
            registry
                .atlas_region(&key("rustoria:stone"))
                .unwrap()
                .uv_min(),
            [0.0625, 0.0]
        );
    }

    #[test]
    fn atlas_uv_corners_stay_inside_their_texels() {
        let mut registry = MaterialRegistry::default();
        register_base_materials(&mut registry).unwrap();
        let key = ContentKey::new("rustoria:item_apple").unwrap();
        let region = registry.atlas_region(&key).unwrap();
        let corners = region.uv_corners();
        let min = region.uv_min();
        let max = region.uv_max();
        let half_x = 0.5 / f32::from(ATLAS_PIXEL_WIDTH);
        let half_y = 0.5 / f32::from(ATLAS_PIXEL_HEIGHT);

        assert_eq!(corners[0], [min[0] + half_x, min[1] + half_y]);
        assert_eq!(corners[1][1], corners[0][1]);
        assert_eq!(corners[2], [max[0] - half_x, max[1] - half_y]);
        assert_eq!(corners[3][0], corners[0][0]);
        for [u, v] in corners {
            assert!(u >= min[0] && u <= max[0]);
            assert!(v >= min[1] && v <= max[1]);
        }
    }

    #[test]
    fn generated_base_atlas_is_deterministic_bounded_and_contains_transparency() {
        let mut registry = MaterialRegistry::new();
        register_base_materials(&mut registry).unwrap();
        let first = registry.build_rgba_atlas();
        let second = registry.build_rgba_atlas();
        assert_eq!(
            first.len(),
            usize::from(ATLAS_PIXEL_WIDTH) * usize::from(ATLAS_PIXEL_HEIGHT) * 4
        );
        assert_eq!(first, second);
        assert!(first.chunks_exact(4).any(|pixel| pixel[3] == 0));
        assert!(registry.texture_count() <= MAX_ATLAS_TILES);
        assert_eq!(ATLAS_PIXEL_WIDTH, 256);
        assert_eq!(ATLAS_PIXEL_HEIGHT, 256);
    }

    #[test]
    fn block_material_requires_registered_face_textures() {
        let mut registry = MaterialRegistry::new();
        let texture = key("rustoria:stone");
        registry.register_texture(texture.clone()).unwrap();
        registry
            .register_block_material(key("rustoria:stone"), BlockMaterial::uniform(texture))
            .unwrap();
        assert_eq!(registry.material_count(), 1);
        assert_eq!(
            registry.register_block_material(
                key("rustoria:missing_block"),
                BlockMaterial::uniform(key("rustoria:missing_texture"))
            ),
            Err(MaterialError::UnknownTexture)
        );
    }
}
