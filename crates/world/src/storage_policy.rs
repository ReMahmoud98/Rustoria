//! Canonical logical world-file naming and size policy.
//!
//! Android SAF and filesystem adapters call this policy rather than keeping
//! independent filename regexes or payload ceilings.

use crate::{
    LEGACY_CHUNK_ENCODED_SIZE, LEGACY_WORLD_METADATA_SIZE, MAX_MANIFEST_CHUNKS,
    MAX_PLAYER_SNAPSHOT_SIZE, WORLD_MANIFEST_ENTRY_SIZE, WORLD_MANIFEST_HEADER_SIZE,
    WORLD_MANIFEST_TRAILER_SIZE, WORLD_MANIFEST_V1_HEADER_SIZE,
};

pub const MAX_GENERATION_CLEANUP_FILES: usize = 8_192;
pub const MAX_LEGACY_CHUNK_LISTING_ENTRIES: usize = 1_024;
pub const MAX_WORLD_METADATA_FILE_BYTES: usize = 512;
pub const MAX_WORLD_CHUNK_FILE_BYTES: usize = crate::chunk_codec::MAX_STABLE_CHUNK_ENCODED_SIZE;
pub const MAX_WORLD_MANIFEST_FILE_BYTES: usize = WORLD_MANIFEST_HEADER_SIZE
    + MAX_MANIFEST_CHUNKS * WORLD_MANIFEST_ENTRY_SIZE
    + WORLD_MANIFEST_TRAILER_SIZE;

/// Returns inclusive minimum and maximum byte lengths for a supported logical file name.
pub fn world_file_size_bounds(name: &str) -> Option<(usize, usize)> {
    if name == "world.manifest" {
        return Some((
            WORLD_MANIFEST_V1_HEADER_SIZE + WORLD_MANIFEST_TRAILER_SIZE,
            MAX_WORLD_MANIFEST_FILE_BYTES,
        ));
    }
    if name == "world.rstw" || generation_file(name, "_world.rstw") {
        return Some((LEGACY_WORLD_METADATA_SIZE, MAX_WORLD_METADATA_FILE_BYTES));
    }
    if generation_file(name, "_player.rply") {
        return Some((1, MAX_PLAYER_SNAPSHOT_SIZE));
    }
    if legacy_chunk_file(name) || generation_chunk_file(name) {
        return Some((LEGACY_CHUNK_ENCODED_SIZE, MAX_WORLD_CHUNK_FILE_BYTES));
    }
    None
}

fn generation_file(name: &str, suffix: &str) -> bool {
    let Some(generation) = name
        .strip_prefix('g')
        .and_then(|rest| rest.strip_suffix(suffix))
    else {
        return false;
    };
    valid_generation(generation)
}

fn generation_chunk_file(name: &str) -> bool {
    let Some(rest) = name.strip_prefix('g') else {
        return false;
    };
    let Some((generation, coordinates)) = rest.split_once("_chunk_") else {
        return false;
    };
    valid_generation(generation) && valid_chunk_coordinates(coordinates, ".rstc")
}

fn legacy_chunk_file(name: &str) -> bool {
    let Some(coordinates) = name.strip_prefix("chunk_") else {
        return false;
    };
    valid_chunk_coordinates(coordinates, ".rstc")
}

fn valid_generation(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('0')
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && value
            .parse::<u64>()
            .is_ok_and(|generation| generation > 0 && generation <= i64::MAX as u64)
}

