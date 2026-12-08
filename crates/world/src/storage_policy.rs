//! Canonical logical world-file naming and size policy.
//!
//! Android SAF and filesystem adapters call this policy rather than keeping
//! independent filename regexes or payload ceilings.

use crate::{
    LEGACY_CHUNK_ENCODED_SIZE, LEGACY_WORLD_METADATA_SIZE, MAX_MANIFEST_CHUNKS,
    MAX_PLAYER_SNAPSHOT_SIZE, WORLD_MANIFEST_ENTRY_SIZE, WORLD_MANIFEST_HEADER_SIZE,
    WORLD_MANIFEST_TRAILER_SIZE, WORLD_MANIFEST_V1_HEADER_SIZE,
};

pub const MAX_WORLD_METADATA_FILE_BYTES: usize = 512;
pub const MAX_WORLD_CHUNK_FILE_BYTES: usize = crate::chunk_codec::MAX_STABLE_CHUNK_ENCODED_SIZE;
pub const MAX_WORLD_MANIFEST_FILE_BYTES: usize =
    WORLD_MANIFEST_HEADER_SIZE + MAX_MANIFEST_CHUNKS * WORLD_MANIFEST_ENTRY_SIZE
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
