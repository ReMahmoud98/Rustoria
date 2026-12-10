/// Compact block identifier. Zero is reserved for air.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[repr(transparent)]
pub struct Block(pub u16);

impl Block {
    pub const AIR: Self = Self(0);
    pub const STONE: Self = Self(1);
    pub const DIRT: Self = Self(2);
    pub const GRASS: Self = Self(3);
    // Preserve the original persisted oak IDs; new built-ins use unused IDs.
    pub const OAK_LOG: Self = Self(4);
    pub const OAK_LEAVES: Self = Self(5);
    pub const LOG: Self = Self::OAK_LOG;
    pub const LEAVES: Self = Self::OAK_LEAVES;
    pub const BEDROCK: Self = Self(6);
    pub const SAND: Self = Self(7);
    pub const COAL_ORE: Self = Self(8);
    pub const IRON_ORE: Self = Self(9);
    pub const COPPER_ORE: Self = Self(10);
    pub const GOLD_ORE: Self = Self(11);
    pub const SPRUCE_LOG: Self = Self(14);
    pub const SPRUCE_LEAVES: Self = Self(15);
    pub const ACACIA_LOG: Self = Self(16);
    pub const ACACIA_LEAVES: Self = Self(17);

    pub const fn is_air(self) -> bool {
        self.0 == 0
    }
}
