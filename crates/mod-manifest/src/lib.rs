//! Validated metadata model for Rustoria's own mod package format.
//!
//! The bounded binary manifest codec validates metadata before registration.
//! Package signatures, archive extraction, and runtime sandboxing remain separate
//! trust boundaries; never load a library based only on an untrusted filename.

#![forbid(unsafe_code)]

use rustoria_mod_api::{ModApiVersion, ModCapabilities};

pub const MANIFEST_FORMAT_VERSION: u16 = 2;
pub const MAX_ID_LENGTH: usize = 64;
pub const MAX_NAME_LENGTH: usize = 96;
pub const MAX_VERSION_LENGTH: usize = 32;
pub const MAX_TARGET_LENGTH: usize = 48;
pub const MAX_LIBRARY_PATH_LENGTH: usize = 160;
pub const MAX_DEPENDENCIES: usize = 128;
pub const MAX_MANIFEST_BYTES: usize = 16 * 1024;
const MAGIC: &[u8; 4] = b"RSMF";
const LEGACY_HEADER_SIZE: usize = 4 + 2 + 5 + 4 + 2;
const HEADER_SIZE: usize = LEGACY_HEADER_SIZE + 4;
const CHECKSUM_SIZE: usize = 4;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub minecraft_target: String,
    pub api: ModApiVersion,
    pub library: String,
    pub dependencies: Vec<String>,
    /// Host permissions requested by this package; no request is auto-granted.
    pub requested_capabilities: ModCapabilities,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManifestError {
    EmptyField,
    FieldTooLong,
    InvalidId,
    InvalidDependencyId,
    SelfDependency,
    InvalidLibraryPath,
    InvalidTarget,
    TooManyDependencies,
    DuplicateDependency,
    InvalidLength,
    InvalidMagic,
    UnsupportedVersion,
    InvalidChecksum,
    InvalidEncoding,
    UnknownCapability,
}