/// Plans deletion of generation files while preserving the committed and previous generation.
pub fn obsolete_generation_files(
    names: Vec<String>,
    committed_generation: u64,
) -> Result<Vec<String>, GenerationCleanupError> {
    if committed_generation == 0 || committed_generation > i64::MAX as u64 {
        return Err(GenerationCleanupError::InvalidCommittedGeneration);
    }
    if names.len() > MAX_GENERATION_CLEANUP_FILES {
        return Err(GenerationCleanupError::TooManyFiles);
    }
    let previous_generation = committed_generation.checked_sub(1);
    let mut seen = std::collections::BTreeSet::new();
    let mut obsolete = Vec::new();
    for name in names {
        let Some(generation) = generation_from_file_name(&name) else {
            continue;
        };
        if !seen.insert(name.clone()) {
            return Err(GenerationCleanupError::DuplicateFileName);
        }
        if generation != committed_generation && Some(generation) != previous_generation {
            obsolete.push(name);
        }
    }
    obsolete.sort_unstable();
    Ok(obsolete)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerationCleanupError {
    InvalidCommittedGeneration,
    TooManyFiles,
    DuplicateFileName,
}

fn generation_from_file_name(name: &str) -> Option<u64> {
    let rest = name.strip_prefix('g')?;
    let (generation, suffix) = rest.split_once('_')?;
    if !valid_generation(generation) {
        return None;
    }
    let valid_suffix = suffix == "world.rstw"
        || suffix == "player.rply"
        || suffix
            .strip_prefix("chunk_")
            .is_some_and(|coordinates| valid_chunk_coordinates(coordinates, ".rstc"));
    valid_suffix.then(|| generation.parse().ok()).flatten()
}

/// Parses and sorts legacy chunk coordinates from SAF display names.
pub fn legacy_chunk_coordinates(
    names: Vec<String>,
) -> Result<Vec<(i32, i32)>, LegacyChunkListingError> {
    if names.len() > MAX_LEGACY_CHUNK_LISTING_ENTRIES {
        return Err(LegacyChunkListingError::TooManyEntries);
    }
    let mut coordinates = Vec::with_capacity(names.len());
    for name in names {
        if let Some(position) = parse_legacy_chunk_coordinates(&name)? {
            coordinates.push(position);
        }
    }
    coordinates.sort_unstable();
    if coordinates.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(LegacyChunkListingError::DuplicateCoordinates);
    }
    Ok(coordinates)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyChunkListingError {
    TooManyEntries,
    InvalidCoordinates,
    DuplicateCoordinates,
}

fn parse_legacy_chunk_coordinates(
    name: &str,
) -> Result<Option<(i32, i32)>, LegacyChunkListingError> {
    let Some(value) = name.strip_prefix("chunk_") else {
        return Ok(None);
    };
    let Some(value) = value.strip_suffix(".rstc") else {
        return Ok(None);
    };
    let mut parts = value.split('_');
    let (Some(x), Some(z), None) = (parts.next(), parts.next(), parts.next()) else {
        return Ok(None);
    };
    if !integer_token(x) || !integer_token(z) {
        return Ok(None);
    }
    let x = x
        .parse::<i32>()
        .map_err(|_| LegacyChunkListingError::InvalidCoordinates)?;
    let z = z
        .parse::<i32>()
        .map_err(|_| LegacyChunkListingError::InvalidCoordinates)?;
    Ok(Some((x, z)))
}

fn integer_token(value: &str) -> bool {
    let digits = value.strip_prefix('-').unwrap_or(value);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

fn valid_chunk_coordinates(value: &str, suffix: &str) -> bool {
    let Some(coordinates) = value.strip_suffix(suffix) else {
        return false;
    };
    let mut parts = coordinates.split('_');
    let (Some(x), Some(z), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    valid_i32(x) && valid_i32(z)
}

fn valid_i32(value: &str) -> bool {
    let digits = value.strip_prefix('-').unwrap_or(value);
    !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && value.parse::<i32>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::{
        world_file_size_bounds, MAX_WORLD_CHUNK_FILE_BYTES, MAX_WORLD_MANIFEST_FILE_BYTES,
        MAX_WORLD_METADATA_FILE_BYTES,
    };
    use crate::{LEGACY_CHUNK_ENCODED_SIZE, LEGACY_WORLD_METADATA_SIZE, MAX_PLAYER_SNAPSHOT_SIZE};

    #[test]
    fn returns_compatible_bounds_for_every_supported_logical_file_kind() {
        assert_eq!(
            world_file_size_bounds("world.manifest"),
            Some((36, MAX_WORLD_MANIFEST_FILE_BYTES))
        );
        assert_eq!(
            world_file_size_bounds("world.rstw"),
            Some((LEGACY_WORLD_METADATA_SIZE, MAX_WORLD_METADATA_FILE_BYTES))
        );
        assert_eq!(
            world_file_size_bounds("g17_world.rstw"),
            Some((LEGACY_WORLD_METADATA_SIZE, MAX_WORLD_METADATA_FILE_BYTES))
        );
        assert_eq!(
            world_file_size_bounds("g17_player.rply"),
            Some((1, MAX_PLAYER_SNAPSHOT_SIZE))
        );
        assert_eq!(
            world_file_size_bounds("chunk_-8_5.rstc"),
            Some((LEGACY_CHUNK_ENCODED_SIZE, MAX_WORLD_CHUNK_FILE_BYTES))
        );
        assert_eq!(
            world_file_size_bounds("g17_chunk_-8_5.rstc"),
            Some((LEGACY_CHUNK_ENCODED_SIZE, MAX_WORLD_CHUNK_FILE_BYTES))
        );
    }

    #[test]
    fn legacy_chunk_listing_filters_sorts_and_rejects_duplicates_or_overflow() {
        use super::{
            legacy_chunk_coordinates, LegacyChunkListingError, MAX_LEGACY_CHUNK_LISTING_ENTRIES,
        };

        let sorted = legacy_chunk_coordinates(vec![
            "chunk_4_-2.rstc".to_owned(),
            "unrelated.txt".to_owned(),
            "chunk_-1_3.rstc".to_owned(),
            "chunk_invalid.rstc".to_owned(),
        ])
        .unwrap();
        assert_eq!(sorted, [(-1, 3), (4, -2)]);

        assert_eq!(
            legacy_chunk_coordinates(vec![
                "chunk_1_2.rstc".to_owned(),
                "chunk_01_2.rstc".to_owned(),
            ]),
            Err(LegacyChunkListingError::DuplicateCoordinates)
        );
        assert_eq!(
            legacy_chunk_coordinates(vec!["chunk_2147483648_0.rstc".to_owned()]),
            Err(LegacyChunkListingError::InvalidCoordinates)
        );
        assert_eq!(
            legacy_chunk_coordinates(vec![
                "chunk_0_0.rstc".to_owned();
                MAX_LEGACY_CHUNK_LISTING_ENTRIES + 1
            ]),
            Err(LegacyChunkListingError::TooManyEntries)
        );
    }

    #[test]
    fn generation_cleanup_preserves_current_and_previous_and_ignores_legacy_files() {
        use super::{
            obsolete_generation_files, GenerationCleanupError, MAX_GENERATION_CLEANUP_FILES,
        };

        let obsolete = obsolete_generation_files(
            vec![
                "g1_world.rstw".to_owned(),
                "g1_chunk_0_0.rstc".to_owned(),
                "g2_world.rstw".to_owned(),
                "g2_player.rply".to_owned(),
                "g3_world.rstw".to_owned(),
                "g3_chunk_-1_4.rstc".to_owned(),
                "g4_world.rstw".to_owned(),
                "g4_chunk_0_0.rstc".to_owned(),
                "world.rstw".to_owned(),
                "chunk_0_0.rstc".to_owned(),
                "g5_chunk_bad_name.rstc".to_owned(),
                "g0_world.rstw".to_owned(),
            ],
            3,
        )
        .unwrap();
        assert_eq!(
            obsolete,
            [
                "g1_chunk_0_0.rstc",
                "g1_world.rstw",
                "g4_chunk_0_0.rstc",
                "g4_world.rstw",
            ]
        );

        assert_eq!(
            obsolete_generation_files(vec!["g1_world.rstw".to_owned()], 0),
            Err(GenerationCleanupError::InvalidCommittedGeneration)
        );
        assert_eq!(
            obsolete_generation_files(
                vec!["g1_world.rstw".to_owned(); MAX_GENERATION_CLEANUP_FILES + 1],
                3
            ),
            Err(GenerationCleanupError::TooManyFiles)
        );
        assert_eq!(
            obsolete_generation_files(
                vec!["g1_world.rstw".to_owned(), "g1_world.rstw".to_owned()],
                3
            ),
            Err(GenerationCleanupError::DuplicateFileName)
        );
    }

    #[test]
    fn rejects_unsafe_or_out_of_range_logical_file_names() {
        for name in [
            "",
            "../world.rstw",
            "g0_world.rstw",
            "g01_world.rstw",
            "g9223372036854775808_world.rstw",
            "g1_player.txt",
            "g1_chunk_1_2.rstc.bak",
            "g1_chunk_2147483648_0.rstc",
            "chunk_1_2",
            "chunk_1_2.rstc/../world",
            "chunk_+1_2.rstc",
        ] {
            assert_eq!(world_file_size_bounds(name), None, "{name}");
        }
    }
}
