//! Deterministic mod registry and lifecycle coordinator.
//!
//! The first milestone validates package metadata and dependency ordering.
//! WASM execution, game hooks, permissions, and Android sandbox limits are
//! intentionally not claimed until their runtime is selected and tested.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use rustoria_mod_api::{ModApiVersion, ModCapabilities, ModError, ModPhase, RustoriaMod};
use rustoria_mod_manifest::{ManifestError, ModManifest};

pub mod wasm_policy;
pub use wasm_policy::{
    validate_wasm_module, validate_wasm_module_with_capabilities, WasmModulePolicy, WasmPolicyError,
};

pub const MAX_REGISTERED_MODS: usize = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoaderError {
    InvalidManifest(ManifestError),
    InvalidWasm(WasmPolicyError),
    DuplicateMod,
    TooManyMods,
    UnknownModInstance,
    DuplicateModInstance,
    MissingModInstance,
    MissingDependency,
    DependencyCycle,
    ApiMismatch,
    ModCallback(ModError),
    UnknownMod,
    CapabilityNotRequested,
}

#[derive(Default)]
pub struct ModRegistry {
    manifests: BTreeMap<String, ModManifest>,
}

impl ModRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses and registers a bounded binary package manifest.
    /// Validates a manifest and its supplied WASM library before registry admission.
    ///
    /// Archive extraction and signature verification are intentionally outside
    /// this method; callers must supply the library bytes selected by the manifest.
    pub fn register_package(
        &mut self,
        manifest_bytes: &[u8],
        library_bytes: &[u8],
    ) -> Result<WasmModulePolicy, LoaderError> {
        let manifest =
            ModManifest::from_bytes(manifest_bytes).map_err(LoaderError::InvalidManifest)?;
        let policy =
            validate_wasm_module_with_capabilities(library_bytes, manifest.requested_capabilities)
                .map_err(LoaderError::InvalidWasm)?;
        self.register_manifest(manifest)?;
        Ok(policy)
    }

    /// Applies the WASM import/memory policy to a module owned by a registered manifest.
    ///
    /// This validates the module envelope and host boundary only; it does not
    /// execute code or replace validation by a real WASM engine.
    pub fn validate_module_binary(
        &self,
        mod_id: &str,
        bytes: &[u8],
    ) -> Result<WasmModulePolicy, LoaderError> {
        if !self.manifests.contains_key(mod_id) {
            return Err(LoaderError::UnknownModInstance);
        }
        let manifest = self
            .manifests
            .get(mod_id)
            .ok_or(LoaderError::UnknownModInstance)?;
        validate_wasm_module_with_capabilities(bytes, manifest.requested_capabilities)
            .map_err(LoaderError::InvalidWasm)
    }

    pub fn register_manifest_bytes(&mut self, bytes: &[u8]) -> Result<(), LoaderError> {
        let manifest = ModManifest::from_bytes(bytes).map_err(LoaderError::InvalidManifest)?;
        self.register_manifest(manifest)
    }

    pub fn register_manifest(&mut self, manifest: ModManifest) -> Result<(), LoaderError> {
        manifest.validate().map_err(LoaderError::InvalidManifest)?;
        if manifest.api.major != ModApiVersion::CURRENT.major
            || manifest.api.minor > ModApiVersion::CURRENT.minor
        {
            return Err(LoaderError::ApiMismatch);
        }
        if self.manifests.contains_key(&manifest.id) {
            return Err(LoaderError::DuplicateMod);
        }
        if self.manifests.len() >= MAX_REGISTERED_MODS {
            return Err(LoaderError::TooManyMods);
        }
        self.manifests.insert(manifest.id.clone(), manifest);
        Ok(())
    }

    /// Returns the package's declared permission request without granting it.
    pub fn requested_capabilities(&self, mod_id: &str) -> Result<ModCapabilities, LoaderError> {
        self.manifests
            .get(mod_id)
            .map(|manifest| manifest.requested_capabilities)
            .ok_or(LoaderError::UnknownMod)
    }

    /// Resolves effective permissions as the intersection of package requests
    /// and the user's/platform's explicit grants. Unrequested permissions can
    /// never be introduced by a caller-provided grant set.
    pub fn resolve_capabilities(
        &self,
        mod_id: &str,
        granted: ModCapabilities,
    ) -> Result<ModCapabilities, LoaderError> {
        let requested = self.requested_capabilities(mod_id)?;
        if !granted.is_subset_of(requested) {
            return Err(LoaderError::CapabilityNotRequested);
        }
        Ok(requested.intersection(granted))
    }

    pub fn manifests(&self) -> impl Iterator<Item = &ModManifest> {
        self.manifests.values()
    }

    /// Verifies that every runtime instance is declared exactly once.
    ///
    /// This check is intended to run before lifecycle callbacks are dispatched,
    /// so a package cannot execute under an undeclared or duplicate identity.
    pub fn validate_instances(&self, mods: &[&dyn RustoriaMod]) -> Result<(), LoaderError> {
        let mut seen = BTreeSet::new();
        for game_mod in mods {
            let id = game_mod.id().as_str();
            if !self.manifests.contains_key(id) {
                return Err(LoaderError::UnknownModInstance);
            }
            if !seen.insert(id) {
                return Err(LoaderError::DuplicateModInstance);
            }
        }
        if self.manifests.keys().any(|id| !seen.contains(id.as_str())) {
            return Err(LoaderError::MissingModInstance);
        }
        Ok(())
    }

    /// Dispatches a lifecycle phase in deterministic dependency-first order.
    ///
    /// The supplied instances must match the registered manifests exactly:
    /// unknown, duplicate, or absent runtime instances are rejected before
    /// the first callback runs.
    pub fn dispatch_registered_phase(
        &self,
        mods: &mut [&mut dyn RustoriaMod],
        phase: ModPhase,
    ) -> Result<(), LoaderError> {
        let identities: Vec<&dyn RustoriaMod> = mods
            .iter()
            .map(|game_mod| &**game_mod as &dyn RustoriaMod)
            .collect();
        self.validate_instances(&identities)?;

        for id in self.dependency_order()? {
            let index = mods
                .iter()
                .position(|game_mod| game_mod.id().as_str() == id)
                .ok_or(LoaderError::MissingModInstance)?;
            mods[index]
                .on_phase(phase)
                .map_err(LoaderError::ModCallback)?;
        }
        Ok(())
    }

    /// Returns a deterministic dependency-first order or a precise graph error.
    pub fn dependency_order(&self) -> Result<Vec<String>, LoaderError> {
        let mut done = BTreeSet::new();
        let mut active = BTreeSet::new();
        let mut ordered = Vec::with_capacity(self.manifests.len());
        for id in self.manifests.keys() {
            self.visit(id, &mut active, &mut done, &mut ordered)?;
        }
        Ok(ordered)
    }

    fn visit(
        &self,
        id: &str,
        active: &mut BTreeSet<String>,
        done: &mut BTreeSet<String>,
        ordered: &mut Vec<String>,
    ) -> Result<(), LoaderError> {
        if done.contains(id) {
            return Ok(());
        }
        if !active.insert(id.to_owned()) {
            return Err(LoaderError::DependencyCycle);
        }
        let manifest = self
            .manifests
            .get(id)
            .ok_or(LoaderError::MissingDependency)?;
        for dependency in &manifest.dependencies {
            if !self.manifests.contains_key(dependency) {
                return Err(LoaderError::MissingDependency);
            }
            self.visit(dependency, active, done, ordered)?;
        }
        active.remove(id);
        done.insert(id.to_owned());
        ordered.push(id.to_owned());
        Ok(())
    }
}