impl ModManifest {
    /// Encodes a bounded deterministic manifest record for a Rustoria mod package.
    pub fn to_bytes(&self) -> Result<Vec<u8>, ManifestError> {
        self.validate()?;
        let mut bytes = Vec::with_capacity(HEADER_SIZE + 512 + CHECKSUM_SIZE);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&MANIFEST_FORMAT_VERSION.to_le_bytes());
        for field in [
            self.id.as_bytes(),
            self.name.as_bytes(),
            self.version.as_bytes(),
            self.minecraft_target.as_bytes(),
            self.library.as_bytes(),
        ] {
            bytes.push(u8::try_from(field.len()).map_err(|_| ManifestError::FieldTooLong)?);
        }
        bytes.extend_from_slice(&self.api.major.to_le_bytes());
        bytes.extend_from_slice(&self.api.minor.to_le_bytes());
        bytes.extend_from_slice(
            &u16::try_from(self.dependencies.len())
                .map_err(|_| ManifestError::TooManyDependencies)?
                .to_le_bytes(),
        );
        bytes.extend_from_slice(&self.requested_capabilities.bits().to_le_bytes());
        for field in [
            self.id.as_bytes(),
            self.name.as_bytes(),
            self.version.as_bytes(),
            self.minecraft_target.as_bytes(),
            self.library.as_bytes(),
        ] {
            bytes.extend_from_slice(field);
        }
        for dependency in &self.dependencies {
            bytes.push(dependency.len() as u8);
            bytes.extend_from_slice(dependency.as_bytes());
        }
        let checksum = checksum32(&bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(ManifestError::InvalidLength);
        }
        Ok(bytes)
    }

    /// Decodes a bounded manifest and runs the same path/identifier checks used
    /// by registration. No package library is opened during metadata decoding.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ManifestError> {
        if bytes.len() < LEGACY_HEADER_SIZE + CHECKSUM_SIZE || bytes.len() > MAX_MANIFEST_BYTES {
            return Err(ManifestError::InvalidLength);
        }
        if &bytes[..4] != MAGIC {
            return Err(ManifestError::InvalidMagic);
        }
        let version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if version != 1 && version != MANIFEST_FORMAT_VERSION {
            return Err(ManifestError::UnsupportedVersion);
        }
        let payload_end = bytes.len() - CHECKSUM_SIZE;
        let stored = u32::from_le_bytes(
            bytes[payload_end..]
                .try_into()
                .map_err(|_| ManifestError::InvalidLength)?,
        );
        if checksum32(&bytes[..payload_end]) != stored {
            return Err(ManifestError::InvalidChecksum);
        }

        let lengths = [bytes[6], bytes[7], bytes[8], bytes[9], bytes[10]];
        let api = ModApiVersion {
            major: u16::from_le_bytes([bytes[11], bytes[12]]),
            minor: u16::from_le_bytes([bytes[13], bytes[14]]),
        };
        let dependency_count = u16::from_le_bytes([bytes[15], bytes[16]]) as usize;
        let requested_capabilities = if version == 1 {
            ModCapabilities::NONE
        } else {
            let bits = u32::from_le_bytes(
                bytes[17..21]
                    .try_into()
                    .map_err(|_| ManifestError::InvalidLength)?,
            );
            ModCapabilities::from_bits(bits).ok_or(ManifestError::UnknownCapability)?
        };
        if dependency_count > MAX_DEPENDENCIES {
            return Err(ManifestError::TooManyDependencies);
        }
        let mut cursor = if version == 1 {
            LEGACY_HEADER_SIZE
        } else {
            HEADER_SIZE
        };
        let mut fields = Vec::with_capacity(5);
        for length in lengths {
            let end = cursor
                .checked_add(length as usize)
                .filter(|end| *end <= payload_end)
                .ok_or(ManifestError::InvalidLength)?;
            fields.push(
                std::str::from_utf8(&bytes[cursor..end])
                    .map_err(|_| ManifestError::InvalidEncoding)?
                    .to_owned(),
            );
            cursor = end;
        }

        let mut dependencies = Vec::with_capacity(dependency_count);
        for _ in 0..dependency_count {
            let length = *bytes.get(cursor).ok_or(ManifestError::InvalidLength)? as usize;
            cursor += 1;
            let end = cursor
                .checked_add(length)
                .filter(|end| *end <= payload_end)
                .ok_or(ManifestError::InvalidLength)?;
            dependencies.push(
                std::str::from_utf8(&bytes[cursor..end])
                    .map_err(|_| ManifestError::InvalidEncoding)?
                    .to_owned(),
            );
            cursor = end;
        }
        if cursor != payload_end {
            return Err(ManifestError::InvalidLength);
        }

        let manifest = Self {
            id: fields.remove(0),
            name: fields.remove(0),
            version: fields.remove(0),
            minecraft_target: fields.remove(0),
            library: fields.remove(0),
            api,
            dependencies,
            requested_capabilities,
        };
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), ManifestError> {
        if self.id.is_empty()
            || self.name.is_empty()
            || self.version.is_empty()
            || self.minecraft_target.is_empty()
            || self.library.is_empty()
        {
            return Err(ManifestError::EmptyField);
        }
        if self.id.len() > MAX_ID_LENGTH
            || self.name.len() > MAX_NAME_LENGTH
            || self.version.len() > MAX_VERSION_LENGTH
            || self.minecraft_target.len() > MAX_TARGET_LENGTH
            || self.library.len() > MAX_LIBRARY_PATH_LENGTH
        {
            return Err(ManifestError::FieldTooLong);
        }
        if !is_valid_id(&self.id) {
            return Err(ManifestError::InvalidId);
        }
        if self.minecraft_target != "rustoria-voxel-1" {
            return Err(ManifestError::InvalidTarget);
        }
        let path = self.library.as_str();
        if path.starts_with('/')
            || path.contains('\\')
            || !path.ends_with(".wasm")
            || path.split('/').any(|part| {
                part.is_empty()
                    || part == "."
                    || part == ".."
                    || part.starts_with('.')
                    || !part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
            })
        {
            return Err(ManifestError::InvalidLibraryPath);
        }
        if self.dependencies.len() > MAX_DEPENDENCIES {
            return Err(ManifestError::TooManyDependencies);
        }
        for (i, dep) in self.dependencies.iter().enumerate() {
            if !is_valid_id(dep) {
                return Err(ManifestError::InvalidDependencyId);
            }
            if dep == &self.id {
                return Err(ManifestError::SelfDependency);
            }
            if self.dependencies[..i].iter().any(|prior| prior == dep) {
                return Err(ManifestError::DuplicateDependency);
            }
        }
        Ok(())
    }
}

fn checksum32(bytes: &[u8]) -> u32 {
    let mut hash = 0x811c9dc5u32;
    for byte in bytes {
        hash ^= *byte as u32;
        hash = hash.wrapping_mul(0x01000193);
    }
    hash
}

