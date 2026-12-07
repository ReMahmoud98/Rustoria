/// Compact block identifier. Zero is reserved for air.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[repr(transparent)]
pub struct Block(pub u16);

impl Block {
    pub const AIR: Self = Self(0);
    pub const STONE: Self = Self(1);
    pub const DIRT: Self = Self(2);
    pub const GRASS: Self = Self(3);
    pub const OAK_LOG: Self = Self(4);
    pub const OAK_LEAVES: Self = Self(5);

    pub const fn is_air(self) -> bool {
        self.0 == 0
    }
}