/// Dispatches through the registry's validated dependency order.
///
/// Keeping the registry in this entry point prevents callers from bypassing
/// manifest identity checks or invoking a mod before its dependencies.
pub fn dispatch_phase(
    registry: &ModRegistry,
    mods: &mut [&mut dyn RustoriaMod],
    phase: ModPhase,
) -> Result<(), LoaderError> {
    registry.dispatch_registered_phase(mods, phase)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustoria_mod_api::ModApiVersion;

    fn manifest(id: &str, dependencies: &[&str]) -> ModManifest {
        ModManifest {
            id: id.into(),
            name: id.into(),
            version: "1.0.0".into(),
            minecraft_target: "rustoria-voxel-1".into(),
            api: ModApiVersion::CURRENT,
            library: format!("mods/{id}.wasm"),
            dependencies: dependencies.iter().map(|s| (*s).into()).collect(),
            requested_capabilities: ModCapabilities::NONE,
        }
    }

    struct TestMod(
        &'static str,
        Option<std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>>,
    );

    impl RustoriaMod for TestMod {
        fn id(&self) -> rustoria_mod_api::ModId {
            rustoria_mod_api::ModId::new(self.0)
        }

        fn on_phase(&mut self, _phase: ModPhase) -> Result<(), ModError> {
            if let Some(order) = &self.1 {
                order.borrow_mut().push(self.0);
            }
            Ok(())
        }
    }

    #[test]
    fn mod_permissions_default_to_denied_and_require_explicit_requested_grants() {
        let mut registry = ModRegistry::new();
        let mut package = manifest("builder", &[]);
        package.requested_capabilities =
            ModCapabilities::WORLD_READ.union(ModCapabilities::CONTENT_REGISTER);
        registry.register_manifest(package).unwrap();

        assert_eq!(
            registry.requested_capabilities("builder").unwrap(),
            ModCapabilities::WORLD_READ.union(ModCapabilities::CONTENT_REGISTER)
        );
        assert_eq!(
            registry.resolve_capabilities("builder", ModCapabilities::NONE),
            Ok(ModCapabilities::NONE)
        );
        assert_eq!(
            registry.resolve_capabilities("builder", ModCapabilities::WORLD_READ),
            Ok(ModCapabilities::WORLD_READ)
        );
        assert_eq!(
            registry.resolve_capabilities("builder", ModCapabilities::STORAGE_WRITE),
            Err(LoaderError::CapabilityNotRequested)
        );
        assert_eq!(
            registry.resolve_capabilities("missing", ModCapabilities::NONE),
            Err(LoaderError::UnknownMod)
        );
    }

    #[test]
    fn package_registration_validates_module_before_admission() {
        let mut registry = ModRegistry::new();
        let mut package = manifest("base", &[]);
        package.requested_capabilities = ModCapabilities::LOG;
        let manifest_bytes = package.to_bytes().unwrap();
        let invalid_library = b"not-wasm";
        assert!(matches!(
            registry.register_package(&manifest_bytes, invalid_library),
            Err(LoaderError::InvalidWasm(WasmPolicyError::InvalidHeader))
        ));
        assert_eq!(registry.manifests().count(), 0);

        let valid_library = b"\0asm\x01\0\0\0";
        let policy = registry
            .register_package(&manifest_bytes, valid_library)
            .unwrap();
        assert_eq!(policy.function_imports, 0);
        assert_eq!(registry.manifests().count(), 1);
    }

    #[test]
    fn wasm_imports_must_be_declared_by_the_package_manifest() {
        let import_log = [
            b"\\0asm\\x01\\0\\0\\0".as_slice(),
            &[
                2, 16, 1, 8, b'r', b'u', b's', b't', b'o', b'r', b'i', b'a', 3, b'l', b'o', b'g',
                0, 0,
            ],
        ]
        .concat();
        let mut denied = ModRegistry::new();
        denied.register_manifest(manifest("silent", &[])).unwrap();
        assert_eq!(
            denied.validate_module_binary("silent", &import_log),
            Err(LoaderError::InvalidWasm(
                WasmPolicyError::CapabilityRequired
            ))
        );

        let mut allowed = ModRegistry::new();
        let mut package = manifest("logger", &[]);
        package.requested_capabilities = ModCapabilities::LOG;
        allowed.register_manifest(package).unwrap();
        assert_eq!(
            allowed
                .validate_module_binary("logger", &import_log)
                .unwrap()
                .function_imports,
            1
        );
    }

    #[test]
    fn module_binary_policy_requires_registered_mod_identity() {
        let registry = ModRegistry::new();
        assert_eq!(
            registry.validate_module_binary("unregistered", b"\0asm\x01\0\0\0"),
            Err(LoaderError::UnknownModInstance)
        );

        let mut registry = ModRegistry::new();
        registry.register_manifest(manifest("base", &[])).unwrap();
        let report = registry
            .validate_module_binary("base", b"\0asm\x01\0\0\0")
            .unwrap();
        assert_eq!(report.function_imports, 0);
        assert_eq!(report.memory_max_pages, 0);
    }

    #[test]
    fn registers_only_valid_binary_manifest_bytes() {
        let mut registry = ModRegistry::new();
        let bytes = manifest("base", &[]).to_bytes().unwrap();
        registry.register_manifest_bytes(&bytes).unwrap();
        assert_eq!(registry.manifests().count(), 1);

        let mut corrupt = bytes;
        corrupt[0] ^= 0xFF;
        assert_eq!(
            registry.register_manifest_bytes(&corrupt),
            Err(LoaderError::InvalidManifest(ManifestError::InvalidMagic))
        );
    }

    #[test]
    fn rejects_runtime_instance_without_registered_manifest() {
        let registry = ModRegistry::new();
        let game_mod = TestMod("unregistered", None);
        let instances: [&dyn RustoriaMod; 1] = [&game_mod];
        assert_eq!(
            registry.validate_instances(&instances),
            Err(LoaderError::UnknownModInstance)
        );
    }

    #[test]
    fn rejects_duplicate_runtime_instances() {
        let mut registry = ModRegistry::new();
        registry.register_manifest(manifest("base", &[])).unwrap();
        let first = TestMod("base", None);
        let second = TestMod("base", None);
        let instances: [&dyn RustoriaMod; 2] = [&first, &second];
        assert_eq!(
            registry.validate_instances(&instances),
            Err(LoaderError::DuplicateModInstance)
        );
    }

    #[test]
    fn rejects_missing_runtime_instance() {
        let mut registry = ModRegistry::new();
        registry.register_manifest(manifest("base", &[])).unwrap();
        let instances: [&dyn RustoriaMod; 0] = [];
        assert_eq!(
            registry.validate_instances(&instances),
            Err(LoaderError::MissingModInstance)
        );
    }

    #[test]
    fn lifecycle_dispatch_uses_dependency_order_not_input_order() {
        let mut registry = ModRegistry::new();
        registry
            .register_manifest(manifest("addon", &["base"]))
            .unwrap();
        registry.register_manifest(manifest("base", &[])).unwrap();

        let order = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let mut addon = TestMod("addon", Some(order.clone()));
        let mut base = TestMod("base", Some(order.clone()));
        let mut instances: [&mut dyn RustoriaMod; 2] = [&mut addon, &mut base];

        registry
            .dispatch_registered_phase(&mut instances, ModPhase::Init)
            .unwrap();
        assert_eq!(*order.borrow(), vec!["base", "addon"]);
    }

    #[test]
    fn rejects_mod_count_above_runtime_limit() {
        let mut registry = ModRegistry::new();
        for index in 0..MAX_REGISTERED_MODS {
            registry
                .register_manifest(manifest(&format!("mod_{index}"), &[]))
                .unwrap();
        }
        assert_eq!(
            registry.register_manifest(manifest("one_too_many", &[])),
            Err(LoaderError::TooManyMods)
        );
    }

    #[test]
    fn dependency_order_is_dependency_first() {
        let mut registry = ModRegistry::new();
        registry
            .register_manifest(manifest("addon", &["base"]))
            .unwrap();
        registry.register_manifest(manifest("base", &[])).unwrap();
        assert_eq!(registry.dependency_order().unwrap(), vec!["base", "addon"]);
    }

    #[test]
    fn missing_dependency_is_rejected() {
        let mut registry = ModRegistry::new();
        registry
            .register_manifest(manifest("addon", &["missing"]))
            .unwrap();
        assert_eq!(
            registry.dependency_order(),
            Err(LoaderError::MissingDependency)
        );
    }

    #[test]
    fn dependency_cycles_are_rejected() {
        let mut registry = ModRegistry::new();
        registry.register_manifest(manifest("a", &["b"])).unwrap();
        registry.register_manifest(manifest("b", &["a"])).unwrap();
        assert_eq!(
            registry.dependency_order(),
            Err(LoaderError::DependencyCycle)
        );
    }
}
