//! Stable world-dimension definitions for the built-in three-realm game.

#![forbid(unsafe_code)]

use crate::ContentKey;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum DimensionId {
    Overworld,
    Nether,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DimensionDefinition {
    pub id: DimensionId,
    pub coordinate_scale_milli: u32,
    pub ambient_light_milli: u16,
    pub has_skylight: bool,
    pub beds_work: bool,
    pub natural_respawn: bool,
    pub ceiling: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DimensionRegistryError {
    DuplicateDimension,
    InvalidCoordinateScale,
    InvalidAmbientLight,
}

#[derive(Default)]
pub struct DimensionRegistry {
    dimensions: BTreeMap<ContentKey, DimensionDefinition>,
}

impl DimensionRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &mut self,
        key: ContentKey,
        definition: DimensionDefinition,
    ) -> Result<(), DimensionRegistryError> {
        if definition.coordinate_scale_milli == 0 || definition.coordinate_scale_milli > 1_000_000 {
            return Err(DimensionRegistryError::InvalidCoordinateScale);
        }
        if definition.ambient_light_milli > 1_000 {
            return Err(DimensionRegistryError::InvalidAmbientLight);
        }
        if self.dimensions.contains_key(&key) {
            return Err(DimensionRegistryError::DuplicateDimension);
        }
        self.dimensions.insert(key, definition);
        Ok(())
    }

    pub fn get(&self, key: &ContentKey) -> Option<&DimensionDefinition> {
        self.dimensions.get(key)
    }

    pub fn entries(&self) -> impl Iterator<Item = (&ContentKey, &DimensionDefinition)> {
        self.dimensions.iter()
    }

    pub fn len(&self) -> usize {
        self.dimensions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.dimensions.is_empty()
    }
}

pub fn register_base_game_dimensions(
    registry: &mut DimensionRegistry,
) -> Result<(), DimensionRegistryError> {
    let definitions = [
        (
            "overworld",
            DimensionId::Overworld,
            1_000,
            1_000,
            true,
            true,
            true,
            false,
        ),
        (
            "nether",
            DimensionId::Nether,
            8_000,
            100,
            false,
            false,
            false,
            true,
        ),
        (
            "end",
            DimensionId::End,
            1_000,
            0,
            false,
            false,
            false,
            false,
        ),
    ];
    for &(
        name,
        id,
        coordinate_scale_milli,
        ambient_light_milli,
        has_skylight,
        beds_work,
        natural_respawn,
        ceiling,
    ) in &definitions
    {
        registry.register(
            key(name),
            DimensionDefinition {
                id,
                coordinate_scale_milli,
                ambient_light_milli,
                has_skylight,
                beds_work,
                natural_respawn,
                ceiling,
            },
        )?;
    }
    Ok(())
}

fn key(name: &str) -> ContentKey {
    ContentKey::new(format!("rustoria:{name}")).expect("static dimension keys are valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_three_realms_have_distinct_stable_rules() {
        let mut registry = DimensionRegistry::new();
        register_base_game_dimensions(&mut registry).unwrap();
        assert_eq!(registry.len(), 3);
        let overworld = registry.get(&key("overworld")).unwrap();
        let nether = registry.get(&key("nether")).unwrap();
        let end = registry.get(&key("end")).unwrap();
        assert!(overworld.has_skylight && overworld.beds_work && overworld.natural_respawn);
        assert_eq!(nether.coordinate_scale_milli, 8_000);
        assert!(!nether.has_skylight && !nether.beds_work && nether.ceiling);
        assert!(!end.has_skylight && !end.natural_respawn);
    }
}
