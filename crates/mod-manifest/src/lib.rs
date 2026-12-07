//! Validated metadata model for Rustoria's own mod package format.
//!
//! Parsing and signature verification are deliberately separate follow-up
//! layers. Never load a library based only on an untrusted filename.

#![forbid(unsafe_code)]

use rustoria_mod_api::ModApiVersion;

pub const MANIFEST_FORMAT_VERSION: u16 = 1;
pub const MAX_ID_LENGTH: usize = 64;
pub const MAX_NAME_LENGTH: usize = 96;
pub const MAX_VERSION_LENGTH: usize = 32;
pub const MAX_TARGET_LENGTH: usize = 48;
pub const MAX_LIBRARY_PATH_LENGTH: usize = 160;
pub const MAX_DEPENDENCIES: usize = 128;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub minecraft_target: String,
    pub api: ModApiVersion,
    pub library: String,
    pub dependencies: Vec<String>,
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
}

impl ModManifest {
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
        }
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
