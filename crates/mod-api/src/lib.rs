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
    fn api_version_requires_same_major_and_sufficient_minor() {
        assert!(ModApiVersion::CURRENT.is_compatible_with(ModApiVersion { major: 1, minor: 0 }));
        assert!(!ModApiVersion::CURRENT.is_compatible_with(ModApiVersion { major: 2, minor: 0 }));
        assert!(!ModApiVersion::CURRENT.is_compatible_with(ModApiVersion { major: 1, minor: 1 }));
    }
}
