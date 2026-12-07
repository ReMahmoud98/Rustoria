//! Stable, host-agnostic API surface shared by Rustoria and native mod crates.
//!
//! This is an initial contract layer, not yet a game integration. Game-facing
//! handles are intentionally opaque until the voxel runtime owns their lifetime.

#![forbid(unsafe_code)]

use core::fmt;

pub const MOD_API_MAJOR: u16 = 1;
pub const MOD_API_MINOR: u16 = 0;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct ModId(&'static str);

impl ModId {
    pub const fn new(value: &'static str) -> Self {
        Self(value)
    }
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModPhase {
    PreInit,
    Init,
    PostInit,
    WorldLoaded,
    WorldUnloaded,
    Shutdown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModError {
    InvalidState,
    UnsupportedApi,
    RegistrationRejected,
}

impl fmt::Display for ModError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ModError {}

/// Explicit host capabilities a mod may request. All permissions default to denied.
///
/// The bit assignments are part of the manifest/API contract; do not reuse them.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub struct ModCapabilities(u32);

impl ModCapabilities {
    pub const NONE: Self = Self(0);
    pub const WORLD_READ: Self = Self(1 << 0);
    pub const WORLD_EDIT: Self = Self(1 << 1);
    pub const CONTENT_REGISTER: Self = Self(1 << 2);
    pub const INVENTORY_READ: Self = Self(1 << 3);
    pub const INVENTORY_EDIT: Self = Self(1 << 4);
    pub const STORAGE_READ: Self = Self(1 << 5);
    pub const STORAGE_WRITE: Self = Self(1 << 6);
    pub const RANDOM: Self = Self(1 << 7);
    pub const LOG: Self = Self(1 << 8);
    pub const GAME_STATE_READ: Self = Self(1 << 9);
    pub const KNOWN_BITS: u32 = (1 << 10) - 1;

    pub const fn bits(self) -> u32 {
        self.0
    }
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
    pub const fn is_subset_of(self, other: Self) -> bool {
        other.contains(self)
    }
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
    pub const fn from_bits(bits: u32) -> Option<Self> {
        if bits & !Self::KNOWN_BITS == 0 {
            Some(Self(bits))
        } else {
            None
        }
    }
}

/// Lifecycle contract for a mod hosted by the Rustoria runtime.
pub trait RustoriaMod {
    fn id(&self) -> ModId;
    fn on_phase(&mut self, phase: ModPhase) -> Result<(), ModError>;
}

/// Versioned API information exposed to a mod runtime.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModApiVersion {
    pub major: u16,
    pub minor: u16,
}

impl ModApiVersion {
    pub const CURRENT: Self = Self {
        major: MOD_API_MAJOR,
        minor: MOD_API_MINOR,
    };

    pub const fn is_compatible_with(self, required: Self) -> bool {
        self.major == required.major && self.minor >= required.minor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_reject_unknown_bits_and_support_safe_intersection() {
        let requested = ModCapabilities::WORLD_READ.union(ModCapabilities::LOG);
        let granted = requested.intersection(ModCapabilities::LOG);
        assert!(requested.contains(granted));
        assert!(granted.is_subset_of(requested));
        assert_eq!(granted, ModCapabilities::LOG);
        assert_eq!(ModCapabilities::from_bits(1 << 31), None);
        assert_eq!(ModCapabilities::from_bits(0), Some(ModCapabilities::NONE));
    }

    #[test]
    fn api_version_requires_same_major_and_sufficient_minor() {
        assert!(ModApiVersion::CURRENT.is_compatible_with(ModApiVersion { major: 1, minor: 0 }));
        assert!(!ModApiVersion::CURRENT.is_compatible_with(ModApiVersion { major: 2, minor: 0 }));
        assert!(!ModApiVersion::CURRENT.is_compatible_with(ModApiVersion { major: 1, minor: 1 }));
    }
}
