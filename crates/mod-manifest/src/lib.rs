//! Validated metadata model for Rustoria's own mod package format.
//!
//! Parsing and signature verification are deliberately separate follow-up
//! layers. Never load a library based only on an untrusted filename.

#![forbid(unsafe_code)]

use rustoria_mod_api::ModApiVersion;

pub const MANIFEST_FORMAT_VERSION: u16 = 1;
pub const MAX_ID_LENGTH: usize = 64;
pub const MAX_NAME_LENGTH: usize = 96;
pub const MAX_LIBRARY_PATH_LENGTH: usize = 160;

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
            || path.contains("..")
            || path.contains('\\')
            || !path.ends_with(".wasm")
            || path.split('/').any(|part| part.is_empty())
        {
            return Err(ManifestError::InvalidLibraryPath);
        }
        if self.dependencies.len() > 128 {
            return Err(ManifestError::TooManyDependencies);
        }
        for (i, dep) in self.dependencies.iter().enumerate() {
            if !is_valid_id(dep) {
                return Err(ManifestError::InvalidDependencyId);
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
