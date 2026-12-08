//! Rust-owned validation rules for user-visible world catalogue identifiers.
//!
//! Android SAF enumeration remains in the platform adapter; identifier policy
//! is centralized here so Java cannot silently widen the accepted world names.

/// Returns whether an identifier is safe and compatible with the catalogue layout.
///
/// The accepted alphabet intentionally matches the existing on-disk contract:
/// 1–48 ASCII letters, digits, underscores, or hyphens.
pub fn is_valid_world_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    (1..=48).contains(&bytes.len())
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'-')
}

#[cfg(test)]
mod tests {
    use super::is_valid_world_id;

    #[test]
    fn accepts_supported_world_identifiers() {
        let maximum_length = "a".repeat(48);
        for value in ["a", "world_123", "WORLD-9", maximum_length.as_str()] {
            assert!(is_valid_world_id(value), "{value:?}");
        }
    }

    #[test]
    fn rejects_empty_oversized_or_unsafe_identifiers() {
        let oversized = "a".repeat(49);
        for value in [
            "",
            oversized.as_str(),
            "../world",
            "world/name",
            "world name",
            "world.1",
            "é",
        ] {
            assert!(!is_valid_world_id(value), "{value:?}");
        }
    }
}