fn is_valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_ID_LENGTH
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid() -> ModManifest {
        ModManifest {
            id: "sample_mod".into(),
            name: "Sample Mod".into(),
            version: "0.1.0".into(),
            minecraft_target: "rustoria-voxel-1".into(),
            api: ModApiVersion::CURRENT,
            library: "bin/sample_mod.wasm".into(),
            dependencies: vec![],
            requested_capabilities: ModCapabilities::NONE,
        }
    }

    #[test]
    fn manifest_binary_round_trip_is_deterministic() {
        let mut manifest = valid();
        manifest.dependencies = vec!["base".into(), "library".into()];
        let first = manifest.to_bytes().unwrap();
        let second = manifest.to_bytes().unwrap();
        assert_eq!(first, second);
        assert_eq!(ModManifest::from_bytes(&first), Ok(manifest));
    }

    #[test]
    fn manifest_binary_decoder_rejects_corruption_and_trailing_bytes() {
        let mut bytes = valid().to_bytes().unwrap();
        bytes[8] ^= 1;
        assert_eq!(
            ModManifest::from_bytes(&bytes),
            Err(ManifestError::InvalidChecksum)
        );

        let mut bytes = valid().to_bytes().unwrap();
        bytes.push(0);
        let payload_end = bytes.len() - CHECKSUM_SIZE;
        let checksum = checksum32(&bytes[..payload_end]);
        bytes[payload_end..].copy_from_slice(&checksum.to_le_bytes());
        assert_eq!(
            ModManifest::from_bytes(&bytes),
            Err(ManifestError::InvalidLength)
        );
    }

    #[test]
    fn v1_manifests_remain_readable_with_no_implicit_permissions() {
        let mut bytes = valid().to_bytes().unwrap();
        bytes.drain(17..21);
        bytes[4..6].copy_from_slice(&1u16.to_le_bytes());
        let payload_end = bytes.len() - CHECKSUM_SIZE;
        let checksum = checksum32(&bytes[..payload_end]);
        bytes[payload_end..].copy_from_slice(&checksum.to_le_bytes());
        let decoded = ModManifest::from_bytes(&bytes).unwrap();
        assert_eq!(decoded.requested_capabilities, ModCapabilities::NONE);
    }

    #[test]
    fn v2_round_trip_preserves_requested_capabilities() {
        let mut manifest = valid();
        manifest.requested_capabilities =
            ModCapabilities::WORLD_READ.union(ModCapabilities::CONTENT_REGISTER);
        let decoded = ModManifest::from_bytes(&manifest.to_bytes().unwrap()).unwrap();
        assert_eq!(decoded, manifest);
    }

    #[test]
    fn accepts_a_safe_wasm_package_path() {
        assert_eq!(valid().validate(), Ok(()));
    }

    #[test]
    fn rejects_path_traversal() {
        let mut m = valid();
        m.library = "../outside.wasm".into();
        assert_eq!(m.validate(), Err(ManifestError::InvalidLibraryPath));
    }

    #[test]
    fn rejects_absolute_and_platform_specific_library_paths() {
        let mut m = valid();
        for path in [
            "/mods/sample.wasm",
            "C:/mods/sample.wasm",
            "mods\\sample.wasm",
        ] {
            m.library = path.into();
            assert_eq!(m.validate(), Err(ManifestError::InvalidLibraryPath));
        }
    }

    #[test]
    fn rejects_dot_segments_and_empty_library_path_segments() {
        let mut m = valid();
        for path in [
            "mods/./sample.wasm",
            "mods/../sample.wasm",
            "mods//sample.wasm",
            "./sample.wasm",
        ] {
            m.library = path.into();
            assert_eq!(m.validate(), Err(ManifestError::InvalidLibraryPath));
        }
    }

    #[test]
    fn rejects_self_dependency() {
        let mut m = valid();
        m.dependencies = vec![m.id.clone()];
        assert_eq!(m.validate(), Err(ManifestError::SelfDependency));
    }

    #[test]
    fn rejects_too_many_dependencies() {
        let mut m = valid();
        m.dependencies = (0..=MAX_DEPENDENCIES)
            .map(|index| format!("dependency_{index}"))
            .collect();
        assert_eq!(m.validate(), Err(ManifestError::TooManyDependencies));
    }

    #[test]
    fn rejects_oversized_version_field() {
        let mut m = valid();
        m.version = "v".repeat(MAX_VERSION_LENGTH + 1);
        assert_eq!(m.validate(), Err(ManifestError::FieldTooLong));
    }

    #[test]
    fn rejects_duplicate_dependencies() {
        let mut m = valid();
        m.dependencies = vec!["core".into(), "core".into()];
        assert_eq!(m.validate(), Err(ManifestError::DuplicateDependency));
    }

    #[test]
    fn rejects_invalid_dependency_ids() {
        let mut m = valid();
        m.dependencies = vec!["../outside".into()];
        assert_eq!(m.validate(), Err(ManifestError::InvalidDependencyId));
    }

    #[test]
    fn rejects_overlong_dependency_ids() {
        let mut m = valid();
        m.dependencies = vec!["a".repeat(MAX_ID_LENGTH + 1)];
        assert_eq!(m.validate(), Err(ManifestError::InvalidDependencyId));
    }
}
