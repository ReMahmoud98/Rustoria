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
/// Tile 255 is reserved as the packed-mesh "no atlas tile" sentinel.
pub const MAX_ATLAS_TILES: usize = ATLAS_COLUMNS as usize * ATLAS_COLUMNS as usize - 1;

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
        "rustoria:block_water",
        "rustoria:block_wood_side",
        "rustoria:block_wood_top",
        "rustoria:block_leaves",
        "rustoria:block_coal_ore",
        "rustoria:block_iron_ore",
        "rustoria:block_copper_ore",
        "rustoria:block_gold_ore",
        "rustoria:block_spruce_log_side",
        "rustoria:block_spruce_log_top",
        "rustoria:block_spruce_leaves",
        "rustoria:block_acacia_log_side",
        "rustoria:block_acacia_log_top",
        "rustoria:block_acacia_leaves",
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
        "rustoria:item_arrow",
        "rustoria:item_snowball",
        "rustoria:item_egg",
        "rustoria:block_treated_wood",
        "rustoria:block_steel_block",
        "rustoria:block_machine_casing",
        "rustoria:block_ore_crusher",
        "rustoria:block_metal_press",
        "rustoria:block_alloy_smelter",
        "rustoria:block_coke_kiln",
        "rustoria:block_steel_furnace",
        "rustoria:block_water_pump",
        "rustoria:block_wind_rotor",
        "rustoria:block_water_wheel",
        "rustoria:block_capacitor_bank",
        "rustoria:block_conveyor_belt",
        "rustoria:block_power_pole",
        "rustoria:block_fluid_pipe",
        "rustoria:block_steel_scaffold",
        "rustoria:item_copper_ingot",
        "rustoria:item_iron_ingot",
        "rustoria:item_gold_ingot",
        "rustoria:item_steel_ingot",
        "rustoria:item_industrial_alloy_ingot",
        "rustoria:item_steel_plate",
        "rustoria:item_copper_wire",
        "rustoria:item_copper_coil",
        "rustoria:item_capacitor",
        "rustoria:item_electric_motor",
        "rustoria:item_engineer_hammer",
        "rustoria:item_coke",
        "rustoria:item_crushed_iron_ore",
        "rustoria:item_crushed_copper_ore",
        "rustoria:item_crushed_gold_ore",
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
    let water =
        ContentKey::new("rustoria:block_water").map_err(|_| MaterialError::UnknownTexture)?;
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
    let copper_ore =
        ContentKey::new("rustoria:block_copper_ore").map_err(|_| MaterialError::UnknownTexture)?;
    let gold_ore =
        ContentKey::new("rustoria:block_gold_ore").map_err(|_| MaterialError::UnknownTexture)?;
    let spruce_side = ContentKey::new("rustoria:block_spruce_log_side")
        .map_err(|_| MaterialError::UnknownTexture)?;
    let spruce_top = ContentKey::new("rustoria:block_spruce_log_top")
        .map_err(|_| MaterialError::UnknownTexture)?;
    let spruce_leaves = ContentKey::new("rustoria:block_spruce_leaves")
        .map_err(|_| MaterialError::UnknownTexture)?;
    let acacia_side = ContentKey::new("rustoria:block_acacia_log_side")
        .map_err(|_| MaterialError::UnknownTexture)?;
    let acacia_top = ContentKey::new("rustoria:block_acacia_log_top")
        .map_err(|_| MaterialError::UnknownTexture)?;
    let acacia_leaves = ContentKey::new("rustoria:block_acacia_leaves")
        .map_err(|_| MaterialError::UnknownTexture)?;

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
        ContentKey::new("rustoria:water").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial::uniform(water),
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
        ContentKey::new("rustoria:spruce_log").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial {
            faces: [
                spruce_top.clone(),
                spruce_top,
                spruce_side.clone(),
                spruce_side.clone(),
                spruce_side.clone(),
                spruce_side,
            ],
            transparent: false,
            emissive: false,
        },
    )?;
    registry.register_block_material(
        ContentKey::new("rustoria:spruce_leaves").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial {
            faces: std::array::from_fn(|_| spruce_leaves.clone()),
            transparent: true,
            emissive: false,
        },
    )?;
    registry.register_block_material(
        ContentKey::new("rustoria:acacia_log").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial {
            faces: [
                acacia_top.clone(),
                acacia_top,
                acacia_side.clone(),
                acacia_side.clone(),
                acacia_side.clone(),
                acacia_side,
            ],
            transparent: false,
            emissive: false,
        },
    )?;
    registry.register_block_material(
        ContentKey::new("rustoria:acacia_leaves").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial {
            faces: std::array::from_fn(|_| acacia_leaves.clone()),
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
    registry.register_block_material(
        ContentKey::new("rustoria:copper_ore").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial::uniform(copper_ore),
    )?;
    registry.register_block_material(
        ContentKey::new("rustoria:gold_ore").map_err(|_| MaterialError::UnknownTexture)?,
        BlockMaterial::uniform(gold_ore),
    )?;

    for (block_name, texture_name) in [
        ("treated_wood", "block_treated_wood"),
        ("steel_block", "block_steel_block"),
        ("machine_casing", "block_machine_casing"),
        ("ore_crusher", "block_ore_crusher"),
        ("metal_press", "block_metal_press"),
        ("alloy_smelter", "block_alloy_smelter"),
        ("coke_kiln", "block_coke_kiln"),
        ("steel_furnace", "block_steel_furnace"),
        ("water_pump", "block_water_pump"),
        ("wind_rotor", "block_wind_rotor"),
        ("water_wheel", "block_water_wheel"),
        ("capacitor_bank", "block_capacitor_bank"),
        ("conveyor_belt", "block_conveyor_belt"),
        ("power_pole", "block_power_pole"),
        ("fluid_pipe", "block_fluid_pipe"),
        ("steel_scaffold", "block_steel_scaffold"),
    ] {
        let block_key = ContentKey::new(format!("rustoria:{block_name}"))
            .map_err(|_| MaterialError::UnknownTexture)?;
        let texture_key = ContentKey::new(format!("rustoria:{texture_name}"))
            .map_err(|_| MaterialError::UnknownTexture)?;
        registry.register_block_material(block_key, BlockMaterial::uniform(texture_key))?;
    }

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

fn palette(seed: u32, x: u16, y: u16, colors: &[[u8; 3]]) -> [u8; 3] {
    let index = (pixel_noise(seed, x, y) as usize) % colors.len();
    colors[index]
}

fn is_pickaxe_head(x: u16, y: u16) -> bool {
    (2..=13).contains(&x) && (2..=5).contains(&y) && (x <= 5 || y <= 3 || x >= 10)
}

/// Generates deliberately clustered 16x16 pixel art. Variation is grouped into
/// readable patches and material motifs instead of independent per-pixel noise.
fn generated_texture_pixel(key: &str, x: u16, y: u16) -> [u8; 4] {
    let seed = texture_seed(key);
    let coarse = pixel_noise(seed, x / 3, y / 3);
    let fine = pixel_noise(seed ^ 0xA511_E9B3, x, y);
    let (rgb, alpha) = if key.ends_with("block_stone") {
        let colors = [[91, 96, 99], [105, 110, 112], [119, 123, 124], [83, 88, 91]];
        let crack = (x % 7 == 0 && y % 5 <= 2) || (y % 8 == 0 && x % 6 == 2);
        (
            if crack {
                [68, 74, 77]
            } else {
                palette(seed, x / 2, y / 2, &colors)
            },
            255,
        )
    } else if key.ends_with("block_dirt") || (key.ends_with("block_grass_side") && y >= 5) {
        let colors = [[112, 73, 46], [128, 84, 53], [143, 96, 61], [119, 79, 51]];
        let pebble = coarse % 13 == 0 && (x + y) % 3 != 0;
        (
            if pebble {
                [91, 59, 39]
            } else {
                palette(seed, x / 2, y / 2, &colors)
            },
            255,
        )
    } else if key.ends_with("block_grass_top") {
        let colors = [[47, 119, 48], [57, 137, 52], [69, 151, 57], [79, 160, 63]];
        let blade = (x % 5 == 1 && y % 7 <= 2) || (x % 9 == 6 && y % 5 == 0);
        (
            if blade {
                [91, 174, 69]
            } else {
                palette(seed, x / 2, y / 2, &colors)
            },
            255,
        )
    } else if key.ends_with("block_grass_side") {
        let fringe = 3 + (pixel_noise(seed, x / 2, 0) % 3) as u16;
        if y <= fringe {
            let colors = [[47, 119, 48], [57, 137, 52], [76, 155, 59]];
            (palette(seed, x / 2, y / 2, &colors), 255)
        } else {
            let colors = [[112, 73, 46], [128, 84, 53], [143, 96, 61]];
            (palette(seed, x / 2, y / 2, &colors), 255)
        }
    } else if key.ends_with("block_sand") {
        let ripple = (y + (x / 4) % 3) % 6 == 0;
        let colors = [
            [210, 185, 124],
            [224, 200, 139],
            [235, 213, 153],
            [199, 175, 116],
        ];
        (
            if ripple {
                [190, 166, 111]
            } else {
                palette(seed, x / 2, y / 2, &colors)
            },
            255,
        )
    } else if key.ends_with("block_water") {
        let ripple = (y + (x / 3) % 4) % 6 <= 1;
        let colors = [[18, 72, 128], [24, 91, 151], [34, 112, 170], [48, 132, 184]];
        (
            if ripple {
                [104, 181, 211]
            } else {
                palette(seed, x / 2, y / 2, &colors)
            },
            255,
        )
    } else if key.ends_with("block_wood_side") {
        let band = x % 6;
        if band == 0 || (band == 1 && fine % 3 == 0) {
            ([91, 57, 34], 255)
        } else if band == 2 {
            ([174, 126, 76], 255)
        } else {
            (
                palette(
                    seed,
                    x / 2,
                    y / 2,
                    &[[128, 83, 48], [148, 99, 57], [160, 110, 64]],
                ),
                255,
            )
        }
    } else if key.ends_with("block_wood_top") {
        let dx = i32::from(x) - 7;
        let dy = i32::from(y) - 7;
        let ring = (dx.abs().max(dy.abs()) + ((dx + dy).abs() % 3)) % 5;
        let color = match ring {
            0 => [100, 62, 37],
            1 => [177, 129, 78],
            2 => [145, 96, 55],
            _ => [160, 111, 67],
        };
        (
            if x == 7 && y == 7 {
                [104, 66, 40]
            } else {
                color
            },
            255,
        )
    } else if key.ends_with("block_leaves") {
        let cluster = pixel_noise(seed, x / 3, y / 3) % 11;
        if cluster == 0 && (x + y) % 2 == 0 {
            ([0, 0, 0], 0)
        } else {
            let colors = [[34, 94, 43], [44, 116, 47], [57, 137, 53], [76, 151, 59]];
            (palette(seed, x / 2, y / 2, &colors), 255)
        }
    } else if key.ends_with("block_coal_ore") {
        let vein = (coarse % 7 == 0) || (fine % 29 == 0 && (x + y) % 3 == 0);
        if vein {
            (
                palette(
                    seed,
                    x / 2,
                    y / 2,
                    &[[31, 33, 35], [43, 45, 47], [57, 59, 60]],
                ),
                255,
            )
        } else {
            (
                palette(
                    seed,
                    x / 2,
                    y / 2,
                    &[[88, 94, 98], [104, 109, 111], [121, 124, 124]],
                ),
                255,
            )
        }
    } else if key.ends_with("block_iron_ore") {
        let vein = coarse % 8 == 0 || (fine % 31 == 0 && x % 3 == 1);
        if vein {
            (
                palette(
                    seed,
                    x / 2,
                    y / 2,
                    &[[170, 104, 76], [194, 132, 98], [215, 157, 116]],
                ),
                255,
            )
        } else {
            (
                palette(
                    seed,
                    x / 2,
                    y / 2,
                    &[[91, 96, 99], [108, 112, 114], [125, 127, 127]],
                ),
                255,
            )
        }
    } else if key.ends_with("block_bedrock") {
        let seam = (x + y * 3) % 7 <= 1;
        (
            if seam {
                [42, 44, 48]
            } else {
                palette(
                    seed,
                    x / 2,
                    y / 2,
                    &[[58, 60, 64], [73, 75, 79], [86, 87, 90]],
                )
            },
            255,
        )
    } else if key.ends_with("item_wooden_pickaxe")
        || key.ends_with("item_stone_pickaxe")
        || key.ends_with("item_iron_pickaxe")
    {
        let handle = (4..=13).contains(&x)
            && (3..=13).contains(&y)
            && (i32::from(x) + i32::from(y) - 17).abs() <= 1;
        if is_pickaxe_head(x, y) {
            let metal = if key.ends_with("wooden_pickaxe") {
                if y == 2 {
                    [176, 128, 76]
                } else {
                    [139, 91, 48]
                }
            } else if key.ends_with("stone_pickaxe") {
                if y == 2 {
                    [190, 197, 199]
                } else {
                    [125, 136, 143]
                }
            } else if y == 2 {
                [246, 218, 143]
            } else {
                [198, 164, 91]
            };
            (metal, 255)
        } else if handle {
            (
                if x == 7 {
                    [158, 108, 63]
                } else {
                    [103, 68, 39]
                },
                255,
            )
        } else {
            ([0, 0, 0], 0)
        }
    } else if key.ends_with("item_apple") {
        let dx = i32::from(x) - 8;
        let dy = i32::from(y) - 10;
        if (dx * dx) / 2 + dy * dy <= 27 {
            (
                if x <= 6 && y >= 8 {
                    [218, 62, 51]
                } else if fine % 9 == 0 {
                    [239, 104, 78]
                } else {
                    [183, 39, 39]
                },
                255,
            )
        } else if (5..=10).contains(&x) && (2..=4).contains(&y) {
            ([70, 146, 58], 255)
        } else if x == 8 && (5..=7).contains(&y) {
            ([104, 72, 39], 255)
        } else {
            ([0, 0, 0], 0)
        }
    } else if key.ends_with("item_bread") {
        let dx = i32::from(x) - 8;
        let dy = i32::from(y) - 9;
        if dx * dx + dy * dy * 2 <= 43 {
            (
                if y <= 6 || fine % 13 == 0 {
                    [232, 190, 118]
                } else {
                    [174, 111, 55]
                },
                255,
            )
        } else {
            ([0, 0, 0], 0)
        }
    } else if key.ends_with("item_raw_beef") || key.ends_with("item_mutton") {
        let meat = (x > 3 && x < 13 && y > 4 && y < 12)
            || ((x + y) % 5 == 0 && (4..=11).contains(&x) && (4..=11).contains(&y));
        if meat {
            (
                if fine % 7 == 0 {
                    [236, 194, 172]
                } else {
                    [159, 65, 62]
                },
                255,
            )
        } else {
            ([0, 0, 0], 0)
        }
    } else if key.ends_with("item_leather") {
        if (3..=12).contains(&x) && (3..=12).contains(&y) {
            (
                palette(
                    seed,
                    x / 3,
                    y / 3,
                    &[[112, 68, 41], [137, 86, 51], [161, 108, 67]],
                ),
                255,
            )
        } else {
            ([0, 0, 0], 0)
        }
    } else if key.ends_with("item_wool") {
        if (2..=13).contains(&x) && (2..=13).contains(&y) {
            (
                if coarse % 4 == 0 {
                    [205, 199, 182]
                } else {
                    [239, 234, 216]
                },
                255,
            )
        } else {
            ([0, 0, 0], 0)
        }
    } else if key.ends_with("item_arrow") {
        let shaft = (3..=12).contains(&x)
            && (3..=12).contains(&y)
            && (i32::from(x) - i32::from(y)).abs() <= 1;
        let tip = (8..=14).contains(&x)
            && (1..=7).contains(&y)
            && (13..=21).contains(&i32::from(x + y))
            && (i32::from(x) - 8).abs() <= i32::from(7 - y);
        let fletching = (2..=5).contains(&x) && (10..=14).contains(&y) && (x + y) % 3 == 0;
        if tip {
            ([190, 196, 202], 255)
        } else if shaft {
            ([126, 88, 53], 255)
        } else if fletching {
            ([176, 58, 52], 255)
        } else {
            ([0, 0, 0], 0)
        }
    } else if key.ends_with("item_snowball") {
        let dx = i32::from(x) - 8;
        let dy = i32::from(y) - 8;
        if dx * dx + dy * dy <= 35 {
            (
                if fine % 7 == 0 {
                    [220, 232, 241]
                } else {
                    [244, 249, 252]
                },
                255,
            )
        } else {
            ([0, 0, 0], 0)
        }
    } else if key.ends_with("item_egg") {
        let dx = i32::from(x) - 8;
        let dy = i32::from(y) - 8;
        if dx * dx * 2 + dy * dy * 3 <= 55 {
            (
                if fine % 11 == 0 {
                    [224, 215, 191]
                } else {
                    [247, 239, 216]
                },
                255,
            )
        } else {
            ([0, 0, 0], 0)
        }
    } else if key.ends_with("item_rotten_flesh") {
        if (3..=12).contains(&x) && (3..=12).contains(&y) {
            (
                if coarse % 5 == 0 {
                    [91, 105, 56]
                } else {
                    [139, 76, 66]
                },
                255,
            )
        } else {
            ([0, 0, 0], 0)
        }
    } else {
        let seed_color = texture_seed(key);
        (
            [
                72 + (seed_color & 0x7F) as u8,
                72 + ((seed_color >> 8) & 0x7F) as u8,
                72 + ((seed_color >> 16) & 0x7F) as u8,
            ],
            255,
        )
    };
    [rgb[0], rgb[1], rgb[2], alpha]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(value: &str) -> ContentKey {
        ContentKey::new(value).unwrap()
    }

    #[test]
    fn atlas_capacity_reserves_the_packed_mesh_untextured_sentinel() {
        assert_eq!(MAX_ATLAS_TILES, 255);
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
    fn built_in_material_tiles_use_coherent_palettes_and_clean_cutout_alpha() {
        let mut registry = MaterialRegistry::new();
        register_base_materials(&mut registry).unwrap();
        let atlas = registry.build_rgba_atlas();
        let pixel = |texture_name: &str, x: usize, y: usize| {
            let region = registry.atlas_region(&key(texture_name)).unwrap();
            let offset = (((usize::from(region.y) + y) * usize::from(ATLAS_PIXEL_WIDTH))
                + usize::from(region.x)
                + x)
                * 4;
            [
                atlas[offset],
                atlas[offset + 1],
                atlas[offset + 2],
                atlas[offset + 3],
            ]
        };

        let grass = pixel("rustoria:block_grass_top", 0, 0);
        let stone = pixel("rustoria:block_stone", 0, 0);
        let sand = pixel("rustoria:block_sand", 0, 0);
        assert!(grass[1] > grass[0]);
        assert!(stone[0].abs_diff(stone[1]) < 35);
        assert!(sand[0] > grass[0]);
        let leaves = registry
            .atlas_region(&key("rustoria:block_leaves"))
            .unwrap();
        let leaves_alpha: Vec<u8> = (0..usize::from(leaves.height))
            .flat_map(|y| (0..usize::from(leaves.width)).map(move |x| (x, y)))
            .map(|(x, y)| pixel("rustoria:block_leaves", x, y)[3])
            .collect();
        assert!(leaves_alpha.contains(&0));
        assert!(leaves_alpha.contains(&255));
        assert_eq!(pixel("rustoria:item_apple", 0, 0)[3], 0);
        assert_eq!(pixel("rustoria:item_apple", 8, 10)[3], 255);
        assert_eq!(pixel("rustoria:item_arrow", 10, 4)[3], 255);
        assert_eq!(pixel("rustoria:item_snowball", 8, 8)[3], 255);
        assert_eq!(pixel("rustoria:item_egg", 8, 8)[3], 255);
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
