//! Rust-owned validation rules for user-visible world catalogue identifiers.
//!
//! Android SAF enumeration remains in the platform adapter; identifier policy
//! is centralized here so Java cannot silently widen the accepted world names.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static WORLD_ID_COUNTER: AtomicU64 = AtomicU64::new(0);

pub const MAX_WORLD_CATALOGUE_ENTRIES: usize = 4_096;

/// Creates a collision-resistant, filesystem-safe world ID without Java UUID policy.
pub fn new_world_id() -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or_default();
    let process_id = std::process::id();
    let counter = WORLD_ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("world_{timestamp:016x}{process_id:08x}{counter:08x}")
}

/// Sorts valid world IDs and rejects duplicate folder names or oversized provider listings.
pub fn sort_world_ids(mut ids: Vec<String>) -> Result<Vec<String>, WorldCatalogueError> {
    if ids.len() > MAX_WORLD_CATALOGUE_ENTRIES {
        return Err(WorldCatalogueError::TooManyEntries);
    }
    ids.retain(|id| is_valid_world_id(id));
    ids.sort_unstable();
    if ids.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(WorldCatalogueError::DuplicateIdentifier);
    }
    Ok(ids)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldCatalogueError {
    TooManyEntries,
    DuplicateIdentifier,
}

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
    use super::{
        is_valid_world_id, new_world_id, sort_world_ids, WorldCatalogueError,
        MAX_WORLD_CATALOGUE_ENTRIES,
    };

    #[test]
    fn generated_world_ids_are_valid_and_unique_within_the_process() {
        let first = new_world_id();
        let second = new_world_id();
        assert!(is_valid_world_id(&first));
        assert!(is_valid_world_id(&second));
        assert_ne!(first, second);
    }

    #[test]
    fn catalogue_sorting_filters_invalid_ids_and_rejects_duplicates_and_oversized_lists() {
        let sorted = sort_world_ids(vec![
            "zeta".to_owned(),
            "../unsafe".to_owned(),
            "alpha".to_owned(),
        ])
        .unwrap();
        assert_eq!(sorted, ["alpha", "zeta"]);

        assert_eq!(
            sort_world_ids(vec!["same".to_owned(), "same".to_owned()]),
            Err(WorldCatalogueError::DuplicateIdentifier)
        );
        assert_eq!(
            sort_world_ids(vec!["x".to_owned(); MAX_WORLD_CATALOGUE_ENTRIES + 1]),
            Err(WorldCatalogueError::TooManyEntries)
        );
    }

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
