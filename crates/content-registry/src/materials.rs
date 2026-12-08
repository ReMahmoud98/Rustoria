//! Deterministic block materials and texture-atlas metadata.
//! Pixel assets are supplied by the original asset pipeline; this crate
//! only validates identifiers and computes stable atlas coordinates.

#![forbid(unsafe_code)]

use crate::ContentKey;
use std::collections::BTreeMap;

pub const TEXTURE_TILE_SIZE: u16 = 16;
pub const ATLAS_COLUMNS: u16 = 64;
pub const MAX_ATLAS_TILES: usize = 4096;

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
        [self.x as f32 / 1024.0, self.y as f32 / 1024.0]
    }
    pub fn uv_max(self) -> [f32; 2] {
        [
            (self.x + self.width) as f32 / 1024.0,
            (self.y + self.height) as f32 / 1024.0,
        ]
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
